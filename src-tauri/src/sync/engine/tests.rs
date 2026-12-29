use super::*;
use crate::storage::test_support::{memory, test_item};
use crate::sync::clipboard::{Conditions, Recopy};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::time::timeout;

type WriteGate = (oneshot::Sender<()>, std::sync::mpsc::Receiver<()>);

struct Mock {
    time: Mutex<Time>,
    tracker: Tracker,
    sequence: AtomicU64,
    text: Mutex<Vec<u8>>,
    failures: Mutex<Vec<String>>,
    refreshed: tokio::sync::Notify,
    writing: Mutex<Option<WriteGate>>,
    offsets: Mutex<Vec<u64>>,
    hold: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
}

impl Host for Mock {
    fn usage(&self, _: crate::usage::Metric) {}
    fn settings(&self) -> Settings {
        Settings::default()
    }
    fn tracker(&self) -> &Tracker {
        &self.tracker
    }
    fn now(&self) -> Time {
        *self.time.lock().unwrap()
    }
    fn sequence(&self) -> Option<u64> {
        Some(self.sequence.load(Ordering::SeqCst))
    }
    fn progress(&self, _: &str, _: u64, _: u64) {}
    fn sent_first_chunk(&self, offset: u64) {
        self.offsets.lock().unwrap().push(offset);
        let hold = self.hold.lock().unwrap().take();
        if let Some(rx) = hold {
            rx.recv().unwrap();
        }
    }
    fn refresh(&self, _: usize, _: Vec<String>) {
        self.refreshed.notify_one();
    }
    fn status(&self, _: SyncStatus) {}
    fn paired(&self, result: Finished) {
        if let Finished::Failure { error } = result {
            self.failures.lock().unwrap().push(error);
        }
    }
    fn install(&self, item: &ClipItem, job: &Install) -> Result<bool, String> {
        let writing = self.writing.lock().unwrap().take();
        if let Some((started, hold)) = writing {
            let _ = started.send(());
            hold.recv().unwrap();
        }
        let conditions = Conditions {
            origin: (job.peer.device.clone(), job.seq),
            connected: job.peer.is_current() && job.link.current(),
            enabled: true,
            paused: false,
            pasting: false,
            locked: false,
            safe: true,
            sequence: self.sequence(),
        };
        self.tracker.install(
            item,
            job.question,
            job.age,
            job.answered,
            conditions,
            || {
                self.text.lock().unwrap().clone_from(&item.content);
                Ok(Some(self.sequence.fetch_add(1, Ordering::SeqCst) + 1))
            },
        )
    }
}

struct Node {
    db: Arc<Mutex<ClipStorage>>,
    host: Arc<Mock>,
    addr: iroh::EndpointAddr,
    identity: Identity,
    engine: Option<Engine>,
    requests: Option<mpsc::UnboundedReceiver<Request>>,
    commands: mpsc::UnboundedSender<Command>,
    rx: Option<mpsc::UnboundedReceiver<Command>>,
}

impl Node {
    async fn new(name: &str) -> Self {
        let mut storage = memory();
        let key = storage.sync_secret(name, "test").unwrap();
        let (endpoint, addr) = net::loopback(iroh::SecretKey::from_bytes(&key), net::ALPN).await;
        let device = addr.id.to_string();
        storage.save_device_id(&device).unwrap();
        let group = Group {
            relay: "https://localhost/".into(),
            relay_changed: 1,
            members: vec![Member {
                device: device.clone(),
                name: name.into(),
                platform: "linux".into(),
                changed: 1,
                removed: false,
            }],
        };
        let identity = Identity {
            device: device.clone(),
            name: name.into(),
            platform: "linux".into(),
            group,
        };
        let db = Arc::new(Mutex::new(storage));
        let host = Arc::new(Mock {
            time: Mutex::new(Time::now()),
            tracker: Tracker::default(),
            sequence: AtomicU64::new(1),
            text: Mutex::new(vec![]),
            failures: Default::default(),
            refreshed: Default::default(),
            writing: Default::default(),
            offsets: Default::default(),
            hold: Default::default(),
        });
        let (mut engine, requests) = Engine::new(db.clone(), host.clone(), "test".into(), true);
        engine.local = Some((endpoint, vec![]));
        engine.me = device;
        let (commands, rx) = mpsc::unbounded_channel();
        Self {
            db,
            host,
            addr,
            identity,
            engine: Some(engine),
            requests: Some(requests),
            commands,
            rx: Some(rx),
        }
    }

