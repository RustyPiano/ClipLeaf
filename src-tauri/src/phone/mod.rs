mod content;
mod direct;
#[path = "../../../phone/protocol.rs"]
mod protocol;
#[cfg(test)]
mod tests;
mod transfer;

use crate::AppState;
use anyhow::{anyhow, bail, ensure, Context, Result};
use content::History;
use data_encoding::BASE64URL_NOPAD;
use futures_util::future::select_ok;
use iroh::{
    endpoint::{presets, Connection, ConnectionError, QuicTransportConfig},
    Endpoint, RelayMode, RelayUrl,
};
use protocol::*;
use serde::Serialize;
use std::{
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::{
    sync::{watch, Semaphore},
    time::timeout,
};
use transfer::Transfers;
use ts_rs::TS;

const IDLE: Duration = Duration::from_secs(3600);
const CLOSING_GRACE: Duration = Duration::from_secs(10);
const PRIMARY_RELAY_HEAD_START: Duration = Duration::from_millis(500);

pub(crate) fn is_phone_name(name: &str) -> bool {
    matches!(name, "iPhone" | "iPad" | "Android" | "手机" | "Phone")
}

#[derive(Clone, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PhoneState {
    Idle,
    Waiting,
    Connected,
    Reconnecting,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PhoneStatus {
    state: PhoneState,
    phone: Option<String>,
    url: Option<String>,
    session_id: Option<String>,
}
impl PhoneStatus {
    fn idle() -> Self {
        Self {
            state: PhoneState::Idle,
            phone: None,
            url: None,
            session_id: None,
        }
    }
}

#[derive(Clone)]
enum Gate {
    Waiting { url: String, token: String },
    Connected { phone: String, credential: String },
    Closed(&'static str),
}

impl Gate {
    fn status(&self, session_id: &str, online: bool) -> PhoneStatus {
        match self {
            Self::Waiting { url, .. } => PhoneStatus {
                state: PhoneState::Waiting,
                phone: None,
                url: Some(url.clone()),
                session_id: Some(session_id.to_owned()),
            },
            Self::Connected { phone, .. } => PhoneStatus {
                state: if online {
                    PhoneState::Connected
                } else {
                    PhoneState::Reconnecting
                },
                phone: Some(phone.clone()),
                session_id: Some(session_id.to_owned()),
                url: None,
            },
            Self::Closed(_) => PhoneStatus::idle(),
        }
    }

    fn authenticate(&mut self, hello: Hello) -> Result<String, &'static str> {
        if !is_phone_name(&hello.phone) {
            return Err("invalid");
        }
        let matches =
            |expected: &str| bool::from(expected.as_bytes().ct_eq(hello.secret.as_bytes()));
        match self {
            Self::Waiting { token, .. } => {
                if hello.resume {
                    return Err("ended");
                }
                if !matches(token) {
                    return Err("invalid");
                }
                let mut secret = [0; 32];
                getrandom::fill(&mut secret).map_err(|_| "unreachable")?;
                let credential = BASE64URL_NOPAD.encode(&secret);
                *self = Self::Connected {
                    phone: hello.phone,
                    credential: credential.clone(),
                };
                Ok(credential)
            }
            Self::Connected { credential, .. } => {
                if !hello.resume {
                    return Err("used");
                }
                if !matches(credential) {
                    return Err("ended");
                }
                Ok(credential.clone())
            }
            Self::Closed(reason) if hello.resume => {
                let reason = *reason;
                Err(reason)
            }
            Self::Closed(_) => Err("used"),
        }
    }
}

fn ended_by_phone(reason: ConnectionError) -> bool {
    matches!(reason, ConnectionError::ApplicationClosed(close) if close.error_code.into_inner() == u64::from(ENDED))
}

fn ended_during_resume(first: bool, reply: &Reply, reason: Option<ConnectionError>) -> bool {
    !first && matches!(reply, Reply::Welcome { .. }) && reason.is_some_and(ended_by_phone)
}

struct Access {
    gate: Gate,
    connection: Option<Connection>,
    generation: u64,
}

struct Server {
    session_id: String,
    computer: String,
    access: Mutex<Access>,
    login_lock: tokio::sync::Mutex<()>,
    transfers: Transfers,
    stopped: watch::Sender<bool>,
    direct: watch::Sender<u64>,
}

async fn first_online<T, F>(connect: impl Fn(RelayUrl) -> F) -> Result<(T, RelayUrl)>
where
    F: std::future::Future<Output = Result<T>>,
{
    let relays = crate::sync::phone_relays().map_err(anyhow::Error::msg)?;
    let attempts = relays.into_iter().enumerate().map(|(index, relay)| {
        let connect = &connect;
        Box::pin(async move {
            if index != 0 {
                tokio::time::sleep(PRIMARY_RELAY_HEAD_START).await;
            }
            let endpoint = connect(relay.clone()).await?;
            anyhow::Ok((endpoint, relay))
        })
    });
    let (ready, _) = timeout(Duration::from_secs(8), select_ok(attempts))
        .await
        .context("Phone relay connection timed out")??;
    Ok(ready)
}

async fn phone_endpoint(relay: RelayUrl) -> Result<Endpoint> {
    let endpoint = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .relay_mode(RelayMode::custom([relay]))
        .alpns(vec![ALPN.to_vec()])
        .transport_config(
            QuicTransportConfig::builder()
                .send_window(256 * 1024)
                .build(),
        )
        .bind()
        .await?;
    endpoint.online().await;
    Ok(endpoint)
}

impl Server {
    async fn start(history: History, computer: String) -> Result<Arc<Self>> {
        let started = std::time::Instant::now();
        let (endpoint, relay) = first_online(phone_endpoint).await.inspect_err(|e| {
            log::warn!(
                "Phone relay connection failed after {:?}: {e}",
                started.elapsed()
            );
        })?;
        log::info!("Phone relay {relay} online after {:?}", started.elapsed());
        let mut address = url::Url::from(relay.clone());
        if let Some(domain) = relay.domain().and_then(|s| s.strip_suffix('.')) {
            address.set_host(Some(domain))?;
        }
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|e| anyhow!("{e}"))?;
        let hash = Invite::encode(endpoint.id(), address.as_str(), &random);
        let Invite { id, relay, token } = Invite::parse(&hash).map_err(anyhow::Error::msg)?;
        ensure!(
            id == endpoint.id() && relay.as_str() == address.as_str(),
            "Invalid phone invite"
        );
        let url = format!("https://clipleaf.app/m/#{hash}");
        let server = Arc::new(Self {
            session_id: id.to_string(),
            computer,
            login_lock: Default::default(),
            access: Mutex::new(Access {
                gate: Gate::Waiting { url, token },
                connection: None,
                generation: 0,
            }),
            transfers: Transfers::new(history),
            stopped: watch::channel(false).0,
            direct: watch::channel(0).0,
        });
        tokio::spawn(server.clone().serve(endpoint));
        Ok(server)
    }

    fn emit(&self, access: &Access) {
        if let Some(app) = &self.transfers.history.app {
            let status = self.snapshot(access);
            #[cfg(any(target_os = "macos", windows))]
            {
                let connected = if status.state == PhoneState::Connected {
                    status.session_id.clone().zip(status.phone.clone())
                } else {
                    self.transfers.stop_pocket();
                    None
                };
                crate::pocket::phone_changed(app, connected);
            }
            if let Err(e) = app.emit("phone-status", status) {
                log::error!("Phone status: {e}");
            }
        }
    }

    fn status(&self) -> PhoneStatus {
        self.snapshot(&self.access.lock().unwrap())
    }

    fn snapshot(&self, access: &Access) -> PhoneStatus {
        access
            .gate
            .status(&self.session_id, access.connection.is_some())
    }

    fn stop(&self, code: u32, waiting_only: bool) {
        let mut access = self.access.lock().unwrap();
        if matches!(access.gate, Gate::Closed(_))
            || (waiting_only && !matches!(access.gate, Gate::Waiting { .. }))
        {
            return;
        }
        self.finish(&mut access, code);
    }

    fn finish(&self, access: &mut Access, code: u32) {
        access.gate = Gate::Closed(if code == EXPIRED { "expired" } else { "ended" });
        if let Some(connection) = access.connection.take() {
            connection.close(code.into(), b"closed");
        }
        self.stopped.send_replace(true);
        self.transfers.cancel();
        self.emit(access);
    }

    async fn until_stopped(&self) {
        let mut rx = self.stopped.subscribe();
        let _ = rx.wait_for(|ended| *ended).await;
    }

    async fn serve(self: Arc<Self>, endpoint: Endpoint) {
        let slots = Arc::new(Semaphore::new(8));
        let closing = async {
            self.until_stopped().await;
            tokio::time::sleep(CLOSING_GRACE).await;
        };
        tokio::pin!(closing);
        loop {
            let stopped = *self.stopped.borrow();
            let incoming = tokio::select! {
                _ = &mut closing => break,
                _ = tokio::time::sleep(self.transfers.remaining()), if !stopped => {
                    if self.transfers.remaining().is_zero() {
                        self.stop(EXPIRED, false);
                    }
                    continue;
                }
                next = endpoint.accept() => next,
            };
            let Some(incoming) = incoming else {
                self.stop(ENDED, false);
                break;
            };
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let server = self.clone();
            tokio::spawn(async move {
                let handshake = async {
                    let connection = incoming.await?;
                    let generation = server.login(&connection).await?;
                    anyhow::Ok((connection, generation))
                };
                let result = timeout(Duration::from_secs(15), handshake).await;
                drop(slot);
                if let Some(app) = &server.transfers.history.app {
                    let metric = if matches!(result, Ok(Ok((_, Some(_))))) {
                        crate::usage::Metric::PhoneConnect
                    } else {
                        crate::usage::Metric::PhoneConnectFailed
                    };
                    crate::usage::record(app, metric);
                }
                match result {
                    Ok(Ok((connection, Some(generation)))) => {
                        server.run(connection, generation).await
                    }
                    Ok(Ok((_, None))) => {}
                    _ => log::warn!("Phone handshake interrupted"),
                }
            });
        }
        endpoint.close().await;
    }

    async fn login(&self, connection: &Connection) -> Result<Option<u64>> {
        let (mut send, mut recv) = connection.accept_bi().await?;
        let data = recv.read_to_end(1024).await?;
        let _login = self.login_lock.lock().await;
        let mut gate = {
            let mut access = self.access.lock().unwrap();
            if self.transfers.remaining().is_zero() && !matches!(access.gate, Gate::Closed(_)) {
                self.finish(&mut access, EXPIRED);
            }
            access.gate.clone()
        };
        let first = matches!(gate, Gate::Waiting { .. });
        let reply = match serde_json::from_slice(&data)
            .map_err(|_| "invalid")
            .and_then(|hello| gate.authenticate(hello))
        {
            Ok(credential) => Reply::Welcome {
                credential,
                computer: self.computer.clone(),
            },
            Err(reason) => Reply::Refused(reason.into()),
        };
        send.write_all(&serde_json::to_vec(&reply)?).await?;
        send.finish()?;
        let acknowledged = send.stopped().await;
        if ended_during_resume(first, &reply, connection.close_reason()) {
            self.stop(ENDED, false);
            return Ok(None);
        }
        ensure!(acknowledged?.is_none(), "Handshake reply not received");
        if matches!(reply, Reply::Refused(_)) {
            return Ok(None);
        }
        let mut access = self.access.lock().unwrap();
        if matches!(access.gate, Gate::Closed(_)) {
            connection.close(ENDED.into(), b"closed");
            return Ok(None);
        }
        if let Some(old) = access.connection.replace(connection.clone()) {
            old.close(0u32.into(), b"replaced");
        }
        access.gate = gate;
        access.generation += 1;
        if first {
            self.transfers.touch();
        }
        self.emit(&access);
        Ok(Some(access.generation))
    }

    async fn run(self: Arc<Self>, connection: Connection, generation: u64) {
        let streams = Arc::new(Semaphore::new(12));
        while let Ok((send, mut recv)) = connection.accept_bi().await {
            let Ok(slot) = streams.clone().try_acquire_owned() else {
                continue;
            };
            let server = self.clone();
            tokio::spawn(async move {
                let _slot = slot;
                let process = async {
                    let mut kind = [0];
                    timeout(Duration::from_secs(15), recv.read_exact(&mut kind)).await??;
                    match kind[0] {
                        SIGNAL => direct::signal(send, recv, server.clone()).await,
                        TRANSFER => transfer::Pipe::Relay(send, recv).transfer(&server).await,
                        _ => bail!("Invalid stream"),
                    }
                };
                tokio::select! {
                    _ = server.until_stopped() => {}
                    result = process => {
                        if let Err(e) = result {
                            log::debug!("Phone stream ended: {e}");
                        }
                    }
                }
            });
        }
        let reason = connection.closed().await;
        let mut access = self.access.lock().unwrap();
        if access.generation == generation && matches!(access.gate, Gate::Connected { .. }) {
            access.connection = None;
            if ended_by_phone(reason) {
                self.finish(&mut access, ENDED);
            } else {
                self.emit(&access);
            }
        }
    }

    async fn send(&self, id: String, output: Arc<crate::photos::FileOutput>) -> Result<usize> {
        ensure!(
            matches!(self.access.lock().unwrap().gate, Gate::Connected { .. }),
            "Phone disconnected"
        );
        let cancelled = self.transfers.begin(&id)?;
        let db = self.transfers.history.db.clone();
        let clip_id = id.clone();
        self.send_batch(&id, cancelled, move || {
            let clip = crate::output::source(&db, &clip_id).map_err(anyhow::Error::msg)?;
            content::outgoing(clip, &output)
        })
        .await
    }

    async fn send_batch(
        &self,
        id: &str,
        mut cancelled: watch::Receiver<bool>,
        prepare: impl FnOnce() -> Result<Vec<content::Outgoing>> + Send + 'static,
    ) -> Result<usize> {
        let load = tokio::task::spawn_blocking(prepare);
        let transfer = async {
            let items = tokio::select! {
                biased;
                _ = cancelled.changed() => bail!("Phone send cancelled"),
                result = load => result??,
            };
            let count = items.len();
            self.transfers.send(id, items, cancelled.clone()).await?;
            Ok(count)
        };
        let result = tokio::select! {
            biased;
            _ = self.until_stopped() => Err(anyhow!("Phone disconnected")),
            result = transfer => result,
        };
        self.transfers.end(id);
        if let Some(app) = &self.transfers.history.app {
            if result.is_ok() {
                crate::usage::record(app, crate::usage::Metric::PhoneSend);
            } else if !*cancelled.borrow() {
                crate::usage::record(app, crate::usage::Metric::PhoneSendFailed);
            }
        }
        result
    }
}

