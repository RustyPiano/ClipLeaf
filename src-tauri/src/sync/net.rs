use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

use futures_util::{Stream, StreamExt};
use iroh::address_lookup::{AddrFilter, AddressLookup, EndpointData};
use iroh::endpoint::{
    presets, ConnectError, ConnectingError, Connection, ConnectionError, Incoming, RecvStream,
    SendStream,
};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, Watcher};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use tokio::sync::{mpsc, oneshot, OwnedSemaphorePermit, Semaphore};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{interval, sleep_until, timeout, Instant};
use uuid::Uuid;

use crate::storage::current_timestamp;

use super::frame::{self, MAX_FRAME};
use super::wire::{FetchRequest, Member, Message};

mod streams;
use streams::{serve, Outgoing};
pub use streams::{Reader, Writer};

pub(super) const ALPN: &[u8] = b"clipleaf/sync/1";
pub(super) const HANDSHAKE: Duration = Duration::from_secs(8);
const RETRY: [u64; 5] = [1, 2, 5, 15, 30];
const STALE_RETRY: [u64; 9] = [1, 2, 5, 15, 30, 60, 120, 300, 600];
const STALE_AFTER: f64 = 86400.0;
const STABLE: Duration = Duration::from_secs(30);
const MAX_ADDRESSES: usize = 256;
const REMOVED: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidDevice,
    InvalidRelay,
    Endpoint(String),
    Disconnected,
    Removed,
    Cancelled,
    Frame(frame::Error),
    Timeout,
}

#[derive(Debug, Clone)]
pub struct Peer {
    pub device: String,
    session: Weak<()>,
}

impl Peer {
    pub fn is_current(&self) -> bool {
        self.session.strong_count() != 0
    }
}

impl PartialEq for Peer {
    fn eq(&self, other: &Self) -> bool {
        self.device == other.device && self.session.ptr_eq(&other.session)
    }
}

impl Eq for Peer {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Path {
    pub direct: bool,
    pub rtt: Duration,
}

#[derive(Debug)]
pub enum Event {
    Connected(Peer, Option<Path>),
    Message(Peer, Box<Message>),
    PathChanged(Peer, Path),
    Disconnected(Peer, Error),
    Removed(String),
}

type Delivery = (Event, Option<OwnedSemaphorePermit>);
type Handler = Arc<
    dyn Fn(Peer, FetchRequest, Writer) -> Pin<Box<dyn Future<Output = Result<(), Error>> + Send>>
        + Send
        + Sync,
>;

pub struct Events(mpsc::UnboundedReceiver<Delivery>);

impl Events {
    pub async fn recv(&mut self) -> Option<Event> {
        while let Some((event, _)) = self.0.recv().await {
            match &event {
                Event::Connected(peer, _)
                | Event::Message(peer, _)
                | Event::PathChanged(peer, _)
                    if !peer.is_current() =>
                {
                    continue
                }
                _ => return Some(event),
            }
        }
        None
    }
}

pub(super) fn builder(
    secret: SecretKey,
    relay: Option<RelayUrl>,
    alpn: &[u8],
) -> iroh::endpoint::Builder {
    let mode = match relay {
        Some(url) => RelayMode::custom([url]),
        None => RelayMode::Disabled,
    };
    Endpoint::builder(presets::Minimal)
        .secret_key(secret)
        .relay_mode(mode)
        .alpns(vec![alpn.to_vec()])
}

pub(super) fn discovery(
    endpoint: &Endpoint,
    advertise: bool,
) -> impl Stream<Item = DiscoveryEvent> + Unpin + Send + 'static {
    let service = endpoint.clone();
    let monitor = endpoint.clone();
    recovering_discovery(
        move || start_discovery(service.clone(), advertise),
        move || {
            let mut addresses = monitor.watch_addr();
            async move {
                let _ = addresses.updated().await;
            }
        },
    )
}

