use super::*;
use futures_util::stream;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Notify;
use tokio::time::advance;

fn member(id: EndpointId) -> Member {
    Member {
        device: id.to_string(),
        name: "test".into(),
        platform: "test".into(),
        changed: 1,
        removed: false,
    }
}

async fn handler(_: Peer, request: FetchRequest, mut writer: Writer) -> Result<(), Error> {
    match request {
        FetchRequest::Content { key, .. } if key == "broken" => {
            writer.write_all(b"partial").await?;
            return Err(Error::Disconnected);
        }
        FetchRequest::File { .. } => {
            let chunk = vec![7; 64 * 1024];
            loop {
                writer.write_all(&chunk).await?;
                tokio::task::yield_now().await;
            }
        }
        _ => writer.write_all(b"content").await?,
    }
    writer.finish()
}

async fn node(endpoint: Endpoint, addr: EndpointAddr) -> (Network, Events) {
    let (events, rx) = mpsc::unbounded_channel();
    let handler: Handler =
        Arc::new(|peer, request, writer| Box::pin(handler(peer, request, writer)));
    let member = member(addr.id);
    let discovery = stream::iter([DiscoveryEvent::Discovered {
        endpoint_info: addr.into(),
        last_updated: None,
    }]);
    let secret = endpoint.secret_key().clone();
    let running = Running::spawn(endpoint, None, events.clone(), handler.clone(), discovery);
    let mut network = Network {
        secret,
        relay: "https://localhost/".parse().unwrap(),
        events,
        handler,
        running: Some(running),
    };
    network
        .update_members(&[member], &BTreeMap::new())
        .await
        .unwrap();
    (network, Events(rx))
}

async fn event(events: &mut Events) -> Event {
    timeout(Duration::from_secs(5), async {
        loop {
            let event = events.recv().await.unwrap();
            if !matches!(event, Event::PathChanged(..)) {
                return event;
            }
        }
    })
    .await
    .unwrap()
}

async fn connected(events: &mut Events) -> Peer {
    let Event::Connected(peer, path) = event(events).await else {
        panic!("expected connection")
    };
    if let Some(path) = path {
        assert!(path.direct);
    }
    peer
}

#[tokio::test]
async fn simultaneous_dials_restart_and_revocation() {
    let a_key = SecretKey::generate();
    let b_key = SecretKey::generate();
    let (a, a_addr) = loopback(a_key, ALPN).await;
    let (b, b_addr) = loopback(b_key.clone(), ALPN).await;
    let ((mut first, mut left), (second, mut right)) =
        tokio::join!(node(a, b_addr.clone()), node(b, a_addr.clone()));
    let (peer_b, peer_a) = tokio::join!(connected(&mut left), connected(&mut right));
    let link = first.link(&peer_b).await.unwrap();
    assert_ne!(
        link.connection.side().is_client(),
        second
            .link(&peer_a)
            .await
            .unwrap()
            .connection
            .side()
            .is_client()
    );
    assert_eq!(peer_b.device, b_addr.id.to_string());
    assert_eq!(peer_a.device, a_addr.id.to_string());
    let request = Message::AskAge {
        key: "test".into(),
        seq: 1,
    };
    second.send(&peer_a, &request).await.unwrap();
    assert!(matches!(event(&mut left).await, Event::Message(p, m) if p == peer_b && *m == request));
    second.stop().await.unwrap();
    assert!(matches!(event(&mut left).await, Event::Disconnected(p, _) if p == peer_b));
    assert!(!peer_b.is_current());
    assert!(first.send(&peer_b, &request).await.is_err());
    let (b, _) = loopback(b_key.clone(), ALPN).await;
    let (second, mut right) = node(b, a_addr.clone()).await;
    let (new_b, _) = tokio::join!(connected(&mut left), connected(&mut right));
    assert_ne!(new_b, peer_b);
    let mut removed = member(b_addr.id);
    removed.removed = true;
    first
        .update_members(
            &[removed, member(SecretKey::generate().public())],
            &BTreeMap::new(),
        )
        .await
        .unwrap();
    assert!(matches!(event(&mut left).await, Event::Disconnected(p, _) if p == new_b));
    assert!(matches!(
        event(&mut right).await,
        Event::Disconnected(_, Error::Removed)
    ));
    assert!(matches!(event(&mut right).await, Event::Removed(id) if id == a_addr.id.to_string()));
    second.stop().await.unwrap();
    let (b, _) = loopback(b_key, ALPN).await;
    let (mut second, mut right) = node(b, a_addr.clone()).await;
    assert!(matches!(event(&mut right).await, Event::Removed(id) if id == a_addr.id.to_string()));
    second
        .update_members(&[member(a_addr.id)], &BTreeMap::new())
        .await
        .unwrap();
    assert!(matches!(event(&mut right).await, Event::Removed(id) if id == a_addr.id.to_string()));
    second.stop().await.unwrap();
    let (stranger, _) = loopback(SecretKey::generate(), ALPN).await;
    let rejected = timeout(HANDSHAKE, async {
        match stranger.connect(a_addr, ALPN).await {
            Ok(connection) => connection.closed().await,
            Err(error) => panic!("unexpected handshake error: {error}"),
        }
    })
    .await
    .unwrap();
    assert!(
        matches!(rejected, ConnectionError::ApplicationClosed(close) if close.error_code.into_inner() == 1)
    );
    stranger.close().await;
    first.update_members(&[], &BTreeMap::new()).await.unwrap();
    assert!(first.running.is_none());
}

