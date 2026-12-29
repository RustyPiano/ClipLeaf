use super::{
    clipboard::{Question, Time, Tracker},
    files,
    net::{self, Event, Link, Network, Peer},
    pairing::{self, Identity, Join, Paired},
    ranges::Ranges,
    transfer::{self, Request},
    types::{Computer, Finished, PairingCode, SyncDevice, SyncStatus},
    wire::{Age, Group, Have, Member, Message, Record, PROTOCOL},
};
use crate::{
    settings::Settings,
    storage::{
        current_timestamp,
        sync::{Applied, Changes, Downloaded, SyncOptions},
        ClipItem, ClipStorage, ContentType,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, Notify, Semaphore},
    task::JoinSet,
    time::{sleep_until, Instant},
};

mod records;
#[cfg(test)]
mod tests;

pub trait Host: Send + Sync + 'static {
    fn settings(&self) -> Settings;
    fn usage(&self, metric: crate::usage::Metric);
    fn status(&self, status: SyncStatus);
    #[cfg(test)]
    fn sent_first_chunk(&self, _offset: u64) {}
    fn progress(&self, id: &str, received: u64, total: u64);
    fn paired(&self, result: Finished);
    fn refresh(&self, added: usize, removed: Vec<String>);
    fn sequence(&self) -> Option<u64>;
    fn tracker(&self) -> &Tracker;
    fn now(&self) -> Time {
        Time::now()
    }
    fn install(&self, item: &ClipItem, job: &Install) -> Result<bool, String>;
}

pub struct Install {
    pub live: Option<Arc<ClipItem>>,
    pub key: String,
    pub seq: i64,
    pub question: Question,
    pub age: Age,
    pub answered: Time,
    pub peer: Peer,
    pub link: Link,
    pub enabled: std::sync::Weak<()>,
}

pub type Reply<T> = oneshot::Sender<Result<T, String>>;
pub enum Command {
    SetEnabled(bool),
    FileStatus(String, Reply<files::Status>),
    FetchFiles(String, Reply<()>),
    CancelFiles(String, Reply<()>),
    Status(Reply<SyncStatus>),
    Choices(bool, bool, bool, Reply<SyncStatus>),
    Rename(Option<String>, String, Reply<()>),
    Remove(String, Reply<()>),
    Leave(Reply<()>),
    Show(Reply<PairingCode>),
    Enter(String, Reply<SyncDevice>),
    Cancel(Reply<()>),
    Stop(oneshot::Sender<()>),
    #[cfg(test)]
    Inspect(Box<dyn FnOnce(&mut Engine) + Send>),
}

#[derive(Default)]
struct Batch {
    pending: usize,
    covers: Option<Ranges>,
    finish: bool,
}

struct Asked {
    question: Question,
    live: Option<Arc<ClipItem>>,
}

struct Session {
    peer: Peer,
    link: Link,
    outgoing: mpsc::Sender<Message>,
    version: u64,
    stream: Option<iroh::endpoint::SendStream>,
    sending: bool,
    rescan: bool,
    favorites_due: usize,
    catalog: super::files::Catalog,
    hello: bool,
    remote: Option<Have>,
    notified: i64,
    history_since: Option<i64>,
    clipboard: bool,
    favorites: bool,
    sent: Option<(Have, bool)>,
    requests: VecDeque<bool>,
    batch: u64,
    batches: BTreeMap<u64, Batch>,
    questions: BTreeMap<(String, i64), Asked>,
}

impl Session {
    fn send(&mut self, message: Message) -> Result<(), String> {
        if matches!(message, Message::Have { .. } | Message::Group { .. }) {
            self.version += 1;
        }
        self.outgoing.try_send(message).map_err(|e| {
            self.link.close();
            format!("Sync control queue: {e}")
        })
    }
}

struct Pending {
    peer: Peer,
    record: Record,
    batch: Option<u64>,
    live_only: bool,
}

type Body = (bool, String, Option<String>);
type Download = (Body, Result<Downloaded, String>);
const CONTROL_QUEUE: usize = 64;
type Sent = (Peer, Result<iroh::endpoint::SendStream, String>);
type PairResult = Result<Paired, pairing::Error>;

struct FileJob {
    device: Option<String>,
    link: tokio::sync::watch::Sender<Option<Link>>,
    cancel: Option<oneshot::Sender<()>>,
    waiting: Vec<Reply<()>>,
    cancelling: Vec<Reply<()>>,
    progress: tokio::sync::watch::Receiver<(u64, u64)>,
}

