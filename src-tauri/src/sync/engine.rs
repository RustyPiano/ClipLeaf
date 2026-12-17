use super::{
    clipboard::{Question, Time, Tracker},
    net::{self, Event, Link, Network, Peer},
    pairing::{self, Identity, Join, Paired},
    ranges::Ranges,
    transfer::{self, Request},
    types::{Computer, Finished, PairingCode, SyncDevice, SyncStatus},
    wire::{Group, Have, Member, Message, Record, PROTOCOL},
};
use crate::{
    settings::Settings,
    storage::{
        current_timestamp,
        sync::{Applied, Downloaded},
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
    fn status(&self, status: SyncStatus);
    fn paired(&self, result: Finished);
    fn refresh(&self, added: usize, removed: Vec<String>);
    fn sequence(&self) -> Option<u64>;
    fn tracker(&self) -> &Tracker;
    fn now(&self) -> Time {
        Time::now()
    }
    fn install(
        &self,
        item: ClipItem,
        question: Question,
        millis: u64,
        seq: i64,
        peer: &Peer,
        link: &Link,
    ) -> Result<(), String>;
}

pub type Reply<T> = oneshot::Sender<Result<T, String>>;
pub enum Command {
    Status(Reply<SyncStatus>),
    Choices(bool, bool, Reply<SyncStatus>),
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

struct Session {
    peer: Peer,
    link: Link,
    outgoing: mpsc::UnboundedSender<Message>,
    hello: bool,
    remote: Option<Have>,
    favorites: bool,
    sent: Option<(Have, bool)>,
    requests: VecDeque<bool>,
    batch: u64,
    batches: BTreeMap<u64, Batch>,
    questions: BTreeMap<(String, i64), Question>,
}

impl Session {
    fn send(&self, message: Message) -> Result<(), String> {
        self.outgoing
            .send(message)
            .map_err(|_| "Disconnected".to_owned())
    }
}

struct Pending {
    peer: Peer,
    record: Record,
    batch: Option<u64>,
}

type Body = (bool, String, Option<String>);
type Download = (Body, Result<Downloaded, String>);
type PairResult = Result<Paired, pairing::Error>;

pub struct Engine {
    db: Arc<Mutex<ClipStorage>>,
    host: Arc<dyn Host>,
    identifier: String,
    me: String,
    group: Option<Group>,
    network: Option<Network>,
    events: Option<net::Events>,
    peers: BTreeMap<String, Session>,
    baseline: bool,
    importing: bool,
    favorites: bool,
    clipboard: bool,
    reject_until: Option<f64>,
    signal: Arc<Notify>,
    requests: mpsc::UnboundedSender<Request>,
    waiting: Vec<Request>,
    writers: JoinSet<()>,
    pairing: JoinSet<PairResult>,
    input: Option<Reply<SyncDevice>>,
    transfers: JoinSet<Download>,
    slots: Arc<Semaphore>,
    pending: BTreeMap<Body, Vec<Pending>>,
    forward: BTreeSet<String>,
    notified: i64,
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
    ) -> (Self, mpsc::UnboundedReceiver<Request>) {
        let (requests, rx) = mpsc::unbounded_channel();
        (
            Self {
                db,
                host,
                identifier,
                me: String::new(),
                group: None,
                network: None,
                events: None,
                peers: BTreeMap::new(),
                baseline: false,
                importing: false,
                favorites: false,
                clipboard: false,
                reject_until: None,
                signal: Arc::default(),
                requests,
                waiting: vec![],
                writers: JoinSet::new(),
                pairing: JoinSet::new(),
                input: None,
                transfers: JoinSet::new(),
                slots: Arc::new(Semaphore::new(4)),
                pending: BTreeMap::new(),
                forward: BTreeSet::new(),
                notified: 0,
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
                name: own.name.clone(),
                platform: own.platform.clone(),
            }
        } else {
            Computer {
                name: super::machine::name()?,
                platform: std::env::consts::OS.into(),
            }
        };
        let options = self.store(|db| db.sync_options())?;
        let (favorites, kept_favorites) = self.store(|db| db.favorite_counts())?;
        Ok(SyncStatus {
            device,
            devices,
            receive_to_clipboard: options.clipboard,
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
        (self.baseline, self.importing, self.reject_until) = db.sync_session().map_err(error)?;
        let options = db.sync_options().map_err(error)?;
        self.favorites = options.favorites == Some(true);
        self.clipboard = options.clipboard == Some(true);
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
        self.transfers.abort_all();
        self.pending.clear();
        self.forward.clear();
        self.notified = 0;
        self.announce_at = None;
        self.forward_at = None;
    }

    async fn connect(&mut self) -> Result<(), String> {
        let Some(group) = &self.group else {
            self.disconnect();
            return Ok(());
        };
        if !group
            .members
            .iter()
            .any(|m| !m.removed && m.device != self.me)
            && self
                .reject_until
                .is_none_or(|end| end <= current_timestamp())
        {
            self.reject_until = None;
            self.disconnect();
            return Ok(());
        }
        if let Some(network) = &mut self.network {
            network
                .update_members(&group.members)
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
                    .update_members(&group.members)
                    .await
                    .map_err(net_error)?;
                self.network = Some(network);
                self.events = Some(events);
                return Ok(());
            }
            let (network, events) = Network::start(&key, &group.relay, &group.members, handler)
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
            for s in self.peers.values().filter(|s| s.peer.is_current()) {
                if s.send(Message::Group {
                    group: group.clone(),
                })
                .is_err()
                {
                    s.link.close();
                }
            }
        } else {
            self.cancel();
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

    fn leave(&mut self) -> Result<(), String> {
        self.cancel();
        self.disconnect();
        self.store(|db| db.leave_group())?;
        self.reload()?;
        self.publish()?;
        Ok(())
    }

    async fn depart(&mut self) -> Result<(), String> {
        if let Some(mut group) = self.group.clone() {
            let own = group
                .members
                .iter_mut()
                .find(|m| m.device == self.me)
                .ok_or("Missing local member")?;
            own.changed = self.store(|db| db.sync_time())?;
            own.removed = true;
            for s in self.peers.values() {
                if s.send(Message::Group {
                    group: group.clone(),
                })
                .is_err()
                {
                    s.link.close();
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
        self.leave()
    }

    fn identity(&mut self) -> Result<Identity, String> {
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
            self.reject_until = None;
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

    fn choices(&mut self, clipboard: bool, favorites: bool) -> Result<SyncStatus, String> {
        if self.group.is_none() {
            return Err("Missing sync group".into());
        }
        let changed = self.favorites != favorites;
        self.store(|db| {
            if favorites {
                if changed {
                    db.begin_sync_favorites()?;
                }
            } else {
                db.set_sync_favorites(false)?;
            }
            db.set_sync_clipboard(clipboard)
        })?;
        self.reload()?;
        for s in self.peers.values_mut() {
            if !clipboard {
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
        if changed {
            self.announce()?;
        }
        self.publish()
    }

    async fn command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Status(reply) => {
                let _ = reply.send(self.status());
            }
            Command::Choices(c, f, reply) => {
                let _ = reply.send(self.choices(c, f));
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
                let (outgoing, rx) = mpsc::unbounded_channel();
                self.writers.spawn(transfer::transmit(link.clone(), rx));
                let s = Session {
                    peer: peer.clone(),
                    link,
                    outgoing,
                    hello: false,
                    remote: None,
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
                favorites,
                all_favorites,
            } => {
                self.receive_have(peer, have, favorites, all_favorites)?;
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
            Message::Copied { record } => self.apply(
                Pending {
                    peer: peer.clone(),
                    record: *record,
                    batch: None,
                },
                None,
            )?,
            Message::AskAge { key, seq } => {
                let millis =
                    self.host
                        .tracker()
                        .age(&key, seq, self.host.sequence(), self.host.now());
                self.peers[id].send(Message::Age { key, seq, millis })?;
            }
            Message::Age { key, seq, millis } => {
                let question = self
                    .peers
                    .get_mut(id)
                    .unwrap()
                    .questions
                    .remove(&(key.clone(), seq));
                if let (Some(q), Some(age), true) = (question, millis, self.clipboard) {
                    if let Some(sequence) = self
                        .host
                        .sequence()
                        .filter(|n| *n != q.sequence && self.host.tracker().received(*n))
                    {
                        let session = self.peers.get_mut(id).unwrap();
                        session.questions.insert(
                            (key.clone(), seq),
                            Question {
                                sequence,
                                time: self.host.now(),
                            },
                        );
                        return session.send(Message::AskAge { key, seq });
                    }
                    if let Some(item) = self.store(|db| match db.copied_id(&key, id, seq)? {
                        Some(id) => db.get_by_id(&id),
                        None => Ok(None),
                    })? {
                        let link = &self.peers[id].link;
                        if let Err(e) = self.host.install(item, q, age, seq, peer, link) {
                            log::error!("Sync clipboard: {e}");
                        }
                    }
                }
            }
        }
        Ok(())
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
        let payload = self
            .store(|db| db.sync_reader())
            .and_then(|reader| match reader {
                Some(db) => db.sync_payload(&q.key, &q.hash, s.favorites).map_err(error),
                None => self.store(|db| db.sync_payload(&q.key, &q.hash, s.favorites)),
            })
            .map_err(net::Error::Endpoint);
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
                    self.disconnect();
                    let _ = done.send(());
                    return Ok(false);
                }
                Some(cmd) => self.command(cmd).await?,
            },
            event = async { self.events.as_mut().unwrap().recv().await }, if self.events.is_some() => {
                self.event(event.ok_or("Sync network stopped")?).await?;
            }
            Some(request) = requests.recv() => self.serve(request),
            Some(result) = self.pairing.join_next() => {
                let input = self.input.take();
                let result = self.paired(result.unwrap_or(Err(pairing::Error::Transport)), input.is_none()).await;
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
                if self.reject_until.is_some_and(|end| end <= current_timestamp()) {
                    self.reject_until = None;
                    self.disconnect();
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