    fn start(&mut self) {
        let engine = self.engine.take().unwrap();
        tokio::spawn(engine.run(self.rx.take().unwrap(), self.requests.take().unwrap()));
    }

    fn connect(&mut self, others: &[&Node]) {
        self.engine.as_mut().unwrap().local.as_mut().unwrap().1 =
            others.iter().map(|n| n.addr.clone()).collect();
    }

    fn group(&self, g: &Group, joining: bool) {
        let mut db = self.db.lock().unwrap();
        db.save_group(g, joining).unwrap();
        db.set_sync_clipboard(false, true).unwrap();
    }

    fn remember_history_start(&self, peer: &Node) {
        let since = peer
            .db
            .lock()
            .unwrap()
            .sync_options()
            .unwrap()
            .history_since;
        self.db
            .lock()
            .unwrap()
            .save_peer_have(&peer.identity.device, &Have::new(), false, since)
            .unwrap();
    }

    fn copy(&self, text: &str) {
        let mut item = test_item(text, text.as_bytes(), 1, false, None);
        item.timestamp = current_timestamp();
        item.copied_at = Some(item.timestamp);
        let seq = self.host.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let now = self.host.now();
        self.host.tracker.observe(Some(seq), now, now);
        *self.host.text.lock().unwrap() = text.as_bytes().to_vec();
        let db = self.db.lock().unwrap();
        db.insert(&item, 100).unwrap();
        self.host
            .tracker
            .saved(seq, item.id.clone(), db.captured_stamp(&item.id).unwrap());
    }

    fn recopy(&self, id: &str) {
        let db = self.db.lock().unwrap();
        let item = db.get_by_id(id).unwrap().unwrap();
        let seq = self.host.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let now = self.host.now();
        let hash = crate::storage::hash_bytes(&item.content);
        *self.host.text.lock().unwrap() = item.content;
        self.host.tracker.observe(Some(seq), now, now);
        self.host.tracker.self_write(Some(seq));
        let copy = Recopy {
            time: now,
            hash,
            html: item.html,
            plain: false,
        };
        self.host
            .tracker
            .recopy(&db, id, copy, Some(seq), || self.host.sequence())
            .unwrap();
    }

    fn count(&self) -> usize {
        self.db
            .lock()
            .unwrap()
            .get_recent_clip_previews(100)
            .unwrap()
            .len()
    }

    async fn inspect<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Engine) -> T + Send + 'static,
    ) -> T {
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(Command::Inspect(Box::new(move |e| {
                let _ = tx.send(f(e));
            })))
            .unwrap();
        rx.await.unwrap()
    }

    async fn ready(&self, count: usize) {
        while !self
            .inspect(move |e| e.peers.values().filter(|s| s.remote.is_some()).count() == count)
            .await
        {
            tokio::task::yield_now().await;
        }
    }

    async fn choices(&self, share: bool) {
        self.options(true, true, share).await;
    }

    async fn options(&self, clipboard: bool, history: bool, favorites: bool) {
        let (reply, rx) = oneshot::channel();
        self.commands
            .send(Command::Choices(clipboard, history, favorites, reply))
            .unwrap();
        rx.await.unwrap().unwrap();
    }

    async fn confirmed(&self, author: String) -> bool {
        self.inspect(move |e| {
            !e.peers.is_empty()
                && e.peers.values().all(|s| {
                    s.remote
                        .as_ref()
                        .and_then(|h| h.get(&author))
                        .is_some_and(|r| r.contains(2))
                })
        })
        .await
    }

    async fn flush(&self) -> usize {
        self.inspect(|e| {
            e.local_changes().unwrap();
            e.announce().unwrap();
            let keys = std::mem::take(&mut e.forward)
                .into_iter()
                .collect::<Vec<_>>();
            e.broadcast(&keys, false).unwrap();
            e.messages
        })
        .await
    }
}

async fn until(f: impl Fn() -> bool) {
    while !f() {
        tokio::task::yield_now().await;
    }
}

fn roster(nodes: &[&Node]) -> Group {
    let mut group = nodes[0].identity.group.clone();
    group.members = nodes
        .iter()
        .map(|n| n.identity.group.members[0].clone())
        .collect();
    group
}