#[derive(Default)]
pub struct Service {
    server: Mutex<Weak<Server>>,
    starting: tokio::sync::Mutex<()>,
}

impl Service {
    fn current(&self) -> Option<Arc<Server>> {
        self.server.lock().unwrap().upgrade()
    }

    fn session(&self, id: &str) -> Result<Arc<Server>, String> {
        self.current()
            .filter(|server| server.session_id == id)
            .ok_or_else(|| "Phone disconnected".into())
    }

    #[cfg(any(target_os = "macos", windows))]
    pub(crate) fn send_pocket(
        &self,
        app: AppHandle,
        session: &str,
        id: String,
        paths: Vec<String>,
        texts: Vec<String>,
    ) -> Result<()> {
        let server = self.session(session).map_err(anyhow::Error::msg)?;
        if paths.is_empty() && texts.is_empty() {
            server.transfers.stop(&id);
            return Ok(());
        }
        let cancelled = {
            let access = server.access.lock().unwrap();
            ensure!(
                server.snapshot(&access).state == PhoneState::Connected,
                "Phone disconnected"
            );
            server.transfers.begin(&id)?
        };
        tauri::async_runtime::spawn(async move {
            let result = server
                .send_batch(&id, cancelled, move || {
                    content::pocket_outgoing(paths, texts)
                })
                .await;
            crate::pocket::finished(&app, &id, result.is_ok());
        });
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Some(server) = self.current() {
            server.stop(ENDED, false);
        }
    }

