use super::*;
use crate::sync::wire::Member;
use futures_util::stream;

fn identity(name: &str) -> Identity {
    Identity {
        device: SecretKey::generate().public().to_string(),
        name: name.to_owned(),
        platform: "macos".into(),
        group: Group {
            relay: relay(1).unwrap().to_string(),
            relay_changed: 1,
            members: Vec::new(),
        },
    }
}

#[test]
fn normalize_and_reject_invalid_codes() {
    assert_eq!(
        Code::parse("oIl0 abcd-eFgH").unwrap().formatted(),
        "0110-ABCD-EFGH"
    );
    for code in ["0000-AAAA-BBBU", "AA", "0110-ABCD-EFGHH", "😊"] {
        assert!(matches!(Code::parse(code), Err(Error::InvalidCode)));
    }
    assert!(matches!(
        Code::parse("5000-0000-0000"),
        Err(Error::InvalidRelay)
    ));
    for i in 0..RELAYS.len() {
        let code = Code::generate(i).unwrap();
        let parsed = Code::parse(&code.formatted()).unwrap();
        assert_eq!(code.0, parsed.0);
        assert_eq!(relay_index(&parsed.relay().unwrap().to_string()), Ok(i));
    }
}

#[test]
fn join_only_an_existing_group_with_another_active_member() {
    let mut a = identity("a");
    let mut b = identity("b");
    assert_eq!(decide(&a, &a), Err(Error::SameDevice));
    let mut member = Member {
        device: identity("c").device,
        name: "c".into(),
        platform: "windows".into(),
        changed: 1,
        removed: true,
    };
    a.group.members.push(member.clone());
    assert_eq!(decide(&a, &b), Ok(Join::New));
    member.removed = false;
    b.group.members.push(member.clone());
    assert_eq!(decide(&a, &b), Ok(Join::DisplayJoinsInput));
    assert_eq!(decide(&b, &a), Ok(Join::InputJoinsDisplay));
    a.group.members[0] = member;
    assert_eq!(decide(&a, &b), Err(Error::BothGrouped));
}

#[tokio::test]
async fn pairing_returns_both_identities_after_discovery_stops() {
    let a = identity("显示");
    let b = identity("输入");
    let (shown, entered) = loopback_pair(a.clone(), b.clone()).await;
    let paired = shown.unwrap();
    assert_eq!(paired.display, a);
    assert_eq!(paired.input, b);
    assert_eq!(paired.join, Join::New);
    assert_eq!(entered.unwrap(), paired);
}

#[tokio::test]
async fn five_incorrect_proofs_expire_the_code() {
    let valid = Code::parse("0000-0000-0000")
        .unwrap()
        .derive()
        .await
        .unwrap();
    let wrong = Code::parse("0000-0000-0001")
        .unwrap()
        .derive()
        .await
        .unwrap();
    assert_ne!(valid.secret.public(), wrong.secret.public());
    let (server, addr) = net::loopback(valid.secret, ALPN).await;
    let display = launch(
        server.clone(),
        display(server, identity("a"), valid.auth, stream::pending()),
    );
    let (client, _) = net::loopback(SecretKey::generate(), ALPN).await;
    for _ in 0..5 {
        let connection = timeout(HANDSHAKE, client.connect(addr.clone(), ALPN))
            .await
            .unwrap()
            .unwrap();
        let result = timeout(
            HANDSHAKE,
            exchange(&connection, &identity("b"), &wrong.auth, false),
        )
        .await
        .unwrap();
        assert_eq!(result, Err(Error::Authentication));
        timeout(HANDSHAKE, connection.closed()).await.unwrap();
    }
    assert_eq!(
        timeout(HANDSHAKE, display.wait()).await.unwrap(),
        Err(Error::TooManyAttempts)
    );
    client.close().await;
}

#[tokio::test]
async fn cancellation_shuts_down_endpoint() {
    let (endpoint, _) = net::loopback(SecretKey::generate(), ALPN).await;
    let pairing = launch(endpoint.clone(), std::future::pending());
    assert_eq!(pairing.cancel().await, Err(Error::Cancelled));
    assert!(endpoint.is_closed());
}

#[tokio::test(start_paused = true)]
async fn expires_at_ten_minutes() {
    let start = Instant::now();
    expiry().await;
    assert!((LIFETIME..LIFETIME + Duration::from_secs(1)).contains(&start.elapsed()));
}

pub(crate) async fn loopback_pair(
    a: Identity,
    b: Identity,
) -> (Result<Paired, Error>, Result<Paired, Error>) {
    let code = Code::generate(1).unwrap();
    let parsed = Code::parse(&code.formatted()).unwrap();
    let (left, right) = tokio::join!(code.derive(), parsed.derive());
    let (left, right) = (left.unwrap(), right.unwrap());
    let (server, addr) = net::loopback(left.secret, ALPN).await;
    assert_eq!(addr.id, right.secret.public());
    let (client, _) = net::loopback(SecretKey::generate(), ALPN).await;
    let display = launch(
        server.clone(),
        display(server, a, left.auth, stream::empty()),
    );
    let input = launch(
        client.clone(),
        input(client, addr, b, right.auth, stream::empty()),
    );
    timeout(Duration::from_secs(10), async {
        tokio::join!(display.wait(), input.wait())
    })
    .await
    .unwrap()
}