#[tokio::test]
async fn pair_both_directions_favorite_choices_and_leave() {
    let mut a = Node::new("A").await;
    let mut b = Node::new("B").await;
    a.connect(&[&b]);
    b.connect(&[&a]);
    a.db.lock()
        .unwrap()
        .create_pinned_text("private-a", None)
        .unwrap();
    b.db.lock()
        .unwrap()
        .create_pinned_text("private-b", None)
        .unwrap();
    let (left, right) = pairing::tests::loopback_pair(a.identity.clone(), b.identity.clone()).await;
    timeout(Duration::from_secs(10), async {
        a.engine.as_mut().unwrap().paired(left, true).await.unwrap();
        b.engine
            .as_mut()
            .unwrap()
            .paired(right, false)
            .await
            .unwrap();
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        for node in [&a, &b] {
            assert_eq!(
                node.db.lock().unwrap().sync_options().unwrap(),
                SyncOptions::default()
            );
        }
        let local = a.inspect(|e| e.status().unwrap().device.id).await;
        let remote = b
            .inspect(|e| e.status().unwrap().devices[0].id.clone())
            .await;
        assert_eq!(local, a.identity.device);
        assert_eq!(local, remote);
        for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
            a.choices(x).await;
            b.choices(y).await;
            while !a
                .inspect(move |e| e.peers.len() == 1 && e.peers.values().all(|p| p.favorites == y))
                .await
                || !b
                    .inspect(move |e| {
                        e.peers.len() == 1 && e.peers.values().all(|p| p.favorites == x)
                    })
                    .await
            {
                tokio::task::yield_now().await;
            }
            let expected = if x && y { 2 } else { 1 };
            until(|| {
                [&a, &b]
                    .iter()
                    .all(|n| n.db.lock().unwrap().usage().unwrap().pinned == expected)
            })
            .await;
        }
        a.copy("left");
        b.copy("right");
        until(|| a.count() == 2 && b.count() == 2).await;
        let (reply, rx) = oneshot::channel();
        b.commands.send(Command::Leave(reply)).unwrap();
        rx.await.unwrap().unwrap();
        until(|| {
            a.db.lock().unwrap().sync_group().unwrap().is_some_and(|g| {
                g.members
                    .iter()
                    .any(|m| m.device == b.identity.device && m.removed)
            })
        })
        .await;
        assert!(!b.db.lock().unwrap().is_paired());
        assert_eq!((a.count(), b.count()), (2, 2));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn removing_last_online_peer_notifies_and_stops_network() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        let (reply, rx) = oneshot::channel();
        a.commands
            .send(Command::Remove(b.identity.device.clone(), reply))
            .unwrap();
        rx.await.unwrap().unwrap();
        until(|| !b.db.lock().unwrap().is_paired()).await;
        assert!(a.inspect(|e| e.network.is_none()).await);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn disabling_sync_stops_network_without_losing_pairing_or_choices() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.engine.as_mut().unwrap().enabled = false;
        a.start();
        assert!(a.inspect(|e| e.network.is_none()).await);
        let (reply, rx) = oneshot::channel();
        a.commands.send(Command::Show(reply)).unwrap();
        assert!(matches!(rx.await.unwrap(), Err(e) if e == "pairing_cancelled"));

        a.commands.send(Command::SetEnabled(true)).unwrap();
        b.start();
        a.ready(1).await;
        a.choices(false).await;
        a.commands.send(Command::SetEnabled(false)).unwrap();
        assert!(
            a.inspect(|e| e.network.is_none() && e.peers.is_empty())
                .await
        );
        let (reply, rx) = oneshot::channel();
        a.commands.send(Command::Status(reply)).unwrap();
        let status = rx.await.unwrap().unwrap();
        assert_eq!(status.devices[0].id, b.identity.device);
        assert!(!status.devices[0].connected);
        assert_eq!(status.receive_to_clipboard, Some(true));
        assert_eq!(status.sync_favorites, Some(false));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn startup_without_other_members_does_not_start_network() {
    timeout(Duration::from_secs(5), async {
        let mut a = Node::new("A").await;
        let b = Node::new("B").await;
        let mut group = roster(&[&a, &b]);
        group.members[1].removed = true;
        group.members[1].changed = 2;
        a.group(&group, false);
        a.start();
        assert!(
            a.inspect(|e| e.network.is_none() && e.local.is_some())
                .await
        );
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn chain_forwards_without_replaying_baseline_then_goes_quiet() {
    timeout(Duration::from_secs(6), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let mut c = Node::new("C").await;
        let group = roster(&[&a, &b, &c]);
        a.group(&group, false);
        b.group(&group, false);
        c.group(&group, true);
        a.connect(&[&b]);
        b.connect(&[&a, &c]);
        c.connect(&[&b]);
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        a.copy("before");
        until(|| b.count() == 1).await;
        c.start();
        c.ready(1).await;
        b.ready(2).await;
        a.copy("after");
        until(|| b.count() == 2).await;
        b.flush().await;
        until(|| c.count() == 1).await;
        assert_eq!(
            c.db.lock().unwrap().get_recent_clip_previews(1).unwrap()[0].preview_content,
            b"after"
        );
        loop {
            let mut confirmed = true;
            for n in [&a, &b, &c] {
                n.flush().await;
                confirmed &= n.confirmed(a.identity.device.clone()).await;
            }
            if confirmed {
                break;
            }
            tokio::task::yield_now().await;
        }
        let before = [a.flush().await, b.flush().await, c.flush().await];
        for _ in 0..8 {
            tokio::task::yield_now().await;
            assert_eq!(before, [a.flush().await, b.flush().await, c.flush().await]);
        }
        let (reply, rx) = oneshot::channel();
        b.commands
            .send(Command::Remove(c.identity.device.clone(), reply))
            .unwrap();
        rx.await.unwrap().unwrap();
        until(|| !c.db.lock().unwrap().is_paired()).await;
        assert_eq!(c.count(), 1);
    })
    .await
    .unwrap();
}

fn shared_photo() -> ClipItem {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::new(12, 12)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut photo = test_item("image", &png.into_inner(), 1, false, None);
    photo.content_type = ContentType::Image;
    photo
}

#[tokio::test]
async fn interrupted_image_does_not_block_text_or_confirm_the_batch() {
    timeout(Duration::from_secs(7), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.remember_history_start(&b);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.db.lock().unwrap().insert(&shared_photo(), 100).unwrap();
        let (tx, mut requests) = mpsc::unbounded_channel();
        a.engine.as_mut().unwrap().requests = tx;
        a.start();
        b.start();
        let first = requests.recv().await.unwrap();
        a.copy("text");
        until(|| b.count() == 1).await;
        let have = b.db.lock().unwrap().sync_have().unwrap();
        assert!(!have[&a.identity.device].contains(1));
        assert!(have[&a.identity.device].contains(2));
        assert!(requests.is_empty());
        drop(first);
        let next = requests.recv().await.unwrap();
        a.inspect(move |e| e.serve(next)).await;
        until(|| b.count() == 2).await;
        assert!(b.db.lock().unwrap().sync_have().unwrap()[&a.identity.device].contains(1));
        assert_eq!(a.count(), 2);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn shared_image_retries_on_the_same_surviving_connection_before_confirming() {
    timeout(Duration::from_secs(7), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let mut c = Node::new("C").await;
        let group = roster(&[&a, &b, &c]);
        a.connect(&[&c]);
        b.connect(&[&c]);
        c.connect(&[&a, &b]);
        let photo = shared_photo();
        for node in [&a, &b, &c] {
            node.group(&group, false);
        }
        a.remember_history_start(&c);
        let (tx, mut first) = mpsc::unbounded_channel();
        a.engine.as_mut().unwrap().requests = tx;
        let (tx, mut second) = mpsc::unbounded_channel();
        b.engine.as_mut().unwrap().requests = tx;
        a.db.lock().unwrap().insert(&photo, 100).unwrap();
        a.start();
        b.start();
        c.start();
        let held = first.recv().await.unwrap();
        b.ready(1).await;
        let survivor = b
            .inspect(|e| e.peers.values().next().unwrap().peer.clone())
            .await;
        b.db.lock().unwrap().insert(&photo, 100).unwrap();
        let other = &b.identity.device;
        while !c
            .inspect(|e| {
                e.pending
                    .values()
                    .any(|waiters| waiters.iter().any(|p| p.peer != waiters[0].peer))
            })
            .await
        {
            tokio::task::yield_now().await;
        }
        assert!(second.is_empty());
        drop(held);
        let next = second.recv().await.unwrap();
        assert_eq!(next.peer, survivor);
        let have = c.db.lock().unwrap().sync_have().unwrap();
        assert!(have.get(other).is_none_or(|ranges| !ranges.contains(1)));
        b.inspect(move |e| e.serve(next)).await;
        until(|| c.count() == 1).await;
        assert!(c.db.lock().unwrap().sync_have().unwrap()[other].contains(1));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn live_clipboard_keeps_local_history_without_backfill_or_shared_deletions() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.connect(&[&b]);
        b.connect(&[&a]);
        for (node, history) in [(&a, false), (&b, true)] {
            node.group(&group, false);
            let db = node.db.lock().unwrap();
            db.set_sync_clipboard(true, history).unwrap();
            db.set_sync_favorites(false).unwrap();
        }
        a.start();
        a.copy("offline");
        a.flush().await;
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        a.db.lock()
            .unwrap()
            .batch_update_pin(&["offline".into()], true, 100)
            .unwrap();
        a.flush().await;
        a.copy("online");
        until(|| b.count() > 0).await;
        assert_eq!(*b.host.text.lock().unwrap(), b"online");
        let received =
            b.db.lock()
                .unwrap()
                .get_recent_clip_previews(1)
                .unwrap()
                .remove(0);
        assert!(b
            .db
            .lock()
            .unwrap()
            .captured_stamp(&received.id)
            .unwrap()
            .is_none());
        a.recopy("online");
        until(|| b.host.sequence() == Some(3)).await;
        assert!(a
            .db
            .lock()
            .unwrap()
            .update_text_content("online", "edited")
            .unwrap());
        a.db.lock().unwrap().delete("online").unwrap();
        let favorite =
            a.db.lock()
                .unwrap()
                .create_pinned_text("favorite", Some("private label".into()))
                .unwrap();
        a.recopy(&favorite.id);
        until(|| b.count() >= 2).await;
        assert_eq!(*b.host.text.lock().unwrap(), b"favorite");
        assert_eq!(b.db.lock().unwrap().usage().unwrap().pinned, 0);
        let photo = shared_photo();
        a.db.lock().unwrap().insert(&photo, 100).unwrap();
        a.recopy(&photo.id);
        until(|| b.count() >= 3).await;
        assert_eq!(*b.host.text.lock().unwrap(), photo.content);
        assert!(b
            .db
            .lock()
            .unwrap()
            .get_by_id(&received.id)
            .unwrap()
            .is_some());
        a.options(true, true, false).await;
        while !b
            .inspect(|e| e.peers.len() == 1 && e.peers.values().all(|s| s.history_since.is_some()))
            .await
        {
            tokio::task::yield_now().await;
        }
        a.copy("after");
        until(|| *b.host.text.lock().unwrap() == b"after").await;
        assert_eq!(b.count(), 4);
        assert_eq!(
            b.db.lock()
                .unwrap()
                .get_by_id(&received.id)
                .unwrap()
                .unwrap()
                .content,
            b"online"
        );
        a.options(true, false, false).await;
        a.db.lock().unwrap().delete("after").unwrap();
        a.copy("next");
        until(|| *b.host.text.lock().unwrap() == b"next" && b.count() >= 5).await;
        assert_eq!(b.count(), 5);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn live_clipboard_skips_a_racing_local_write_and_favorites_can_sync_alone() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.connect(&[&b]);
        b.connect(&[&a]);
        for node in [&mut a, &mut b] {
            node.group(&group, false);
            node.db
                .lock()
                .unwrap()
                .set_sync_clipboard(true, false)
                .unwrap();
            node.start();
        }
        a.ready(1).await;
        b.ready(1).await;
        let (started, writing) = oneshot::channel();
        let (release, hold) = std::sync::mpsc::channel();
        *b.host.writing.lock().unwrap() = Some((started, hold));
        a.copy("missed");
        writing.await.unwrap();
        b.host.sequence.fetch_add(1, Ordering::SeqCst);
        release.send(()).unwrap();
        while !b.inspect(|e| e.installs.is_empty()).await {
            tokio::task::yield_now().await;
        }
        assert_eq!(b.count(), 0);
        for node in [&a, &b] {
            node.options(false, false, true).await;
        }
        for node in [&a, &b] {
            while !node
                .inspect(|e| {
                    e.peers.len() == 1 && e.peers.values().all(|s| s.favorites && !s.clipboard)
                })
                .await
            {
                tokio::task::yield_now().await;
            }
        }
        a.copy("private");
        a.db.lock()
            .unwrap()
            .create_pinned_text("favorite", None)
            .unwrap();
        until(|| b.db.lock().unwrap().usage().unwrap().pinned == 1).await;
        assert_eq!(b.count(), 0);
        assert!(b.host.text.lock().unwrap().is_empty());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn recopy_shares_history_and_favorite_content_without_sharing_favorites() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.connect(&[&b]);
        b.connect(&[&a]);
        for node in [&mut a, &mut b] {
            node.group(&group, false);
            node.start();
        }
        for node in [&a, &b] {
            node.ready(1).await;
            node.choices(false).await;
        }
        let favorite =
            a.db.lock()
                .unwrap()
                .create_pinned_text("favorite", Some("local label".into()))
                .unwrap();
        a.copy("history");
        until(|| *b.host.text.lock().unwrap() == b"history").await;
        assert_eq!(b.count(), 1);
        a.recopy(&favorite.id);
        until(|| *b.host.text.lock().unwrap() == b"favorite").await;
        let remote =
            b.db.lock()
                .unwrap()
                .get_recent_clip_previews(1)
                .unwrap()
                .remove(0);
        assert!(!remote.is_pinned);
        assert!(remote.label.is_none());
        a.recopy("history");
        until(|| *b.host.text.lock().unwrap() == b"history").await;
        assert_eq!(b.count(), 2);
        let offset = Duration::from_secs(1);
        for node in [&a, &b] {
            let mut now = node.host.time.lock().unwrap();
            now.mono += offset;
            now.wall += offset;
        }
        b.recopy(&remote.id);
        until(|| *a.host.text.lock().unwrap() == b"favorite").await;
        let local =
            a.db.lock()
                .unwrap()
                .get_by_id(&favorite.id)
                .unwrap()
                .unwrap();
        assert!(local.is_pinned);
        assert_eq!(local.label, favorite.label);
        assert_eq!(a.count(), 1);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn nearly_simultaneous_copies_converge_on_three_clipboards() {
    timeout(Duration::from_secs(6), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let mut c = Node::new("C").await;
        let group = roster(&[&a, &b, &c]);
        a.connect(&[&b, &c]);
        b.connect(&[&a, &c]);
        c.connect(&[&a, &b]);
        for node in [&mut a, &mut b, &mut c] {
            node.group(&group, false);
            node.start();
        }
        for node in [&a, &b, &c] {
            node.ready(2).await;
            node.choices(false).await;
        }
        let time = Time::now();
        *a.host.time.lock().unwrap() = time;
        a.copy("first");
        let offset = Duration::from_millis(30);
        let later = Time {
            mono: time.mono + offset,
            wall: time.wall + offset,
        };
        *b.host.time.lock().unwrap() = later;
        b.copy("second");
        for node in [&a, &b, &c] {
            *node.host.time.lock().unwrap() = later;
        }
        until(|| {
            [&a, &b, &c]
                .iter()
                .all(|node| node.count() == 2 && *node.host.text.lock().unwrap() == b"second")
        })
        .await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn roster_change_cancels_display_and_departure_survives_notification_failure() {
    let mut a = Node::new("A").await;
    let b = Node::new("B").await;
    let mut group = roster(&[&a, &b]);
    a.group(&group, false);
    let engine = a.engine.as_mut().unwrap();
    engine.reload().unwrap();
    engine.pairing.spawn(std::future::pending());
    engine.merge(&group, false).await.unwrap();
    assert_eq!(engine.pairing.len(), 1);
    group.members[1].removed = true;
    group.members[1].changed = 2;
    engine.merge(&group, false).await.unwrap();
    assert!(engine.pairing.is_empty());
    assert_eq!(*a.host.failures.lock().unwrap(), ["pairing_cancelled"]);
    engine.group.as_mut().unwrap().members.clear();
    assert_eq!(
        engine.notify_departure().await.unwrap_err(),
        "Missing local member"
    );
    assert!(a.db.lock().unwrap().is_paired());
    engine.depart().await.unwrap();
    assert!(!a.db.lock().unwrap().is_paired());
}

#[tokio::test]
async fn batch_rejects_invalid_numbers_before_applying_the_first_record() {
    timeout(Duration::from_secs(6), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.start();
        b.start();
        b.ready(1).await;
        let mut source = memory();
        source.sync_secret("test", "test").unwrap();
        source.save_device_id(&a.identity.device).unwrap();
        source.save_group(&group, false).unwrap();
        source
            .insert(&test_item("first", b"first", 1, false, None), 100)
            .unwrap();
        let first = source.sync_record("first", true).unwrap().unwrap();
        b.inspect(move |e| {
            let peer = e.peers.values().next().unwrap().peer.clone();
            let mut bad = first.clone();
            bad.copy.as_mut().unwrap().stamp.seq = i64::MAX - 1;
            assert!(e
                .receive_batch(&peer, vec![first.clone(), bad], None, false)
                .is_err());
            assert!(e
                .receive_batch(&peer, vec![first], Some(Ranges::up_to(i64::MAX - 1)), false)
                .is_err());
        })
        .await;
        assert_eq!(b.count(), 0);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn oversized_image_does_not_fetch_or_interrupt_text_and_install_does_not_block_commands() {
    timeout(Duration::from_secs(10), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        let (tx, requests) = mpsc::unbounded_channel();
        a.engine.as_mut().unwrap().requests = tx;
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        b.choices(false).await;
        let (started, ready) = oneshot::channel();
        let (release, hold) = std::sync::mpsc::channel();
        *b.host.writing.lock().unwrap() = Some((started, hold));
        let peer = b
            .inspect(|e| {
                let peer = e.peers.values().next().unwrap().peer.clone();
                let record = Record {
                    key: "a".repeat(64),
                    alias: None,
                    hash: "b".repeat(64),
                    content_bytes: crate::storage::MAX_IMAGE_BYTES + 1,
                    content_type: ContentType::Image,
                    copy: Some(crate::sync::wire::Stamped {
                        stamp: crate::sync::wire::Stamp {
                            device: peer.device.clone(),
                            time: 1,
                            seq: 99,
                        },
                        value: crate::sync::wire::CopyInfo {
                            copied_at: current_timestamp(),
                            device: peer.device.clone(),
                            source_app: None,
                            source_url: None,
                            has_html: false,
                            html_hash: None,
                            favorite_only: false,
                        },
                    }),
                    label: None,
                    pin: None,
                    deleted: None,
                    inline: None,
                    files: vec![],
                };
                e.receive_batch(&peer, vec![record], Some(Ranges::default()), false)
                    .unwrap();
                assert!(e.pending.is_empty());
                peer
            })
            .await;
        a.copy("live");
        ready.await.unwrap();
        timeout(Duration::from_secs(1), b.inspect(|_| ()))
            .await
            .unwrap();
        release.send(()).unwrap();
        until(|| *b.host.text.lock().unwrap() == b"live").await;
        assert!(peer.is_current());
        assert!(requests.is_empty());
        assert_eq!(b.count(), 1);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn copied_and_age_bypass_a_stalled_history_batch() {
    timeout(Duration::from_secs(8), async {
        let mut a = Node::new("A").await;
        let mut b = Node::new("B").await;
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        b.choices(false).await;
        while a
            .inspect(|e| e.peers.values().next().unwrap().sending)
            .await
        {
            tokio::task::yield_now().await;
        }
        let (release, gate) = oneshot::channel();
        a.inspect(move |e| {
            let s = e.peers.values_mut().next().unwrap();
            s.transmit_history(&mut e.history, false, async move {
                gate.await.unwrap();
                Ok(Changes {
                    records: vec![],
                    covers: Ranges::default(),
                })
            });
        })
        .await;
        let mut old = test_item("old", b"older", 1, false, None);
        old.timestamp = current_timestamp();
        old.copied_at = Some(old.timestamp);
        a.db.lock().unwrap().insert(&old, 100).unwrap();
        a.copy("newest");
        until(|| *b.host.text.lock().unwrap() == b"newest").await;
        assert_eq!(b.count(), 1);
        assert!(a.inspect(|e| e.peers.values().next().unwrap().rescan).await);
        release.send(()).unwrap();
        until(|| b.count() == 2).await;
        assert_eq!(*b.host.text.lock().unwrap(), b"newest");
    })
    .await
    .unwrap();
}

mod remote;