fn recovering_discovery<S, Start, Change>(
    start: impl Fn() -> Start + Send + 'static,
    changed: impl Fn() -> Change + Send + 'static,
) -> impl Stream<Item = DiscoveryEvent> + Unpin + Send + 'static
where
    S: Stream<Item = DiscoveryEvent> + Unpin + Send + 'static,
    Start: Future<Output = Result<S, Error>> + Send + 'static,
    Change: Future<Output = ()> + Send + 'static,
{
    futures_util::stream::unfold(
        (start, changed, None::<S>),
        |(start, changed, mut live)| async move {
            let mut logged = false;
            loop {
                let failure = match &mut live {
                    Some(events) => match events.next().await {
                        Some(event) => return Some((event, (start, changed, live))),
                        None => Error::Disconnected,
                    },
                    None => match start().await {
                        Ok(events) => {
                            live = Some(events);
                            continue;
                        }
                        Err(error) => error,
                    },
                };
                live = None;
                if !logged {
                    log::error!("sync discovery unavailable: {failure:?}");
                    logged = true;
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                    _ = changed() => {}
                }
            }
        },
    )
    .boxed()
}

async fn start_discovery(
    endpoint: Endpoint,
    advertise: bool,
) -> Result<impl Stream<Item = DiscoveryEvent> + Unpin + Send + 'static, Error> {
    let mdns = MdnsAddressLookup::builder()
        .service_name("clipleaf")
        .discovery_cadence(Duration::from_secs(3))
        .addr_filter(AddrFilter::ip_only())
        .advertise(advertise)
        .build(endpoint.id())
        .map_err(|e| Error::Endpoint(e.to_string()))?;
    let mut addresses = endpoint.watch_addr();
    let events = mdns.subscribe().await;
    mdns.publish(&EndpointData::from(addresses.get()));
    Ok(futures_util::stream::unfold((events, mdns, addresses), |(mut events, mdns, mut addresses)| async move {
        loop {
            tokio::select! {
                event = events.next() => return event.map(|item| (item, (events, mdns, addresses))),
                updated = addresses.updated() => mdns.publish(&EndpointData::from(updated.ok()?)),
            }
        }
    }).boxed())
}

type Heartbeat = Arc<std::sync::Mutex<(SystemTime, Instant)>>;

#[derive(Clone)]
pub(super) struct Link {
    heartbeat: Heartbeat,
    connection: Connection,
    outgoing: mpsc::Sender<Outgoing>,
}

#[derive(Default)]
struct Members {
    active: BTreeSet<EndpointId>,
    removed: BTreeSet<EndpointId>,
    seen: BTreeMap<EndpointId, f64>,
}

enum Command {
    Members(Members, oneshot::Sender<()>),
    Link(Peer, oneshot::Sender<Option<Link>>),
}

struct Running {
    endpoint: Endpoint,
    commands: mpsc::Sender<Command>,
    task: JoinSet<()>,
}

pub struct Network {
    secret: SecretKey,
    relay: RelayUrl,
    events: mpsc::UnboundedSender<Delivery>,
    handler: Handler,
    running: Option<Running>,
}

