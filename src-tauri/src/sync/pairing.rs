use std::num::NonZeroU32;
use std::time::{Duration, SystemTime};

use futures_util::{Stream, StreamExt};
use iroh::defaults::prod;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::tls::{default_provider, CaTlsConfig};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayUrl, SecretKey};
use iroh_mdns_address_lookup::DiscoveryEvent;
use ring::{
    hmac, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tokio::task::{spawn_blocking, JoinHandle, JoinSet};
use tokio::time::{sleep, timeout, Instant};

use super::frame::{self, SMALL_FRAME};
use super::net::{self, HANDSHAKE};
use super::wire::Group;

const ALPN: &[u8] = b"clipleaf/pair/1";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LIFETIME: Duration = Duration::from_secs(600);
pub(super) const CLIPLEAF_RELAY_HOST: &str = "relay.clipleaf.app";
const RELAYS: [&str; 5] = [
    prod::NA_EAST_RELAY_HOSTNAME,
    prod::NA_WEST_RELAY_HOSTNAME,
    prod::EU_RELAY_HOSTNAME,
    prod::AP_RELAY_HOSTNAME,
    CLIPLEAF_RELAY_HOST,
];
const CLIPLEAF_RELAY: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidCode,
    InvalidRelay,
    InvalidIdentity,
    SameDevice,
    BothGrouped,
    Authentication,
    TooManyAttempts,
    Cancelled,
    Timeout,
    Transport,
    Crypto,
    Protocol,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Identity {
    pub device: String,
    pub name: String,
    pub platform: String,
    pub group: Group,
}

impl Identity {
    fn grouped(&self) -> bool {
        self.group
            .members
            .iter()
            .any(|m| !m.removed && m.device != self.device)
    }

    fn validate(&self) -> Result<(), Error> {
        let valid = |s: &str| s.parse::<EndpointId>().is_ok_and(|id| id.to_string() == s);
        if !valid(&self.device) || self.group.members.iter().any(|m| !valid(&m.device)) {
            return Err(Error::InvalidIdentity);
        }
        if self.grouped() {
            relay_index(&self.group.relay)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    New,
    DisplayJoinsInput,
    InputJoinsDisplay,
}

pub fn decide(display: &Identity, input: &Identity) -> Result<Join, Error> {
    if display.device == input.device {
        return Err(Error::SameDevice);
    }
    match (display.grouped(), input.grouped()) {
        (true, true) => Err(Error::BothGrouped),
        (true, false) => Ok(Join::InputJoinsDisplay),
        (false, true) => Ok(Join::DisplayJoinsInput),
        (false, false) => Ok(Join::New),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Paired {
    pub display: Identity,
    pub input: Identity,
    pub join: Join,
    pub relay: String,
}

pub struct Code([u8; 12]);

impl Code {
    pub fn parse(input: &str) -> Result<Self, Error> {
        let mut bytes = [0; 12];
        let mut len = 0;
        for byte in input.bytes() {
            let c = match byte.to_ascii_uppercase() {
                b'-' | b' ' => continue,
                b'O' => b'0',
                b'I' | b'L' => b'1',
                c if ALPHABET.contains(&c) => c,
                _ => return Err(Error::InvalidCode),
            };
            *bytes.get_mut(len).ok_or(Error::InvalidCode)? = c;
            len += 1;
        }
        if len != bytes.len() {
            return Err(Error::InvalidCode);
        }
        let code = Self(bytes);
        code.relay()?;
        Ok(code)
    }

    fn generate(index: usize) -> Result<Self, Error> {
        let mut code = [0; 12];
        code[0] = *ALPHABET.get(index).ok_or(Error::InvalidRelay)?;
        SystemRandom::new()
            .fill(&mut code[1..])
            .map_err(|_| Error::Crypto)?;
        for c in &mut code[1..] {
            *c = ALPHABET[usize::from(*c & 31)];
        }
        Ok(Self(code))
    }

    fn relay(&self) -> Result<RelayUrl, Error> {
        relay(usize::from(self.0[0] - b'0'))
    }

    fn formatted(&self) -> String {
        let mut text = String::with_capacity(14);
        for (i, &byte) in self.0.iter().enumerate() {
            if i == 4 || i == 8 {
                text.push('-');
            }
            text.push(char::from(byte));
        }
        text
    }

    async fn derive(self) -> Result<Keys, Error> {
        spawn_blocking(move || {
            let mut seed = [0; 32];
            let iterations = NonZeroU32::new(200_000).ok_or(Error::Crypto)?;
            pbkdf2::derive(
                pbkdf2::PBKDF2_HMAC_SHA256,
                iterations,
                b"clipleaf/pair/1",
                &self.0,
                &mut seed,
            );
            let master = hmac::Key::new(hmac::HMAC_SHA256, &seed);
            let secret = hmac::sign(&master, b"endpoint");
            let auth = hmac::sign(&master, b"challenge");
            Ok(Keys {
                secret: SecretKey::from_bytes(
                    secret.as_ref().try_into().map_err(|_| Error::Crypto)?,
                ),
                auth: hmac::Key::new(hmac::HMAC_SHA256, auth.as_ref()),
            })
        })
        .await
        .map_err(|_| Error::Crypto)?
    }
}

struct Keys {
    secret: SecretKey,
    auth: hmac::Key,
}

fn relay(index: usize) -> Result<RelayUrl, Error> {
    let host = RELAYS.get(index).ok_or(Error::InvalidRelay)?;
    format!("https://{host}")
        .parse()
        .map_err(|_| Error::InvalidRelay)
}

fn relay_index(value: &str) -> Result<usize, Error> {
    let url: RelayUrl = value.parse().map_err(|_| Error::InvalidRelay)?;
    (0..RELAYS.len())
        .find(|&i| relay(i).as_ref() == Ok(&url))
        .ok_or(Error::InvalidRelay)
}

pub(crate) async fn phone_relay() -> Result<RelayUrl, String> {
    let index = select_relay()
        .await
        .map_err(|e| format!("{e:?}"))?
        .ok_or("Relay unreachable")?;
    relay(index).map_err(|e| format!("{e:?}"))
}

async fn select_relay() -> Result<Option<usize>, Error> {
    let tls = CaTlsConfig::default()
        .client_config(default_provider())
        .map_err(|_| Error::Crypto)?;
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|_| Error::Transport)?;
    let ping = |index: usize| {
        let host = RELAYS[index].trim_end_matches('.');
        let request = client.get(format!("https://{host}/ping"));
        async move {
            let response = request.send().await.ok()?;
            response.status().is_success().then_some(index)
        }
    };
    if let Some(index) = ping(CLIPLEAF_RELAY).await {
        return Ok(Some(index));
    }
    let mut probes = JoinSet::new();
    for index in 0..CLIPLEAF_RELAY {
        probes.spawn(ping(index));
    }
    while let Some(result) = probes.join_next().await {
        if let Some(index) = result.map_err(|_| Error::Transport)? {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

pub struct Pairing {
    cancel: oneshot::Sender<()>,
    result: JoinHandle<Result<Paired, Error>>,
}

impl Pairing {
    pub async fn wait(self) -> Result<Paired, Error> {
        let Self {
            cancel: _cancel,
            result,
        } = self;
        result.await.map_err(|_| Error::Transport)?
    }

    #[cfg(test)]
    pub async fn cancel(self) -> Result<Paired, Error> {
        let _ = self.cancel.send(());
        self.result.await.map_err(|_| Error::Transport)?
    }
}

async fn expiry() {
    let start = Instant::now();
    let wall = SystemTime::now();
    while start.elapsed().max(wall.elapsed().unwrap_or_default()) < LIFETIME {
        sleep(Duration::from_secs(1)).await;
    }
}

fn launch(
    endpoint: Endpoint,
    work: impl std::future::Future<Output = Result<Paired, Error>> + Send + 'static,
) -> Pairing {
    let (cancel, rx) = oneshot::channel();
    let result = tokio::spawn(async move {
        let result = tokio::select! {
            biased;
            _ = rx => Err(Error::Cancelled),
            _ = expiry() => Err(Error::Timeout),
            result = work => result,
        };
        endpoint.close().await;
        result
    });
    Pairing { cancel, result }
}

pub async fn show(mut local: Identity) -> Result<(String, Pairing), Error> {
    local.validate()?;
    let index = if local.grouped() {
        relay_index(&local.group.relay)?
    } else {
        select_relay().await?.unwrap_or_else(|| {
            log::warn!("sync relay probes unreachable, pairing over LAN");
            CLIPLEAF_RELAY
        })
    };
    let code = Code::generate(index)?;
    let url = code.relay()?;
    local.group.relay = url.to_string();
    let formatted = code.formatted();
    let keys = code.derive().await?;
    let endpoint = net::builder(keys.secret, Some(url), ALPN)
        .bind()
        .await
        .map_err(|_| Error::Transport)?;
    let mdns = net::discovery(&endpoint, true);
    let work = display(endpoint.clone(), local, keys.auth, mdns);
    Ok((formatted, launch(endpoint, work)))
}

pub async fn enter(mut local: Identity, text: &str) -> Result<Pairing, Error> {
    local.validate()?;
    let code = Code::parse(text)?;
    let url = code.relay()?;
    if !local.grouped() {
        local.group.relay = url.to_string();
    }
    let keys = code.derive().await?;
    let endpoint = net::builder(SecretKey::generate(), Some(url.clone()), ALPN)
        .alpns(Vec::new())
        .bind()
        .await
        .map_err(|_| Error::Transport)?;
    let mdns = net::discovery(&endpoint, false);
    let addr = EndpointAddr::new(keys.secret.public()).with_relay_url(url);
    let work = input(endpoint.clone(), addr, local, keys.auth, mdns);
    Ok(launch(endpoint, work))
}

async fn display(
    endpoint: Endpoint,
    local: Identity,
    auth: hmac::Key,
    mut mdns: impl Stream<Item = DiscoveryEvent> + Unpin,
) -> Result<Paired, Error> {
    let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    let mut failures = 0;
    loop {
        let incoming = tokio::select! {
            Some(_) = mdns.next() => continue,
            incoming = endpoint.accept() => incoming.ok_or(Error::Transport)?,
        };
        let Some((incoming, _permit)) = net::admit(incoming, &slots) else {
            continue;
        };
        let attempt = async {
            let connection = incoming.await.map_err(|_| Error::Transport)?;
            exchange(&connection, &local, &auth, true).await
        };
        let attempt = timeout(HANDSHAKE, attempt);
        tokio::pin!(attempt);
        let result = loop {
            tokio::select! {
                result = &mut attempt => break result,
                incoming = endpoint.accept() => incoming.ok_or(Error::Transport)?.refuse(),
                Some(_) = mdns.next() => {}
            }
        };
        match result {
            Ok(Err(Error::Authentication | Error::Protocol)) | Err(_) => {
                failures += 1;
                if failures == 5 {
                    return Err(Error::TooManyAttempts);
                }
            }
            Ok(Err(Error::Transport)) => continue,
            Ok(result) => return result,
        }
    }
}

async fn input(
    endpoint: Endpoint,
    mut addr: EndpointAddr,
    local: Identity,
    auth: hmac::Key,
    mut mdns: impl Stream<Item = DiscoveryEvent> + Unpin,
) -> Result<Paired, Error> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let base = addr.clone();
    loop {
        let target = addr.clone();
        let dial = async {
            match timeout(HANDSHAKE, endpoint.connect(target, ALPN)).await {
                Ok(Ok(connection)) => Some(connection),
                _ => {
                    sleep(Duration::from_secs(1)).await;
                    None
                }
            }
        };
        tokio::pin!(dial);
        let connected = loop {
            tokio::select! {
                _ = tokio::time::sleep_until(deadline) => return Err(Error::Timeout),
                result = &mut dial => break result,
                Some(event) = mdns.next() => {
                    let DiscoveryEvent::Discovered { endpoint_info, .. } = event else { continue };
                    if endpoint_info.endpoint_id == addr.id {
                        let mut updated = base.clone();
                        for ip in endpoint_info.ip_addrs() {
                            updated = updated.with_ip_addr(*ip);
                        }
                        addr = updated;
                    }
                }
            }
        };
        if let Some(connection) = connected {
            return timeout(HANDSHAKE, exchange(&connection, &local, &auth, false))
                .await
                .map_err(|_| Error::Timeout)?;
        }
    }
}

async fn challenge(
    connection: &Connection,
    send: &mut SendStream,
    recv: &mut RecvStream,
    auth: &hmac::Key,
    display: bool,
) -> Result<(), Error> {
    let mut data = [0; 97];
    connection
        .export_keying_material(&mut data[1..33], b"EXPORTER-ClipLeaf-Pair-v1", ALPN)
        .map_err(|_| Error::Crypto)?;
    let (first, second) = data[33..].split_at_mut(32);
    let (ours, theirs) = if display {
        (first, second)
    } else {
        (second, first)
    };
    SystemRandom::new().fill(ours).map_err(|_| Error::Crypto)?;
    send.write_all(ours).await.map_err(|_| Error::Transport)?;
    recv.read_exact(theirs)
        .await
        .map_err(|_| Error::Authentication)?;
    data[0] = u8::from(display);
    let tag = hmac::sign(auth, &data);
    if !display {
        send.write_all(tag.as_ref())
            .await
            .map_err(|_| Error::Transport)?;
    }
    let mut response = [0; 32];
    recv.read_exact(&mut response)
        .await
        .map_err(|_| Error::Authentication)?;
    data[0] ^= 1;
    hmac::verify(auth, &data, &response).map_err(|_| Error::Authentication)?;
    if display {
        send.write_all(tag.as_ref())
            .await
            .map_err(|_| Error::Transport)?;
    }
    Ok(())
}

async fn exchange(
    connection: &Connection,
    local: &Identity,
    auth: &hmac::Key,
    showing: bool,
) -> Result<Paired, Error> {
    let (mut send, mut recv) = if showing {
        connection.accept_bi().await
    } else {
        connection.open_bi().await
    }
    .map_err(|_| Error::Transport)?;
    challenge(connection, &mut send, &mut recv, auth, showing).await?;
    frame::write(&mut send, local)
        .await
        .map_err(|_| Error::Protocol)?;
    let remote: Identity = frame::read(&mut recv, SMALL_FRAME)
        .await
        .map_err(|_| Error::Protocol)?;
    remote.validate()?;
    let (display, input) = if showing {
        (local.clone(), remote)
    } else {
        (remote, local.clone())
    };
    let decision = decide(&display, &input);
    send.write_all(&[1]).await.map_err(|_| Error::Transport)?;
    send.finish().map_err(|_| Error::Transport)?;
    let mut ack = [0];
    recv.read_exact(&mut ack)
        .await
        .map_err(|_| Error::Transport)?;
    if ack != [1] {
        return Err(Error::Protocol);
    }
    if showing {
        if send
            .stopped()
            .await
            .map_err(|_| Error::Transport)?
            .is_some()
        {
            return Err(Error::Transport);
        }
        connection.close(0u32.into(), b"paired");
    } else {
        match connection.closed().await {
            iroh::endpoint::ConnectionError::ApplicationClosed(close)
                if close.error_code.into_inner() == 0 && close.reason.as_ref() == b"paired" => {}
            _ => return Err(Error::Transport),
        }
    }
    let join = decision?;
    let relay = match join {
        Join::New | Join::InputJoinsDisplay => display.group.relay.clone(),
        Join::DisplayJoinsInput => input.group.relay.clone(),
    };
    Ok(Paired {
        display,
        input,
        join,
        relay,
    })
}

#[cfg(test)]
pub(crate) mod tests;