pub struct Engine {
    jobs: BTreeMap<String, FileJob>,
    downloads: JoinSet<(String, Result<(), String>)>,
    probes: JoinSet<()>,
    file_slots: Arc<Semaphore>,
    db: Arc<Mutex<ClipStorage>>,
    host: Arc<dyn Host>,
    identifier: String,
    me: String,
    group: Option<Group>,
    enabled: bool,
    network: Option<Network>,
    events: Option<net::Events>,
    peers: BTreeMap<String, Session>,
    baseline: bool,
    importing: bool,
    favorites: bool,
    options: SyncOptions,
    clipboard: Option<Arc<()>>,
    installs: JoinSet<Result<Install, String>>,
    signal: Arc<Notify>,
    requests: mpsc::UnboundedSender<Request>,
    waiting: Vec<Request>,
    writers: JoinSet<()>,
    history: JoinSet<Sent>,
    pairing: JoinSet<PairResult>,
    input: Option<Reply<SyncDevice>>,
    transfers: JoinSet<Download>,
    slots: Arc<Semaphore>,
    pending: BTreeMap<Body, Vec<Pending>>,
    forward: BTreeSet<String>,
    announce_at: Option<Instant>,
    forward_at: Option<Instant>,
    refresh_at: Option<Instant>,
    added: usize,
    removed: Vec<String>,
    #[cfg(test)]
    local: Option<(iroh::Endpoint, Vec<iroh::EndpointAddr>)>,
    #[cfg(test)]
    messages: usize,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn net_error(e: net::Error) -> String {
    format!("Sync connection: {e:?}")
}

fn pairing_error(e: pairing::Error, show: bool) -> String {
    use pairing::Error::*;
    match e {
        InvalidCode | InvalidRelay => "pairing_code_invalid",
        BothGrouped => "pairing_both_grouped",
        Cancelled => "pairing_cancelled",
        Timeout if show => "pairing_expired",
        Timeout | Transport => "pairing_unreachable",
        _ => "pairing_rejected",
    }
    .into()
}

impl Engine {
    pub fn new(
        db: Arc<Mutex<ClipStorage>>,
        host: Arc<dyn Host>,
        identifier: String,
        enabled: bool,
    ) -> (Self, mpsc::UnboundedReceiver<Request>) {
        let (requests, rx) = mpsc::unbounded_channel();
        (
            Self {
                db,
                host,
                identifier,
                enabled,
                jobs: Default::default(),
                downloads: JoinSet::new(),
                probes: JoinSet::new(),
                file_slots: Arc::new(Semaphore::new(4)),
                me: String::new(),
                group: None,
                network: None,
                events: None,
                peers: BTreeMap::new(),
                baseline: false,
                importing: false,
                favorites: false,
                options: SyncOptions::default(),
                clipboard: None,
                installs: JoinSet::new(),
                signal: Arc::default(),
                requests,
                waiting: vec![],
                writers: JoinSet::new(),
                history: JoinSet::new(),
                pairing: JoinSet::new(),
                input: None,
                transfers: JoinSet::new(),
                slots: Arc::new(Semaphore::new(4)),
                pending: BTreeMap::new(),
                forward: BTreeSet::new(),
                announce_at: None,
                forward_at: None,
                refresh_at: None,
                added: 0,
                removed: vec![],
                #[cfg(test)]
                local: None,
                #[cfg(test)]
                messages: 0,
            },
            rx,
        )
    }

    fn store<T>(
        &self,
        f: impl FnOnce(&mut ClipStorage) -> rusqlite::Result<T>,
    ) -> Result<T, String> {
        f(&mut self.db.lock().unwrap()).map_err(error)
    }

    fn seen(&self) -> Result<BTreeMap<String, f64>, String> {
        let mut seen = BTreeMap::new();
        if let Some(group) = &self.group {
            for member in group
                .members
                .iter()
                .filter(|m| !m.removed && m.device != self.me)
            {
                if let Some(time) = self.store(|db| db.seen(&member.device))? {
                    seen.insert(member.device.clone(), time);
                }
            }
        }
        Ok(seen)
    }

    fn status(&self) -> Result<SyncStatus, String> {
        let mut devices = vec![];
        let device = if let Some(group) = &self.group {
            let own = group
                .members
                .iter()
                .find(|m| m.device == self.me)
                .ok_or("Missing local member")?;
            for m in group
                .members
                .iter()
                .filter(|m| m.device != self.me && !m.removed)
            {
                let connected = self
                    .peers
                    .get(&m.device)
                    .is_some_and(|p| p.hello && p.peer.is_current());
                devices.push(SyncDevice::new(
                    m,
                    connected,
                    self.store(|db| db.seen(&m.device))?,
                ));
            }
            Computer {
                id: own.device.clone(),
                name: own.name.clone(),
                platform: own.platform.clone(),
            }
        } else {
            Computer {
                id: String::new(),
                name: super::machine::name()?,
                platform: std::env::consts::OS.into(),
            }
        };
        let options = &self.options;
        let (favorites, kept_favorites) = self.store(|db| db.favorite_counts())?;
        Ok(SyncStatus {
            device,
            devices,
            receive_to_clipboard: options.clipboard,
            sync_history: options.history_since.is_some(),
            sync_favorites: options.favorites,
            favorites,
            kept_favorites,
        })
    }