    async fn start(&self, app: AppHandle) -> Result<PhoneStatus> {
        let _guard = self.starting.lock().await;
        let state = app.state::<AppState>();
        let enabled = || state.remote_config.lock().unwrap().features.phone_link;
        ensure!(enabled(), "Phone link disabled");
        if let Some(server) = self.current() {
            server.stop(ENDED, true);
            ensure!(
                server.status().state == PhoneState::Idle,
                "Already connected"
            );
        }
        let db = state.storage.clone();
        let storage = db.clone();
        let computer = tokio::task::spawn_blocking(move || -> Result<_> {
            let db = storage.lock().unwrap();
            if let Some(group) = db.sync_group()? {
                let (_, me) = db.saved_identity()?;
                let own = group
                    .members
                    .iter()
                    .find(|m| m.device == me)
                    .context("Missing device")?;
                return Ok(own.name.clone());
            }
            crate::sync::machine::name().map_err(anyhow::Error::msg)
        })
        .await??;
        let history = History {
            app: Some(app.clone()),
            db,
            downloads: dirs::download_dir(),
        };
        let server = Server::start(history, computer).await?;
        *self.server.lock().unwrap() = Arc::downgrade(&server);
        if !enabled() {
            server.stop(ENDED, false);
            bail!("Phone link disabled");
        }
        let access = server.access.lock().unwrap();
        server.emit(&access);
        Ok(server.snapshot(&access))
    }
}