impl Network {
    #[cfg(test)]
    pub(super) fn local<F, Fut>(
        endpoint: Endpoint,
        addresses: Vec<EndpointAddr>,
        handler: F,
    ) -> (Self, Events)
    where
        F: Fn(Peer, FetchRequest, Writer) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), Error>> + Send + 'static,
    {
        let (events, rx) = mpsc::unbounded_channel();
        let handler: Handler = Arc::new(move |p, q, w| Box::pin(handler(p, q, w)));
        let discovery = futures_util::stream::iter(addresses.into_iter().map(|addr| {
            DiscoveryEvent::Discovered {
                endpoint_info: addr.into(),
                last_updated: None,
            }
        }));
        let secret = endpoint.secret_key().clone();
        let running = Running::spawn(endpoint, None, events.clone(), handler.clone(), discovery);
        (
            Self {
                secret,
                relay: "https://localhost/".parse().unwrap(),
                events,
                handler,
                running: Some(running),
            },
            Events(rx),
        )
    }

    pub async fn start<F, Fut>(
        key: &[u8; 32],
        relay: &str,
        members: &[Member],
        seen: &BTreeMap<String, f64>,
        handler: F,
    ) -> Result<(Self, Events), Error>
    where
        F: Fn(Peer, FetchRequest, Writer) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), Error>> + Send + 'static,
    {
        let (events, rx) = mpsc::unbounded_channel();
        let mut network = Self {
            secret: SecretKey::from_bytes(key),
            relay: relay.parse().map_err(|_| Error::InvalidRelay)?,
            handler: Arc::new(move |peer, request, writer| {
                Box::pin(handler(peer, request, writer))
            }),
            events,
            running: None,
        };
        network.update_members(members, seen).await?;
        Ok((network, Events(rx)))
    }

    pub async fn update_members(
        &mut self,
        members: &[Member],
        seen: &BTreeMap<String, f64>,
    ) -> Result<(), Error> {
        let mut ids = Members::default();
        let local = self.secret.public();
        for member in members {
            let id = member
                .device
                .parse::<EndpointId>()
                .map_err(|_| Error::InvalidDevice)?;
            if id == local && member.removed {
                return self.shutdown().await;
            }
            if member.removed {
                ids.removed.insert(id);
            } else if id != local {
                ids.active.insert(id);
                if let Some(time) = seen.get(&member.device) {
                    ids.seen.insert(id, *time);
                }
            }
        }
        if !ids.active.is_disjoint(&ids.removed) {
            return Err(Error::InvalidDevice);
        }
        if ids.active.is_empty() {
            if let Some(running) = &self.running {
                running.update(ids).await?;
            }
            return self.shutdown().await;
        }
        if self.running.is_none() {
            let endpoint = builder(self.secret.clone(), Some(self.relay.clone()), ALPN)
                .bind()
                .await
                .map_err(|e| Error::Endpoint(e.to_string()))?;
            let mdns = discovery(&endpoint, true);
            self.running = Some(Running::spawn(
                endpoint,
                Some(self.relay.clone()),
                self.events.clone(),
                self.handler.clone(),
                mdns,
            ));
        }
        self.running
            .as_ref()
            .ok_or(Error::Disconnected)?
            .update(ids)
            .await
    }

    pub(super) async fn link(&self, peer: &Peer) -> Result<Link, Error> {
        let (reply, rx) = oneshot::channel();
        self.running
            .as_ref()
            .ok_or(Error::Disconnected)?
            .commands
            .send(Command::Link(peer.clone(), reply))
            .await
            .map_err(|_| Error::Disconnected)?;
        rx.await.ok().flatten().ok_or(Error::Disconnected)
    }

    #[cfg(test)]
    pub async fn send(&self, peer: &Peer, message: &Message) -> Result<(), Error> {
        self.link(peer).await?.send(message).await
    }

    #[cfg(test)]
    pub async fn fetch(&self, peer: &Peer, request: &FetchRequest) -> Result<Reader, Error> {
        self.link(peer).await?.fetch(request).await
    }
}

impl Link {
    pub(super) fn close(&self) {
        self.connection.close(0u32.into(), b"sync interrupted");
    }

    pub(super) fn current(&self) -> bool {
        self.connection.close_reason().is_none()
            && !woke(
                *self.heartbeat.lock().unwrap(),
                (SystemTime::now(), Instant::now()),
            )
    }

    pub(super) async fn open_history(&self) -> Result<SendStream, Error> {
        let stream = self
            .connection
            .open_uni()
            .await
            .map_err(|_| Error::Disconnected)?;
        stream.set_priority(1).map_err(|_| Error::Disconnected)?;
        Ok(stream)
    }