    fn publish(&self) -> Result<SyncStatus, String> {
        let status = self.status()?;
        self.host.status(status.clone());
        Ok(status)
    }

    fn reload(&mut self) -> Result<(), String> {
        let db = self.db.lock().unwrap();
        self.group = db.sync_group().map_err(error)?;
        (self.baseline, self.importing) = db.sync_session().map_err(error)?;
        let options = db.sync_options().map_err(error)?;
        self.favorites = options.favorites == Some(true);
        if options.clipboard == Some(true) {
            self.clipboard.get_or_insert_with(|| Arc::new(()));
        } else {
            self.clipboard = None;
        }
        self.options = options;
        if self.group.is_some() {
            self.me = db.saved_identity().map_err(error)?.1;
            db.watch_sync(self.signal.clone()).map_err(error)?;
            self.signal.notify_one();
        } else {
            self.me.clear();
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        for session in self.peers.values() {
            session.link.close();
        }
        self.peers.clear();
        for job in self.jobs.values_mut() {
            if !self.enabled || self.group.is_none() {
                job.cancel.take();
            }
            job.link.send_replace(None);
        }
        self.events = None;
        if let Some(network) = self.network.take() {
            tokio::spawn(async move {
                if let Err(e) = network.stop().await {
                    log::warn!("Sync shutdown: {e:?}");
                }
            });
        }
        self.waiting.clear();
        self.writers.abort_all();
        self.history.abort_all();
        self.installs.abort_all();
        self.transfers = JoinSet::new();
        self.pending.clear();
        self.forward.clear();
        self.announce_at = None;
        self.forward_at = None;
    }

    async fn connect(&mut self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let Some(group) = self.group.clone() else {
            self.disconnect();
            return Ok(());
        };
        let seen = self.seen()?;
        if !group
            .members
            .iter()
            .any(|m| !m.removed && m.device != self.me)
        {
            let result = if let Some(network) = &mut self.network {
                network.update_members(&group.members, &seen).await
            } else {
                Ok(())
            };
            self.disconnect();
            return result.map_err(net_error);
        }
        if let Some(network) = &mut self.network {
            network
                .update_members(&group.members, &seen)
                .await
                .map_err(net_error)?;
        } else {
            let key = self.store(|db| db.saved_identity())?.0;
            let tx = self.requests.clone();
            let handler = move |p, q, w| transfer::serve(tx.clone(), p, q, w);
            #[cfg(test)]
            if let Some((endpoint, addresses)) = self.local.take() {
                let (mut network, events) = Network::local(endpoint, addresses, handler);
                network
                    .update_members(&group.members, &seen)
                    .await
                    .map_err(net_error)?;
                self.network = Some(network);
                self.events = Some(events);
                return Ok(());
            }
            let (network, events) =
                Network::start(&key, &group.relay, &group.members, &seen, handler)
                    .await
                    .map_err(net_error)?;
            self.network = Some(network);
            self.events = Some(events);
        }
        Ok(())
    }

    async fn merge(&mut self, incoming: &Group, joining: bool) -> Result<(), String> {
        if incoming.members.iter().any(|m| {
            !matches!(m.platform.as_str(), "macos" | "windows" | "linux")
                || m.device.parse::<iroh::EndpointId>().is_err()
        }) || incoming.relay.parse::<iroh::RelayUrl>().is_err()
        {
            return Err("Invalid membership".into());
        }
        let next = self.store(|db| {
            if joining {
                db.save_group(incoming, true)
            } else {
                db.merge_group(incoming)
            }
        })?;
        if next == self.group {
            return Ok(());
        }
        self.cancel_changed_pairing();
        if next
            .as_ref()
            .zip(self.group.as_ref())
            .is_some_and(|(n, o)| n.relay != o.relay)
        {
            self.disconnect();
        }
        self.reload()?;
        if let Err(e) = self.connect().await {
            self.disconnect();
            return Err(e);
        }
        if let Some(group) = &self.group {
            for s in self.peers.values_mut().filter(|s| s.peer.is_current()) {
                if let Err(e) = s.send(Message::Group {
                    group: group.clone(),
                }) {
                    log::warn!("{e}");
                }
            }
        }
        self.refresh_soon();
        self.publish()?;
        Ok(())
    }

    async fn edit(&mut self, id: Option<String>, name: Option<String>) -> Result<(), String> {
        let mut group = self.group.clone().ok_or("Missing sync group")?;
        let device = id.as_ref().unwrap_or(&self.me);
        let member = group
            .members
            .iter_mut()
            .find(|m| &m.device == device && !m.removed)
            .ok_or("Unknown device")?;
        match name {
            Some(name) if !name.trim().is_empty() => member.name = name.trim().to_owned(),
            None if device != &self.me => member.removed = true,
            _ => return Err("Invalid device change".into()),
        }
        member.changed = self.store(|db| db.sync_time())?;
        self.merge(&group, false).await
    }

    fn cancel_changed_pairing(&mut self) {
        let displaying = !self.pairing.is_empty() && self.input.is_none();
        if displaying {
            self.host.paired(Finished::Failure {
                error: "pairing_cancelled".into(),
            });
        }
        self.cancel();
    }

    fn leave(&mut self) -> Result<(), String> {
        self.cancel_changed_pairing();
        self.disconnect();
        for job in self.jobs.values_mut() {
            job.cancel.take();
        }
        self.store(|db| db.leave_group())?;
        self.reload()?;
        self.publish()?;
        Ok(())
    }

    async fn depart(&mut self) -> Result<(), String> {
        if let Err(e) = self.notify_departure().await {
            log::warn!("Failed to notify peers of departure: {e}");
        }
        self.leave()
    }

    async fn notify_departure(&mut self) -> Result<(), String> {
        if let Some(mut group) = self.group.clone() {
            let own = group
                .members
                .iter_mut()
                .find(|m| m.device == self.me)
                .ok_or("Missing local member")?;
            own.changed = self.store(|db| db.sync_time())?;
            own.removed = true;
            for s in self.peers.values_mut() {
                if let Err(e) = s.send(Message::Group {
                    group: group.clone(),
                }) {
                    log::warn!("{e}");
                }
            }
            if let Some(events) = &mut self.events {
                let wait = async {
                    while self.peers.values().any(|s| s.peer.is_current()) {
                        if events.recv().await.is_none() {
                            break;
                        }
                    }
                };
                if tokio::time::timeout(Duration::from_secs(2), wait)
                    .await
                    .is_err()
                {
                    log::warn!("Timed out notifying peers of departure");
                }
            }
        }
        Ok(())
    }

    fn identity(&mut self) -> Result<Identity, String> {
        if !self.enabled {
            return Err("pairing_cancelled".into());
        }
        if self
            .group
            .as_ref()
            .is_none_or(|g| !g.members.iter().any(|m| m.device != self.me && !m.removed))
        {
            self.disconnect();
            let hardware = super::machine::hardware_id()?;
            let mut db = self.db.lock().unwrap();
            db.leave_group().map_err(error)?;
            self.group = None;
            let key = db.sync_secret(&hardware, &self.identifier).map_err(error)?;
            self.me = iroh::SecretKey::from_bytes(&key).public().to_string();
            db.save_device_id(&self.me).map_err(error)?;
        }
        let computer = self.status()?.device;
        let group = match &self.group {
            Some(g) => g.clone(),
            None => {
                let changed = self.store(|db| db.sync_time())?;
                Group {
                    relay: String::new(),
                    relay_changed: changed,
                    members: vec![Member {
                        device: self.me.clone(),
                        name: computer.name.clone(),
                        platform: computer.platform.clone(),
                        changed,
                        removed: false,
                    }],
                }
            }
        };
        Ok(Identity {
            device: self.me.clone(),
            name: computer.name,
            platform: computer.platform,
            group,
        })
    }

    async fn paired(&mut self, result: PairResult, show: bool) -> Result<SyncDevice, String> {
        let p = result.map_err(|e| pairing_error(e, show))?;
        let (own, other) = if show {
            (&p.display, &p.input)
        } else {
            (&p.input, &p.display)
        };
        if self.me != own.device {
            return Err("pairing_cancelled".into());
        }
        let joining = matches!(
            (show, p.join),
            (true, Join::DisplayJoinsInput) | (false, Join::InputJoinsDisplay)
        );
        let (mut group, new) = match p.join {
            Join::DisplayJoinsInput => (p.input.group.clone(), &p.display),
            _ => (p.display.group.clone(), &p.input),
        };
        group.relay = p.relay;
        group.members.push(
            new.group
                .members
                .iter()
                .find(|m| m.device == new.device && !m.removed)
                .ok_or("pairing_rejected")?
                .clone(),
        );
        self.store(|db| db.mark_seen(&other.device))?;
        self.merge(&group, joining).await?;
        self.status()?
            .devices
            .into_iter()
            .find(|d| d.id == other.device)
            .ok_or_else(|| "pairing_rejected".into())
    }

    fn cancel(&mut self) {
        self.pairing = JoinSet::new();
        if let Some(reply) = self.input.take() {
            let _ = reply.send(Err("pairing_cancelled".into()));
        }
    }

    fn choices(
        &mut self,
        clipboard: bool,
        history: bool,
        favorites: bool,
    ) -> Result<SyncStatus, String> {
        if self.group.is_none() {
            return Err("Missing sync group".into());
        }
        let changed = self.favorites != favorites;
        let history_changed = self.options.history_since.is_some() != history;
        let clipboard_changed = self.options.clipboard != Some(clipboard);
        let notify = changed || history_changed || clipboard_changed;
        self.store(|db| {
            if favorites {
                if changed {
                    db.begin_sync_favorites()?;
                }
            } else {
                db.set_sync_favorites(false)?;
            }
            db.set_sync_clipboard(clipboard, history)
        })?;
        if history_changed {
            self.clipboard = None;
        }
        self.reload()?;
        for s in self.peers.values_mut() {
            if notify {
                s.sent = None;
            }
            if history_changed || clipboard_changed {
                s.skip_current_copy(self.host.tracker());
            }
            if !clipboard || history_changed {
                s.questions.clear();
            }
            if !favorites {
                for request in &mut s.requests {
                    *request = false;
                }
                for b in s.batches.values_mut() {
                    b.finish = false;
                }
            }
        }
        if notify {
            self.announce()?;
        }
        self.publish()
    }

    fn file_link(&self, device: Option<&str>) -> Option<Link> {
        self.peers
            .get(device?)
            .filter(|s| s.remote.is_some() && s.peer.is_current() && s.link.current())
            .map(|s| s.link.clone())
    }

    fn finish_files(
        &mut self,
        result: Result<(String, Result<(), String>), tokio::task::JoinError>,
    ) {
        let (id, outcome) = match result {
            Ok(done) => done,
            Err(e) => {
                log::error!("File receiver: {e}");
                self.jobs.clear();
                return;
            }
        };
        if let Some(job) = self.jobs.remove(&id) {
            for waiter in job.waiting {
                let _ = waiter.send(outcome.clone());
            }
            for reply in job.cancelling {
                let _ = reply.send(Ok(()));
            }
        }
    }

    async fn command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::SetEnabled(enabled) => {
                self.enabled = enabled;
                if enabled {
                    self.connect().await?;
                } else {
                    self.cancel_changed_pairing();
                    self.disconnect();
                }
                self.publish()?;
            }
            Command::FileStatus(id, reply) => {
                let Ok(target) = self.store(|db| db.file_target(&id)) else {
                    let _ = reply.send(Err("remote_file_missing".into()));
                    return Ok(());
                };
                let link = self.file_link(target.device.as_deref());
                let db = self.db.clone();
                let progress = self.jobs.get(&id).map(|job| job.progress.clone());
                self.probes.spawn(async move {
                    let mut result = files::status(db, target, link).await;
                    if let (Some(progress), Ok(status)) = (progress, &mut result) {
                        if !status.ready {
                            (status.received, status.total) = *progress.borrow();
                        }
                    }
                    let _ = reply.send(result);
                });
            }
            Command::FetchFiles(id, reply) => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.waiting.push(reply);
                    return Ok(());
                }
                let Ok(target) = self.store(|db| db.file_target(&id)) else {
                    let _ = reply.send(Err("remote_file_missing".into()));
                    return Ok(());
                };
                let device = target.device.clone();
                let (link, links) = tokio::sync::watch::channel(self.file_link(device.as_deref()));
                let (stop, cancel) = oneshot::channel();
                let (updates, progress) =
                    tokio::sync::watch::channel((target.download.received, target.download.total));
                self.jobs.insert(
                    id.clone(),
                    FileJob {
                        device,
                        link,
                        cancel: Some(stop),
                        waiting: vec![reply],
                        cancelling: vec![],
                        progress,
                    },
                );
                let mut receiver = files::Receiver {
                    db: self.db.clone(),
                    host: self.host.clone(),
                    target,
                    links,
                    updates,
                    cancel,
                };
                let slots = self.file_slots.clone();
                self.downloads.spawn(async move {
                    let _permit = tokio::select! {
                        permit=slots.acquire_owned()=>permit.unwrap(),
                        _=&mut receiver.cancel=>return (id,Err("remote_cancelled".into())),
                    };
                    let result = tokio::task::spawn_blocking(move || receiver.run())
                        .await
                        .unwrap_or_else(|e| {
                            log::error!("Receive files: {e}");
                            Err("remote_transfer_interrupted".into())
                        });
                    (id, result)
                });
            }
            Command::CancelFiles(id, reply) => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    if let Some(stop) = job.cancel.take() {
                        let _ = stop.send(());
                    }
                    job.cancelling.push(reply);
                } else {
                    let _ = reply.send(Ok(()));
                }
            }
            Command::Status(reply) => {
                let _ = reply.send(self.status());
            }
            Command::Choices(clipboard, history, favorites, reply) => {
                let _ = reply.send(self.choices(clipboard, history, favorites));
            }
            Command::Rename(id, name, reply) => {
                let _ = reply.send(self.edit(id, Some(name)).await);
            }
            Command::Remove(id, reply) => {
                let _ = reply.send(self.edit(Some(id), None).await);
            }
            Command::Leave(reply) => {
                let _ = reply.send(self.depart().await);
            }
            Command::Cancel(reply) => {
                self.cancel();
                let _ = reply.send(Ok(()));
            }
            Command::Show(reply) => {
                self.cancel();
                let local = match self.identity() {
                    Ok(id) => id,
                    Err(e) => {
                        let _ = reply.send(Err(e));
                        return Ok(());
                    }
                };
                self.pairing.spawn(async move {
                    let (code, task) = match pairing::show(local).await {
                        Ok(result) => result,
                        Err(e) => {
                            let _ = reply.send(Err(pairing_error(e.clone(), true)));
                            return Err(e);
                        }
                    };
                    let code = PairingCode {
                        code: code.replace('-', ""),
                        expires_at: current_timestamp() + 600.0,
                    };
                    if reply.send(Ok(code)).is_err() {
                        return Err(pairing::Error::Cancelled);
                    }
                    task.wait().await
                });
            }
            Command::Enter(code, reply) => {
                self.cancel();
                let local = pairing::Code::parse(&code)
                    .map_err(|e| pairing_error(e, false))
                    .and_then(|_| self.identity());
                match local {
                    Ok(local) => {
                        self.input = Some(reply);
                        self.pairing
                            .spawn(async move { pairing::enter(local, &code).await?.wait().await });
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            Command::Stop(_) => unreachable!(),
            #[cfg(test)]
            Command::Inspect(f) => f(self),
        }
        Ok(())
    }

    async fn event(&mut self, event: Event) -> Result<(), String> {
        match event {
            Event::Connected(peer, path) => {
                log::debug!("Sync connected: {path:?}");
                let link = self
                    .network
                    .as_ref()
                    .ok_or("No network")?
                    .link(&peer)
                    .await
                    .map_err(net_error)?;
                let (outgoing, rx) = mpsc::channel(CONTROL_QUEUE);
                self.writers.spawn(transfer::transmit(link.clone(), rx));
                let mut s = Session {
                    peer: peer.clone(),
                    link,
                    outgoing,
                    version: 0,
                    stream: None,
                    sending: false,
                    rescan: false,
                    favorites_due: 0,
                    catalog: Default::default(),
                    hello: false,
                    remote: None,
                    notified: 0,
                    history_since: Some(0),
                    clipboard: false,
                    favorites: false,
                    sent: None,
                    requests: VecDeque::new(),
                    batch: 0,
                    batches: BTreeMap::new(),
                    questions: BTreeMap::new(),
                };
                s.send(Message::Hello {
                    protocol: PROTOCOL,
                    group: self.group.clone().ok_or("Missing group")?,
                })?;
                self.peers.insert(peer.device.clone(), s);
            }
            Event::Disconnected(peer, reason) => {
                log::debug!("Sync disconnected: {reason:?}");
                self.waiting.retain(|q| q.peer != peer);
                if self.peers.get(&peer.device).is_some_and(|s| s.peer == peer) {
                    self.peers.remove(&peer.device);
                    self.store(|db| db.mark_seen(&peer.device))?;
                    self.publish()?;
                }
            }
            Event::PathChanged(peer, path) => {
                log::debug!("Sync path changed: {} {path:?}", peer.device)
            }
            Event::Removed(id) => {
                if self
                    .group
                    .as_ref()
                    .is_some_and(|g| g.members.iter().any(|m| m.device == id && !m.removed))
                {
                    self.leave()?;
                }
            }
            Event::Message(peer, message) => {
                #[cfg(test)]
                {
                    self.messages += 1;
                }
                if self.peers.get(&peer.device).is_none_or(|s| s.peer != peer) {
                    return Ok(());
                }
                if let Err(e) = self.message(&peer, *message).await {
                    self.fail(&peer);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    fn fail(&mut self, peer: &Peer) {
        if self
            .peers
            .get(&peer.device)
            .is_some_and(|s| s.peer == *peer)
        {
            self.peers[&peer.device].link.close();
        }
    }

    async fn message(&mut self, peer: &Peer, message: Message) -> Result<(), String> {
        let id = &peer.device;
        if !self.peers[id].hello {
            let Message::Hello { group, .. } = message else {
                return Err("Expected sync hello".into());
            };
            self.merge(&group, false).await?;
            if !peer.is_current() {
                return Ok(());
            }
            self.peers.get_mut(id).ok_or("Disconnected")?.hello = true;
            self.store(|db| db.mark_seen(id))?;
            self.publish()?;
            return self.announce();
        }
        match message {
            Message::Hello { .. } => return Err("Repeated sync hello".into()),
            Message::Group { group } => self.merge(&group, false).await?,
            Message::Have {
                have,
                history_since,
                clipboard,
                favorites,
                all_favorites,
            } => {
                self.receive_have(
                    peer,
                    have,
                    history_since,
                    clipboard,
                    favorites,
                    all_favorites,
                )?;
                let waiting = std::mem::take(&mut self.waiting);
                for q in waiting {
                    self.serve(q);
                }
            }
            _ if self.peers[id].remote.is_none() || self.baseline => {
                return Err("Missing sync intervals".into())
            }
            Message::Changes {
                records,
                covers,
                favorites_complete,
            } => self.receive_batch(peer, records, covers, favorites_complete)?,
            Message::Copied { record, live_only } => self.apply(
                Pending {
                    peer: peer.clone(),
                    record: *record,
                    batch: None,
                    live_only,
                },
                None,
            )?,
            Message::AskAge { key, seq } => {
                let millis =
                    self.host
                        .tracker()
                        .age(&key, seq, self.host.sequence(), self.host.now());
                self.peers
                    .get_mut(id)
                    .unwrap()
                    .send(Message::Age { key, seq, millis })?;
            }
            Message::Age { key, seq, millis } => {
                let question = self
                    .peers
                    .get_mut(id)
                    .unwrap()
                    .questions
                    .remove(&(key.clone(), seq));
                if let (Some(Asked { question, live }), Some(age), Some(enabled)) =
                    (question, millis, &self.clipboard)
                {
                    let job = Install {
                        live,
                        key,
                        seq,
                        question,
                        age,
                        answered: self.host.now(),
                        peer: peer.clone(),
                        link: self.peers[id].link.clone(),
                        enabled: Arc::downgrade(enabled),
                    };
                    let host = self.host.clone();
                    let db = self.db.clone();
                    self.installs.spawn_blocking(move || {
                        if host.sequence() == Some(job.question.sequence) && job.link.current() {
                            if let Some(item) = &job.live {
                                if host.install(item, &job)? {
                                    let limit = host.settings().max_history_items;
                                    let (id, trimmed) = db
                                        .lock()
                                        .unwrap()
                                        .save_live_copy(item, &job.peer.device, limit)
                                        .map_err(error)?;
                                    host.tracker().saved_live(&item.id, id);
                                    host.refresh(1, trimmed);
                                }
                            } else {
                                let item = db
                                    .lock()
                                    .unwrap()
                                    .copied_item(&job.key, &job.peer.device, job.seq)
                                    .map_err(error)?;
                                if let Some(item) = item {
                                    host.install(&item, &job)?;
                                }
                            }
                        }
                        Ok(job)
                    });
                }
            }
        }
        Ok(())
    }

    fn recheck(&mut self, job: Install) -> Result<(), String> {
        if job.enabled.strong_count() == 0 || !job.peer.is_current() || !job.link.current() {
            return Ok(());
        }
        let Some(sequence) = self.host.sequence().filter(|n| {
            *n != job.question.sequence
                && self
                    .host
                    .tracker()
                    .received_other(*n, &job.peer.device, job.seq)
        }) else {
            return Ok(());
        };
        let Some(s) = self
            .peers
            .get_mut(&job.peer.device)
            .filter(|s| s.peer == job.peer)
        else {
            return Ok(());
        };
        s.questions.insert(
            (job.key.clone(), job.seq),
            Asked {
                question: Question {
                    sequence,
                    time: self.host.now(),
                },
                live: job.live,
            },
        );
        s.send(Message::AskAge {
            key: job.key,
            seq: job.seq,
        })
    }

    fn serve(&mut self, q: Request) {
        if !q.peer.is_current() || q.reply.is_closed() {
            return;
        }
        let Some(s) = self
            .peers
            .get(&q.peer.device)
            .filter(|s| s.peer == q.peer && s.remote.is_some())
        else {
            self.waiting.push(q);
            return;
        };
        use super::wire::FetchRequest;
        let scope = s.scope(&self.options);
        if scope.since != Some(0) {
            let key = match &q.request {
                FetchRequest::Content { key, .. }
                | FetchRequest::FileList { key, .. }
                | FetchRequest::File { key, .. } => key,
            };
            let allowed = self.store(|db| db.transfer_record(key)).and_then(|record| {
                if record.is_some_and(|r| {
                    r.copy.as_ref().is_some_and(|c| scope.history(c.stamp.time))
                        || (scope.favorites && r.pin.as_ref().is_some_and(|p| p.value.is_some()))
                        || (s.accepts_live(&self.options)
                            && self
                                .host
                                .tracker()
                                .fresh(&r, self.host.sequence(), self.host.now()))
                }) {
                    Ok(())
                } else {
                    Err("Item is outside the shared history".into())
                }
            });
            if let Err(e) = allowed {
                let _ = q.reply.send(Err(net::Error::Endpoint(e)));
                return;
            }
        }
        let payload = match q.request {
            FetchRequest::Content { key, hash } => self
                .store(|db| db.sync_reader())
                .and_then(|reader| match reader {
                    Some(db) => db.sync_payload(&key, &hash, s.favorites).map_err(error),
                    None => self.store(|db| db.sync_payload(&key, &hash, s.favorites)),
                })
                .map(transfer::Response::Content)
                .map_err(net::Error::Endpoint),
            FetchRequest::FileList { ref key, .. } | FetchRequest::File { ref key, .. } => {
                let list = matches!(&q.request, FetchRequest::FileList { .. });
                let links = self.group.as_ref().is_some_and(|g| {
                    g.members
                        .iter()
                        .any(|m| m.device == q.peer.device && m.platform != "windows")
                });
                self.db
                    .lock()
                    .unwrap()
                    .source_paths(key, s.favorites, list)
                    .map(|paths| {
                        transfer::Response::Files(paths.map(|paths| files::Source {
                            paths,
                            catalog: s.catalog.clone(),
                            links,
                            #[cfg(test)]
                            host: self.host.clone(),
                        }))
                    })
                    .map_err(|e| net::Error::Endpoint(error(e)))
            }
        };
        let _ = q.reply.send(payload);
    }

    fn refresh_soon(&mut self) {
        self.refresh_at
            .get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
    }

    async fn step(
        &mut self,
        rx: &mut mpsc::UnboundedReceiver<Command>,
        requests: &mut mpsc::UnboundedReceiver<Request>,
    ) -> Result<bool, String> {
        let deadline = [self.announce_at, self.forward_at, self.refresh_at]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(60));
        tokio::select! {
            cmd = rx.recv() => match cmd {
                None => return Ok(false),
                Some(Command::Stop(done)) => {
                    self.cancel();
                    for s in self.peers.values().filter(|s|s.hello) {
                        if let Err(e) = self.store(|db| db.mark_seen(&s.peer.device)) {
                            log::error!("Sync last seen: {e}");
                        }
                    }
                    self.probes.shutdown().await;
                    for job in self.jobs.values_mut(){job.cancel.take();}
                    while let Some(result)=self.downloads.join_next().await{self.finish_files(result);}
                    self.disconnect();
                    let _ = done.send(());
                    return Ok(false);
                }
                Some(cmd) => self.command(cmd).await?,
            },
            event = async { self.events.as_mut().unwrap().recv().await }, if self.events.is_some() => {
                self.event(event.ok_or("Sync network stopped")?).await?;
            }
            Some(result)=self.downloads.join_next()=>self.finish_files(result),
            Some(result)=self.probes.join_next()=>result.map_err(error)?,
            Some(request) = requests.recv() => self.serve(request),
            Some(result) = self.pairing.join_next() => {
                let input = self.input.take();
                let result = self.paired(result.unwrap_or(Err(pairing::Error::Transport)), input.is_none()).await;
                match &result {
                    Ok(_) => self.host.usage(crate::usage::Metric::Pair),
                    Err(e) if e != "pairing_cancelled" => self.host.usage(crate::usage::Metric::PairFailed),
                    Err(_) => {}
                }
                if let Some(reply) = input {
                    let _ = reply.send(result);
                } else {
                    self.host.paired(match result {
                        Ok(device) => Finished::Success { device },
                        Err(error) => Finished::Failure { error },
                    });
                }
            }
            Some(Err(e)) = self.writers.join_next() => {
                if !e.is_cancelled() { return Err(error(e)); }
            }
            Some(result) = self.history.join_next() => match result {
                Ok((peer, result)) => self.sent_history(peer, result)?,
                Err(e) if e.is_cancelled() => {}
                Err(e) => return Err(error(e)),
            },
            Some(result) = self.installs.join_next() => match result {
                Ok(Ok(job)) => self.recheck(job)?,
                Ok(Err(e)) => log::error!("Sync clipboard: {e}"),
                Err(e) if e.is_cancelled() => {}
                Err(e) => return Err(error(e)),
            },
            Some(result) = self.transfers.join_next() => match result {
                Ok((body, result)) => self.downloaded(body, result)?,
                Err(e) if e.is_cancelled() => {}
                Err(e) => return Err(error(e)),
            },
            _ = self.signal.notified() => self.local_changes()?,
            _ = sleep_until(deadline) => {
                let now = Instant::now();
                if self.refresh_at.is_some_and(|d| d <= now) {
                    self.refresh_at = None;
                    self.host.refresh(std::mem::take(&mut self.added),std::mem::take(&mut self.removed));
                    self.publish()?;
                }
                if self.announce_at.is_some_and(|d| d <= now) {
                    self.announce_at = None;
                    self.announce()?;
                }
                if self.forward_at.is_some_and(|d| d <= now) {
                    self.forward_at = None;
                    let keys = std::mem::take(&mut self.forward).into_iter().collect::<Vec<_>>();
                    self.broadcast(&keys, false)?;
                }
                if self.network.is_none() {
                    self.connect().await?;
                }
            }
        }
        Ok(true)
    }

    pub async fn run(
        mut self,
        mut rx: mpsc::UnboundedReceiver<Command>,
        mut requests: mpsc::UnboundedReceiver<Request>,
    ) {
        if let Err(e) = self.reload() {
            log::error!("Sync startup: {e}");
            return;
        }
        if let Err(e) = self.connect().await {
            log::error!("Sync startup: {e}");
        }
        loop {
            match self.step(&mut rx, &mut requests).await {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => log::error!("Sync: {e}"),
            }
        }
    }
}