#[tauri::command]
pub fn get_phone_status(service: State<'_, Service>) -> Result<PhoneStatus, String> {
    Ok(service
        .current()
        .map_or_else(PhoneStatus::idle, |s| s.status()))
}

#[tauri::command]
pub async fn start_phone_link(
    service: State<'_, Service>,
    app: AppHandle,
) -> Result<PhoneStatus, String> {
    service.start(app).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_phone_link(service: State<'_, Service>, session_id: String) -> Result<(), String> {
    if let Ok(server) = service.session(&session_id) {
        server.stop(ENDED, true);
    }
    Ok(())
}

#[tauri::command]
pub fn disconnect_phone(service: State<'_, Service>, session_id: String) -> Result<(), String> {
    service.session(&session_id)?.stop(ENDED, false);
    Ok(())
}

#[tauri::command]
pub fn cancel_phone_send(
    service: State<'_, Service>,
    session_id: String,
    id: String,
) -> Result<(), String> {
    service.session(&session_id)?.transfers.stop(&id);
    Ok(())
}

#[tauri::command]
pub async fn send_to_phone(
    service: State<'_, Service>,
    state: State<'_, AppState>,
    session_id: String,
    id: String,
) -> Result<usize, String> {
    let server = service.session(&session_id)?;
    let output = state.file_output.lock().unwrap().clone();
    server.send(id, output).await.map_err(|e| e.to_string())
}