    pub(super) async fn send(&self, message: &Message) -> Result<(), Error> {
        frame::validate(message).map_err(Error::Frame)?;
        let data = frame::encode(message, MAX_FRAME).map_err(Error::Frame)?;
        let (done, rx) = oneshot::channel();
        self.outgoing
            .send(Outgoing { data, done })
            .await
            .map_err(|_| Error::Disconnected)?;
        rx.await.map_err(|_| Error::Disconnected)
    }

    pub(super) async fn fetch(&self, request: &FetchRequest) -> Result<Reader, Error> {
        Reader::open(&self.connection, request).await
    }
}

impl Network {
    async fn shutdown(&mut self) -> Result<(), Error> {
        if let Some(mut running) = self.running.take() {
            drop(running.commands);
            let result = running.task.join_next().await;
            if tokio::time::timeout(Duration::from_secs(2), running.endpoint.close())
                .await
                .is_err()
            {
                log::warn!("Timed out closing sync endpoint");
            }
            result
                .ok_or(Error::Disconnected)?
                .map_err(|e| Error::Endpoint(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn stop(mut self) -> Result<(), Error> {
        self.shutdown().await
    }
}

struct Active {
    since: Instant,
    lifetime: Arc<()>,
    peer: Peer,
    remote_round: [u8; 16],
    link: Link,
    task: AbortHandle,
}

struct Slot {
    round: Uuid,
    retry: usize,
    due: Instant,
    dial: Option<AbortHandle>,
    pending: Option<(Instant, Candidate)>,
    active: Option<Active>,
    last_seen: Option<f64>,
}

impl Slot {
    fn new() -> Self {
        Self {
            round: Uuid::new_v4(),
            retry: 0,
            due: Instant::now(),
            dial: None,
            pending: None,
            active: None,
            last_seen: None,
        }
    }

    fn retry_now(&mut self) {
        if let Some(dial) = self.dial.take() {
            dial.abort();
        }
        self.due = Instant::now();
    }

    fn closed(&mut self, since: Instant) {
        self.last_seen = Some(current_timestamp());
        if since.elapsed() >= STABLE {
            self.retry = 0;
        }
        self.failed();
    }

    fn failed(&mut self) {
        let stale = self
            .last_seen
            .is_some_and(|seen| current_timestamp() - seen > STALE_AFTER);
        let table: &[u64] = if stale { &STALE_RETRY } else { &RETRY };
        self.due = Instant::now() + Duration::from_secs(table[self.retry.min(table.len() - 1)]);
        let cap = if stale {
            STALE_RETRY.len() - 1
        } else {
            RETRY.len() - 1
        };
        self.retry = (self.retry + 1).min(cap);
    }
}

struct Candidate {
    reply: Option<Uuid>,
    connection: Connection,
    send: SendStream,
    recv: RecvStream,
    remote_round: [u8; 16],
}

enum Outcome {
    Incoming(Connection, OwnedSemaphorePermit),
    Failed,
    Ready(EndpointId, Uuid, bool, Result<Candidate, Error>),
    Closed(EndpointId, Peer, Error),
}

struct Manager {
    heartbeat: Heartbeat,
    endpoint: Endpoint,
    relay: Option<RelayUrl>,
    addresses: BTreeMap<EndpointId, EndpointAddr>,
    slots: BTreeMap<EndpointId, Slot>,
    removed: BTreeSet<EndpointId>,
    tasks: JoinSet<Outcome>,
    events: mpsc::UnboundedSender<Delivery>,
    permits: Arc<Semaphore>,
    handler: Handler,
}

impl Running {
    fn spawn(
        endpoint: Endpoint,
        relay: Option<RelayUrl>,
        events: mpsc::UnboundedSender<Delivery>,
        handler: Handler,
        discovery: impl Stream<Item = DiscoveryEvent> + Unpin + Send + 'static,
    ) -> Self {
        let (commands, rx) = mpsc::channel(16);
        let mut task = JoinSet::new();
        let manager = Manager::new(endpoint.clone(), relay, events, handler);
        task.spawn(manager.run(rx, discovery));
        Self {
            endpoint,
            commands,
            task,
        }
    }

    async fn update(&self, ids: Members) -> Result<(), Error> {
        let (done, rx) = oneshot::channel();
        self.commands
            .send(Command::Members(ids, done))
            .await
            .map_err(|_| Error::Disconnected)?;
        rx.await.map_err(|_| Error::Disconnected)
    }
}

fn address(id: EndpointId, local: Option<&EndpointAddr>, relay: Option<&RelayUrl>) -> EndpointAddr {
    let mut addr = EndpointAddr::new(id);
    if let Some(local) = local {
        for ip in local.ip_addrs() {
            addr = addr.with_ip_addr(*ip);
        }
    }
    if let Some(url) = relay {
        addr = addr.with_relay_url(url.clone());
    }
    addr
}

fn connection_error(reason: ConnectionError) -> Error {
    match reason {
        ConnectionError::ApplicationClosed(close)
            if close.error_code.into_inner() == u64::from(REMOVED) =>
        {
            Error::Removed
        }
        _ => Error::Disconnected,
    }
}

fn connect_error(error: ConnectError) -> Error {
    match error {
        ConnectError::Connection { source, .. }
        | ConnectError::Connecting {
            source: ConnectingError::ConnectionError { source, .. },
            ..
        } => connection_error(source),
        _ => Error::Disconnected,
    }
}

fn reject(connection: &Connection, removed: bool) {
    if removed {
        connection.close(REMOVED.into(), b"removed");
    } else {
        connection.close(1u32.into(), b"not a member");
    }
}

async fn negotiate(
    connection: Connection,
    round: Uuid,
    local: EndpointId,
) -> Result<Candidate, Error> {
    let failure = || {
        connection
            .close_reason()
            .map_or(Error::Disconnected, connection_error)
    };
    let outgoing = connection.side().is_client();
    let choose = local < connection.remote_id();
    let (mut send, mut recv) = if outgoing {
        connection.open_bi().await
    } else {
        connection.accept_bi().await
    }
    .map_err(|_| failure())?;
    send.set_priority(2).map_err(|_| failure())?;
    if outgoing && choose {
        send.write_all(&[1]).await.map_err(|_| failure())?;
    } else if !outgoing && !choose {
        let mut start = [0];
        recv.read_exact(&mut start).await.map_err(|_| failure())?;
        if start != [1] {
            return Err(Error::Frame(frame::Error::Invalid));
        }
    }
    if !choose {
        send.write_all(round.as_bytes())
            .await
            .map_err(|_| failure())?;
    }
    let mut remote_round = [0; 16];
    recv.read_exact(&mut remote_round)
        .await
        .map_err(|_| failure())?;
    Ok(Candidate {
        connection,
        send,
        recv,
        remote_round,
        reply: choose.then_some(round),
    })
}

pub(super) fn admit(
    incoming: Incoming,
    slots: &Arc<Semaphore>,
) -> Option<(Incoming, OwnedSemaphorePermit)> {
    let Ok(permit) = slots.clone().try_acquire_owned() else {
        incoming.refuse();
        return None;
    };
    if !incoming.remote_addr_validated() {
        if let Err(e) = incoming.retry() {
            log::warn!("Sync address retry: {e:?}");
        }
        return None;
    }
    Some((incoming, permit))
}

async fn accept(incoming: Incoming, permit: OwnedSemaphorePermit) -> Outcome {
    match timeout(HANDSHAKE, async { incoming.await }).await {
        Ok(Ok(connection)) => Outcome::Incoming(connection, permit),
        _ => Outcome::Failed,
    }
}

fn woke(last: (SystemTime, Instant), now: (SystemTime, Instant)) -> bool {
    let wall = now
        .0
        .duration_since(last.0)
        .unwrap_or_else(|e| e.duration());
    let elapsed = now.1.saturating_duration_since(last.1);
    wall.abs_diff(elapsed) > Duration::from_secs(5) || elapsed > Duration::from_secs(6)
}

impl Manager {
    fn new(
        endpoint: Endpoint,
        relay: Option<RelayUrl>,
        events: mpsc::UnboundedSender<Delivery>,
        handler: Handler,
    ) -> Self {
        Self {
            endpoint,
            relay,
            addresses: BTreeMap::new(),
            heartbeat: Arc::new(std::sync::Mutex::new((SystemTime::now(), Instant::now()))),
            slots: BTreeMap::new(),
            removed: BTreeSet::new(),
            tasks: JoinSet::new(),
            events,
            handler,
            permits: Arc::new(Semaphore::new(8)),
        }
    }

    fn set_members(&mut self, ids: Members) {
        let Members {
            active,
            removed,
            seen,
        } = ids;
        self.removed = removed;
        let departed: Vec<_> = self
            .slots
            .keys()
            .filter(|id| !active.contains(*id))
            .copied()
            .collect();
        for id in departed {
            self.disconnect(id, Error::Disconnected);
            self.slots.remove(&id);
        }
        for id in active {
            let slot = self.slots.entry(id).or_insert_with(Slot::new);
            if let Some(time) = seen.get(&id) {
                slot.last_seen = Some(slot.last_seen.map_or(*time, |old| old.max(*time)));
            }
            if slot.dial.is_none() && slot.active.is_none() {
                slot.due = Instant::now();
            }
        }
    }

    fn discovered(&mut self, addr: EndpointAddr) {
        let id = addr.id;
        if self.addresses.get(&id) == Some(&addr) {
            return;
        }
        if self.addresses.len() >= MAX_ADDRESSES && !self.addresses.contains_key(&id) {
            if !self.slots.contains_key(&id) {
                return;
            }
            let Some(evict) = self
                .addresses
                .keys()
                .find(|key| !self.slots.contains_key(*key))
                .copied()
            else {
                return;
            };
            self.addresses.remove(&evict);
        }
        self.addresses.insert(id, addr);
        if let Some(slot) = self.slots.get_mut(&id) {
            if slot.dial.is_none() && slot.active.is_none() {
                slot.due = Instant::now();
            }
        }
    }

    async fn run(
        mut self,
        mut commands: mpsc::Receiver<Command>,
        mut discovery: impl Stream<Item = DiscoveryEvent> + Unpin,
    ) {
        let handshakes = Arc::new(Semaphore::new(16));
        let mut clock = interval(Duration::from_secs(1));
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut previous = (SystemTime::now(), Instant::now());
        let mut addresses = self.endpoint.watch_addr();
        loop {
            let next = self.dial_due();
            tokio::select! {
                cmd = commands.recv() => match cmd {
                    Some(Command::Members(ids, done)) => {
                        self.set_members(ids);
                        let _ = done.send(());
                    }
                    Some(Command::Link(peer, reply)) => {
                        let link = peer.device.parse::<EndpointId>().ok()
                            .and_then(|id| self.slots.get(&id))
                            .and_then(|slot| slot.active.as_ref())
                            .filter(|active| active.peer == peer)
                            .map(|active| active.link.clone());
                        let _ = reply.send(link);
                    }
                    None => break,
                },
                _ = self.events.closed() => break,
                incoming = self.endpoint.accept() => {
                    let Some(incoming) = incoming else { break };
                    if let Some((incoming, permit)) = admit(incoming, &handshakes) {
                        self.tasks.spawn(accept(incoming, permit));
                    }
                }
                Some(result) = self.tasks.join_next_with_id(), if !self.tasks.is_empty() => {
                    match result {
                        Ok((task, outcome)) => self.complete(task, outcome),
                        Err(error) if error.is_cancelled() => {}
                        Err(error) => {
                            log::error!("sync task failed: {error}");
                            break;
                        }
                    }
                }
                _ = sleep_until(next) => {}
                changed = addresses.updated() => {
                    if changed.is_err() { break; }
                    for slot in self.slots.values_mut() {
                        slot.retry_now();
                    }
                }
                Some(event) = discovery.next() => match event {
                    DiscoveryEvent::Discovered { endpoint_info, .. } => {
                        self.discovered(endpoint_info.into_endpoint_addr());
                    }
                    DiscoveryEvent::Expired { endpoint_id } => {
                        self.addresses.remove(&endpoint_id);
                    }
                    _ => {}
                },
                _ = clock.tick() => {
                    let now = (SystemTime::now(), Instant::now());
                    if woke(previous, now) {
                        self.close_all();
                        self.tasks.shutdown().await;
                        self.endpoint.network_change().await;
                    }
                    previous = now;
                    *self.heartbeat.lock().unwrap()=now;
                }
            }
        }
        self.close_all();
        self.tasks.shutdown().await;
    }

    fn dial_due(&mut self) -> Instant {
        let now = Instant::now();
        let mut next = now + Duration::from_secs(30);
        let mut ready = Vec::new();
        for (&id, slot) in &mut self.slots {
            if let Some((until, _)) = slot.pending.as_ref() {
                if *until > now {
                    next = next.min(*until);
                } else if let Some((_, candidate)) = slot.pending.take() {
                    ready.push((id, candidate));
                    continue;
                }
            }
            if slot.active.is_some() || slot.dial.is_some() {
                continue;
            }
            if slot.due > now {
                next = next.min(slot.due);
                continue;
            }
            let addr = address(id, self.addresses.get(&id), self.relay.as_ref());
            let endpoint = self.endpoint.clone();
            let round = slot.round;
            slot.dial = Some(self.tasks.spawn(async move {
                let result = timeout(HANDSHAKE, async {
                    let connection = endpoint.connect(addr, ALPN).await.map_err(connect_error)?;
                    negotiate(connection, round, endpoint.id()).await
                })
                .await
                .unwrap_or(Err(Error::Timeout));
                Outcome::Ready(id, round, true, result)
            }));
        }
        for (id, candidate) in ready {
            self.activate(id, candidate);
        }
        next
    }

    fn complete(&mut self, task: tokio::task::Id, outcome: Outcome) {
        match outcome {
            Outcome::Failed => {}
            Outcome::Incoming(connection, permit) => {
                let id = connection.remote_id();
                let Some(slot) = self.slots.get(&id) else {
                    reject(&connection, self.removed.contains(&id));
                    return;
                };
                let round = slot.round;
                let local = self.endpoint.id();
                self.tasks.spawn(async move {
                    let _permit = permit;
                    let result = timeout(HANDSHAKE, negotiate(connection, round, local))
                        .await
                        .unwrap_or(Err(Error::Timeout));
                    Outcome::Ready(id, round, false, result)
                });
            }
            Outcome::Closed(id, peer, reason) => {
                if let Some(active) = self
                    .slots
                    .get(&id)
                    .and_then(|s| s.active.as_ref())
                    .filter(|a| a.peer == peer)
                {
                    if active.link.connection.close_reason().map(connection_error)
                        == Some(Error::Removed)
                    {
                        self.report_removed(id);
                    } else {
                        self.disconnect(id, reason);
                    }
                }
            }
            Outcome::Ready(id, round, outgoing, result) => {
                let Some(slot) = self.slots.get_mut(&id) else {
                    if let Ok(candidate) = result {
                        reject(&candidate.connection, self.removed.contains(&id));
                    }
                    return;
                };
                if slot.round != round {
                    return;
                }
                if outgoing {
                    if slot.dial.as_ref().is_none_or(|dial| dial.id() != task) {
                        return;
                    }
                    slot.dial = None;
                }
                let result =
                    result.and_then(|candidate| match candidate.connection.close_reason() {
                        Some(reason) => Err(connection_error(reason)),
                        None => Ok(candidate),
                    });
                let candidate = match result {
                    Err(Error::Removed) => return self.report_removed(id),
                    Ok(candidate) => candidate,
                    _ if outgoing => {
                        slot.failed();
                        let Some((_, candidate)) = slot.pending.take() else {
                            return;
                        };
                        candidate
                    }
                    _ => return,
                };
                if !outgoing && self.endpoint.id() < id && slot.dial.is_some() {
                    slot.pending = Some((Instant::now() + Duration::from_millis(500), candidate));
                    return;
                }
                if let Some(active) = &slot.active {
                    if active.remote_round == candidate.remote_round
                        && active.link.connection.close_reason().is_none()
                    {
                        candidate.connection.close(0u32.into(), b"duplicate");
                        return;
                    }
                    self.disconnect(id, Error::Disconnected);
                }
                self.activate(id, candidate);
            }
        }
    }

    fn activate(&mut self, id: EndpointId, candidate: Candidate) {
        if let Some(reason) = candidate.connection.close_reason() {
            if connection_error(reason) == Error::Removed {
                self.report_removed(id);
            }
            return;
        }
        let Some(slot) = self.slots.get_mut(&id) else {
            return;
        };
        slot.last_seen = Some(current_timestamp());
        slot.retry_now();
        slot.pending = None;
        let lifetime = Arc::new(());
        let peer = Peer {
            device: id.to_string(),
            session: Arc::downgrade(&lifetime),
        };
        let (outgoing, rx) = mpsc::channel(4);
        let link = Link {
            heartbeat: self.heartbeat.clone(),
            connection: candidate.connection.clone(),
            outgoing,
        };
        let events = self.events.clone();
        let handler = self.handler.clone();
        let permits = self.permits.clone();
        let remote_round = candidate.remote_round;
        let current = peer.clone();
        let task = self.tasks.spawn(async move {
            let reason = serve(&current, candidate, rx, events, permits, handler).await;
            Outcome::Closed(id, current, reason)
        });
        slot.active = Some(Active {
            since: Instant::now(),
            lifetime,
            peer,
            remote_round,
            link,
            task,
        });
    }

    fn report_removed(&mut self, id: EndpointId) {
        self.disconnect(id, Error::Removed);
        self.slots.remove(&id);
        let _ = self.events.send((Event::Removed(id.to_string()), None));
    }

    fn disconnect(&mut self, id: EndpointId, reason: Error) {
        if let Some(slot) = self.slots.get_mut(&id) {
            slot.retry_now();
            slot.round = Uuid::new_v4();
            let removed = self.removed.contains(&id);
            if let Some((_, pending)) = slot.pending.take() {
                if removed {
                    reject(&pending.connection, true);
                }
            }
            if let Some(active) = slot.active.take() {
                slot.closed(active.since);
                drop(active.lifetime);
                if removed {
                    reject(&active.link.connection, true);
                } else {
                    active.link.connection.close(0u32.into(), b"closed");
                }
                active.task.abort();
                let _ = self
                    .events
                    .send((Event::Disconnected(active.peer, reason), None));
            }
        }
    }

    fn close_all(&mut self) {
        for id in self.slots.keys().copied().collect::<Vec<_>>() {
            self.disconnect(id, Error::Disconnected);
            self.slots.get_mut(&id).unwrap().due = Instant::now();
        }
    }
}

#[cfg(test)]
pub(super) async fn loopback(secret: SecretKey, alpn: &[u8]) -> (Endpoint, EndpointAddr) {
    let endpoint = builder(secret, None, alpn)
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .bind()
        .await
        .unwrap();
    let addr = EndpointAddr::new(endpoint.id()).with_ip_addr(endpoint.bound_sockets()[0]);
    (endpoint, addr)
}

#[cfg(test)]
mod tests;