#[tokio::test]
async fn only_explicit_removal_suspends_dialing_until_members_update() {
    let (client, _) = loopback(SecretKey::generate(), ALPN).await;
    let (server, addr) = loopback(SecretKey::generate(), ALPN).await;
    let id = addr.id;
    let (events, mut rx) = mpsc::unbounded_channel();
    let mut manager = Manager::new(
        client,
        None,
        events,
        Arc::new(|peer, request, writer| Box::pin(handler(peer, request, writer))),
    );
    let roster = || Members {
        active: BTreeSet::from([id]),
        ..Members::default()
    };
    manager.set_members(roster());
    manager.addresses.insert(id, addr);
    for code in [1u32, 2] {
        manager.dial_due();
        let (task, outcome) = timeout(HANDSHAKE, async {
            let connection = server.accept().await.unwrap().await.unwrap();
            connection.close(code.into(), b"");
            manager.tasks.join_next_with_id().await.unwrap().unwrap()
        })
        .await
        .unwrap();
        tokio::time::pause();
        manager.complete(task, outcome);
        if code == 1 {
            assert_eq!(manager.dial_due(), Instant::now() + Duration::from_secs(1));
            assert!(rx.is_empty());
            advance(Duration::from_secs(1)).await;
        } else {
            assert!(
                matches!(rx.try_recv().unwrap().0, Event::Removed(device) if device == id.to_string())
            );
            advance(Duration::from_secs(61)).await;
            manager.dial_due();
            assert!(manager.tasks.is_empty());
            manager.set_members(roster());
            manager.dial_due();
            assert_eq!(manager.tasks.len(), 1);
        }
        tokio::time::resume();
    }
    manager.tasks.shutdown().await;
    manager.endpoint.close().await;
    server.close().await;
}

#[tokio::test]
async fn removing_last_peer_rejects_then_stops_network() {
    let (a, a_addr) = loopback(SecretKey::generate(), ALPN).await;
    let (b, b_addr) = loopback(SecretKey::generate(), ALPN).await;
    let mut removed = member(b_addr.id);
    removed.removed = true;
    let ((mut first, mut left), (second, mut right)) =
        tokio::join!(node(a, b_addr), node(b, a_addr.clone()));
    let (_, peer_a) = tokio::join!(connected(&mut left), connected(&mut right));
    first
        .update_members(&[removed], &BTreeMap::new())
        .await
        .unwrap();
    assert!(first.running.is_none());
    assert!(
        matches!(event(&mut right).await, Event::Disconnected(peer, Error::Removed) if peer == peer_a)
    );
    assert!(matches!(event(&mut right).await, Event::Removed(id) if id == a_addr.id.to_string()));
    second.stop().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn discovery_retries_on_timer_and_address_change() {
    let changes = Arc::new(Notify::new());
    let signal = changes.clone();
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    let id = SecretKey::generate().public();
    let mut events = recovering_discovery(
        move || {
            let attempt = count.fetch_add(1, Ordering::Relaxed);
            std::future::ready(if attempt < 2 {
                Err(Error::Endpoint("unavailable".into()))
            } else {
                Ok(stream::iter([DiscoveryEvent::Expired { endpoint_id: id }]))
            })
        },
        move || signal.clone().notified_owned(),
    );
    assert!(timeout(Duration::from_secs(59), events.next())
        .await
        .is_err());
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    assert!(timeout(Duration::from_secs(2), events.next())
        .await
        .is_err());
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    changes.notify_one();
    assert!(
        matches!(timeout(Duration::from_secs(1), events.next()).await, Ok(Some(DiscoveryEvent::Expired { endpoint_id })) if endpoint_id == id)
    );
    assert_eq!(attempts.load(Ordering::Relaxed), 3);
    assert!(timeout(Duration::from_secs(59), events.next())
        .await
        .is_err());
    assert_eq!(attempts.load(Ordering::Relaxed), 3);
    assert!(timeout(Duration::from_secs(2), events.next())
        .await
        .unwrap()
        .is_some());
    assert_eq!(attempts.load(Ordering::Relaxed), 4);
}

#[tokio::test]
async fn content_reset_and_control_during_file_transfer() {
    let (a, a_addr) = loopback(SecretKey::generate(), ALPN).await;
    let (b, b_addr) = loopback(SecretKey::generate(), ALPN).await;
    let ((first, mut left), (second, mut right)) = tokio::join!(node(a, b_addr), node(b, a_addr));
    let (peer_b, peer_a) = tokio::join!(connected(&mut left), connected(&mut right));
    let mut buf = [0; 1024];
    for key in ["ok", "broken"] {
        let mut reader = first
            .fetch(
                &peer_b,
                &FetchRequest::Content {
                    key: key.into(),
                    hash: "hash".into(),
                },
            )
            .await
            .unwrap();
        let mut data = Vec::new();
        loop {
            match reader.read(&mut buf).await {
                Ok(Some(n)) => data.extend_from_slice(&buf[..n]),
                Ok(None) => {
                    assert_eq!(key, "ok");
                    assert_eq!(data, b"content");
                    break;
                }
                Err(error) => {
                    assert_eq!(key, "broken");
                    assert_eq!(error, Error::Frame(frame::Error::Interrupted));
                    break;
                }
            }
        }
    }
    let mut reader = first
        .fetch(
            &peer_b,
            &FetchRequest::File {
                key: "file".into(),
                index: 0,
                offset: 0,
                bytes: u64::MAX,
                modified: None,
            },
        )
        .await
        .unwrap();
    let mut total = 0;
    while total < 1024 * 1024 {
        total += reader.read(&mut buf).await.unwrap().unwrap();
    }
    let control = Message::AskAge {
        key: "latest".into(),
        seq: 1,
    };
    timeout(Duration::from_secs(2), async {
        second.send(&peer_a, &control).await.unwrap();
        assert!(matches!(event(&mut left).await, Event::Message(_, m) if *m == control));
    })
    .await
    .unwrap();
    assert!(reader.read(&mut buf).await.unwrap().is_some());
    drop(reader);
    first.stop().await.unwrap();
    second.stop().await.unwrap();
}

#[tokio::test]
async fn malformed_control_disconnects() {
    for (data, expected) in [
        (vec![0, 0, 0, 1, b'{'], frame::Error::Invalid),
        (u32::MAX.to_be_bytes().to_vec(), frame::Error::TooLarge),
        (vec![0, 0, 0, 2, b'{', b'}'], frame::Error::Invalid),
    ] {
        let (a, _) = loopback(SecretKey::generate(), ALPN).await;
        let (b, b_addr) = loopback(SecretKey::generate(), ALPN).await;
        let (first, mut left) = node(a, b_addr).await;
        let mut candidate = timeout(HANDSHAKE, async {
            let connection = b.accept().await.unwrap().await.unwrap();
            negotiate(connection, Uuid::new_v4(), b.id()).await.unwrap()
        })
        .await
        .unwrap();
        if let Some(round) = candidate.reply {
            candidate.send.write_all(round.as_bytes()).await.unwrap();
        }
        connected(&mut left).await;
        candidate.send.write_all(&data).await.unwrap();
        assert!(
            matches!(event(&mut left).await, Event::Disconnected(_, Error::Frame(error)) if error == expected)
        );
        first.stop().await.unwrap();
        b.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn short_connections_preserve_backoff() {
    let mut slot = Slot::new();
    for seconds in [1, 2, 5, 15, 30, 30] {
        let start = Instant::now();
        advance(Duration::from_millis(50)).await;
        slot.closed(start);
        let delay = Duration::from_secs(seconds);
        assert_eq!(slot.due - Instant::now(), delay);
        advance(delay).await;
    }
    let start = Instant::now();
    advance(STABLE).await;
    slot.closed(start);
    assert_eq!(slot.due - Instant::now(), Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn stale_peer_retry_caps_at_ten_minutes_and_manual_retry_is_immediate() {
    let mut slot = Slot::new();
    slot.last_seen = Some(current_timestamp() - 86401.0);
    for seconds in [1, 2, 5, 15, 30, 60, 120, 300, 600] {
        let start = Instant::now();
        slot.failed();
        assert_eq!(slot.due - start, Duration::from_secs(seconds));
        advance(Duration::from_millis(10)).await;
    }
    let start = Instant::now();
    slot.failed();
    assert_eq!(slot.due - start, Duration::from_secs(600));
    slot.retry_now();
    assert_eq!(slot.due, Instant::now());
    let mut recent = Slot::new();
    recent.last_seen = Some(current_timestamp() - 3600.0);
    for _ in 0..8 {
        recent.failed();
    }
    assert_eq!(recent.due - Instant::now(), Duration::from_secs(30));
    let mut unknown = Slot::new();
    for _ in 0..8 {
        unknown.failed();
    }
    assert_eq!(unknown.due - Instant::now(), Duration::from_secs(30));
}

#[tokio::test(start_paused = true)]
async fn no_members_and_wake_threshold() {
    let (network, _) = Network::start(
        &[9; 32],
        "https://localhost/",
        &[],
        &BTreeMap::new(),
        handler,
    )
    .await
    .unwrap();
    assert!(network.running.is_none());
    let wall = SystemTime::UNIX_EPOCH;
    let last = (wall, Instant::now());
    advance(Duration::from_secs(1)).await;
    assert!(!woke(last, (wall + Duration::from_secs(6), Instant::now())));
    assert!(woke(last, (wall + Duration::from_secs(7), Instant::now())));
}

#[tokio::test]
async fn bounded_discovery_preserves_dials_and_members() {
    let (client, _) = loopback(SecretKey::generate(), ALPN).await;
    let (events, _rx) = mpsc::unbounded_channel();
    let mut manager = Manager::new(
        client,
        None,
        events,
        Arc::new(|p, q, w| Box::pin(handler(p, q, w))),
    );
    let id = SecretKey::generate().public();
    manager.slots.insert(id, Slot::new());
    for _ in 0..MAX_ADDRESSES {
        manager.discovered(EndpointAddr::new(SecretKey::generate().public()));
    }
    let dial = manager.tasks.spawn(std::future::pending());
    manager.slots.get_mut(&id).unwrap().dial = Some(dial.clone());
    for port in 1..=4 {
        manager.discovered(EndpointAddr::new(id).with_ip_addr(([127, 0, 0, 1], port).into()));
        manager.discovered(EndpointAddr::new(SecretKey::generate().public()));
    }
    assert_eq!(manager.addresses.len(), MAX_ADDRESSES);
    assert!(manager.addresses.contains_key(&id));
    assert_eq!(manager.slots[&id].dial.as_ref().unwrap().id(), dial.id());
    assert!(!dial.is_finished());
    manager.tasks.shutdown().await;
    let slot = manager.slots.get_mut(&id).unwrap();
    slot.dial = None;
    slot.failed();
    manager.discovered(EndpointAddr::new(id).with_ip_addr(([127, 0, 0, 1], 10).into()));
    assert!(manager.slots[&id].due <= Instant::now());
    assert_eq!(manager.slots[&id].retry, 1);
    manager.endpoint.close().await;
}

#[tokio::test]
async fn excess_handshake_is_refused() {
    let (server, addr) = loopback(SecretKey::generate(), ALPN).await;
    let (client, _) = loopback(SecretKey::generate(), ALPN).await;
    let slots = Arc::new(Semaphore::new(1));
    let held = slots.clone().try_acquire_owned().unwrap();
    let attempt = tokio::spawn(async move { client.connect(addr, ALPN).await });
    let incoming = timeout(HANDSHAKE, server.accept()).await.unwrap().unwrap();
    assert!(admit(incoming, &slots).is_none());
    assert!(timeout(HANDSHAKE, attempt).await.unwrap().unwrap().is_err());
    drop(held);
    assert_eq!(slots.available_permits(), 1);
    server.close().await;
}

#[tokio::test]
async fn early_history_waits_for_control_without_blocking_it() {
    let (a, a_addr) = loopback(SecretKey::generate(), ALPN).await;
    let (b, b_addr) = loopback(SecretKey::generate(), ALPN).await;
    let ((first, mut left), (second, mut right)) = tokio::join!(node(a, b_addr), node(b, a_addr));
    let (peer, _) = tokio::join!(connected(&mut left), connected(&mut right));
    let link = first.link(&peer).await.unwrap();
    let mut history = link.open_history().await.unwrap();
    assert_eq!(history.priority().unwrap(), 1);
    let changes = Message::Changes {
        records: vec![],
        covers: Some(Default::default()),
        favorites_complete: false,
    };
    frame::write_history(&mut history, 2, &changes)
        .await
        .unwrap();
    let have = Message::Have {
        have: Default::default(),
        history_since: Some(0),
        clipboard: false,
        favorites: false,
        all_favorites: false,
    };
    let age = Message::AskAge {
        key: "live".into(),
        seq: 1,
    };
    let group = Message::Group {
        group: crate::sync::wire::Group {
            relay: "test".into(),
            relay_changed: 1,
            members: vec![],
        },
    };
    for control in [have, age, group] {
        link.send(&control).await.unwrap();
        assert!(matches!(event(&mut right).await, Event::Message(_, m) if *m == control));
    }
    assert!(matches!(event(&mut right).await, Event::Message(_, m) if *m == changes));
    let mut intervals = crate::sync::ranges::Ranges::default();
    for n in 1..=25_000 {
        intervals.insert(2 * n, 2 * n);
    }
    let large = Message::Changes {
        records: vec![],
        covers: Some(intervals),
        favorites_complete: true,
    };
    assert!(frame::encode(&large, MAX_FRAME).unwrap().len() > frame::HISTORY_FRAME);
    frame::write_history(&mut history, 2, &large).await.unwrap();
    assert!(matches!(event(&mut right).await, Event::Message(_, m) if *m == large));
    first.stop().await.unwrap();
    second.stop().await.unwrap();
}
