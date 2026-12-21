//! Connecting: `Hello`, `Welcome`, the connect timeout, and the backoff
//! between attempts.

use kizuna_client_core::backend::{ServerInfo, SessionStart, Status};

use super::super::jitter::Jitter;
use super::super::{BACKOFF_MAX, CONNECT_TIMEOUT, backoff_ceiling};
use super::*;

#[test]
fn it_opens_says_hello_and_is_welcomed() {
    let mut rig = Rig::with(Some("kzs_me"), 1);
    assert_eq!(rig.conn.next_wake(), Some(at(0) + CONNECT_TIMEOUT));
    rig.set(5);
    let said = rig.up();
    assert!(said.iter().all(|o| o.socket() == Some(rig.socket)));
    let bodies = written(&said);
    let [Body::Hello(hello)] = bodies.as_slice() else {
        panic!("hello first, saw {said:?}")
    };
    assert_eq!(hello.client_version, "1.2.3");
    assert_eq!(hello.session_token, b"kzs_me");
    assert!(hello.resume_token.is_empty(), "nothing to resume yet");
    assert_eq!(hello.last_session_seq, 0);
    let device = hello.device.clone().unwrap();
    assert_eq!(
        (device.platform.as_str(), device.channel.as_str()),
        ("macos", "dev")
    );

    rig.set(35);
    let welcomed = rig.say(welcome(25_000));
    assert_eq!(
        events(&welcomed),
        [
            Event::Welcome(ServerInfo {
                server_version: "0.9.0".to_owned(),
                protocol: 0,
                min_client_version: "0.1.0".to_owned(),
                heartbeat_interval: Duration::from_secs(25),
                session_id: "ab01".to_owned(),
                principal_id: None,
                start: SessionStart::New,
                presence_kept: false,
            }),
            // The first round trip is Hello → Welcome.
            Event::Status(Status::Connected { rtt: ms(30) }),
        ]
    );
    assert!(written(&welcomed).is_empty(), "nothing to send yet");
    assert_eq!(rig.conn.next_wake(), Some(at(25_035)), "the first beat");
}

#[test]
fn no_welcome_within_the_connect_timeout_is_a_lost_attempt() {
    // Counted from Open, the socket up or not.
    for up in [false, true] {
        let mut rig = Rig::new();
        let first = rig.socket;
        if up {
            rig.set(4_000);
            rig.up();
        }
        assert!(rig.at(9_999).is_empty());
        let lost = rig.at(10_000);
        assert_eq!(lost.first(), Some(&Output::Abandon(first)));
        let (attempt, retry_at) = reconnecting(&lost);
        assert_eq!(attempt, 1);
        assert!(retry_at <= at(10_000) + backoff_ceiling(1));
        assert_eq!(rig.conn.next_wake(), Some(retry_at));
    }
}

/// The waits of eight failed attempts in a row, and what follows: each
/// within its ceiling, the attempt counted.
fn eight_failures(seed: u64) -> Vec<Duration> {
    let mut rig = Rig::with(None, seed);
    let mut waits = Vec::new();
    for attempt in 1..=8 {
        let lost = rig.lose();
        let (counted, retry_at) = reconnecting(&lost);
        assert_eq!(counted, attempt);
        let wait = retry_at - rig.now;
        assert!(wait <= backoff_ceiling(attempt), "{attempt}: {wait:?}");
        waits.push(wait);
        if wait > Duration::ZERO {
            assert!(rig.at(retry_at.as_millis() - 1).is_empty(), "not yet");
        }
        let again = rig.at(retry_at.as_millis());
        // F-C9: the wait is over, the next attempt is under way.
        assert_eq!(
            again,
            [
                Output::Event(Box::new(Event::Status(Status::Connecting))),
                Output::Open(rig.socket)
            ]
        );
    }
    waits
}

#[test]
fn backoff_doubles_with_seeded_jitter() {
    let waits = eight_failures(42);
    // Each wait is drawn for its own attempt (not always the first's).
    let mut reference = Jitter::new(42);
    let expected: Vec<_> = (1..=8).map(|a| reference.backoff(a)).collect();
    assert_eq!(waits, expected);
    assert!(
        waits[5..].iter().any(|w| *w > backoff_ceiling(1)),
        "later waits are longer: {waits:?}"
    );
    assert_eq!(waits, eight_failures(42), "the same seed, the same waits");
    assert_ne!(waits, eight_failures(43));
    assert!(waits.iter().all(|w| *w <= BACKOFF_MAX));
}

#[test]
fn a_welcome_resets_the_attempts() {
    let mut rig = Rig::new();
    for attempt in 1..=3 {
        assert_eq!(reconnecting(&rig.lose()).0, attempt);
        rig.wake();
    }
    rig.admit();
    assert_eq!(reconnecting(&rig.lose()).0, 1);
}

#[test]
fn retry_skips_the_wait_and_keeps_counting() {
    let mut rig = Rig::new();
    let first = rig.socket;
    assert_eq!(reconnecting(&rig.lose()).0, 1);
    rig.conn.retry_now(rig.now);
    let now = rig.take();
    assert_ne!(rig.socket, first);
    // F-C9: Retry says it connects.
    assert_eq!(
        now,
        [
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket)
        ]
    );
    assert_eq!(reconnecting(&rig.lose()).0, 2);

    // Connecting or connected, Retry changes nothing.
    rig.wake();
    rig.conn.retry_now(rig.now);
    assert!(rig.take().is_empty());
    rig.admit();
    rig.conn.retry_now(rig.now);
    assert!(rig.take().is_empty());
}

#[test]
fn a_busy_server_is_believed_about_when_to_come_back() {
    let mut rig = Rig::new();
    rig.set(1_000);
    let socket = rig.socket;
    rig.conn.closed(
        socket,
        Closed::TooManyRequests {
            retry_after: Some("3".to_owned()),
        },
        rig.now,
    );
    let (attempt, retry_at) = reconnecting(&rig.take());
    assert_eq!(attempt, 1);
    let wait = retry_at - rig.now;
    assert!(wait >= ms(3_000) && wait < ms(4_000), "{wait:?}");

    // Retry doesn't wait.
    rig.conn.retry_now(rig.now);
    assert_eq!(
        rig.take(),
        [
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket)
        ]
    );

    // No header: a second, give or take.
    let socket = rig.socket;
    rig.conn.closed(
        socket,
        Closed::TooManyRequests { retry_after: None },
        rig.now,
    );
    let (attempt, retry_at) = reconnecting(&rig.take());
    assert_eq!(attempt, 2);
    assert!(retry_at - rig.now >= ms(1_000) && retry_at - rig.now < ms(2_000));
}

/// The server's part in one test.
type Server<'a> = &'a dyn Fn(&mut Rig) -> Vec<Output>;

#[test]
fn answers_other_than_welcome_lose_the_attempt() {
    let heartbeat = Body::Heartbeat(kizuna_contract_envelope::Heartbeat::default());
    let resync = control(control::Action::Resync(
        kizuna_contract_envelope::Resync::default(),
    ));
    let answers: [Server<'_>; 4] = [
        &|rig| rig.say(heartbeat.clone()),
        &|rig| rig.say(resync.clone()),
        &|rig| rig.say(ok(1)),
        &|rig| rig.raw(&[0xff, 0xff, 0xff]),
    ];
    for answer in answers {
        let mut rig = Rig::new();
        rig.up();
        let socket = rig.socket;
        let lost = answer(&mut rig);
        assert_eq!(lost.first(), Some(&Output::Abandon(socket)), "{lost:?}");
        assert_eq!(reconnecting(&lost).0, 1);
    }
}

/// C8 review: a Welcome naming a bad principal (not 16 bytes, or nil) is a
/// lost connection: nobody is taken as signed in, and it comes back.
#[test]
fn a_welcome_with_a_bad_principal_is_lost() {
    let mut rig = Rig::new();
    for (attempt, bad) in [vec![1, 2], vec![0u8; 16]].into_iter().enumerate() {
        rig.up();
        let socket = rig.socket;
        let Body::Welcome(mut odd) = welcome(HB) else {
            unreachable!()
        };
        odd.principal_id = bad;
        let lost = rig.say(Body::Welcome(odd));
        assert!(matches!(lost.first(), Some(Output::Warn(w)) if w.contains("bad principal")));
        assert!(lost.contains(&Output::Abandon(socket)));
        assert!(
            !events(&lost).iter().any(|e| matches!(
                e,
                Event::Welcome(_) | Event::Status(Status::Connected { .. })
            )),
            "lost, not welcomed: {lost:?}"
        );
        assert_eq!(reconnecting(&lost).0, u32::try_from(attempt).unwrap() + 1);
        rig.wake();
    }
    let welcomed = rig.admit();
    assert!(
        events(&welcomed)
            .iter()
            .any(|e| matches!(e, Event::Welcome(_)))
    );
}

#[test]
fn what_a_socket_says_before_it_is_up_or_after_it_is_let_go_is_ignored() {
    let mut rig = Rig::new();
    // Not up yet: no Hello went, so no answer is read.
    assert!(rig.say(welcome(HB)).is_empty());
    rig.conn.heard(rig.socket, rig.now);
    assert!(rig.take().is_empty());

    // Let go of (a new session): the old socket's news is old.
    rig.up();
    let old = rig.socket;
    rig.conn.set_session(Some("kzs".to_owned()), rig.now);
    rig.take();
    assert_ne!(rig.socket, old);
    rig.conn.opened(old, rig.now);
    rig.conn
        .received(old, &encode(&frame(welcome(HB))), rig.now);
    rig.conn.closed(old, Closed::Lost, rig.now);
    assert!(rig.take().is_empty());
    // The new one is still opening.
    assert!(matches!(written(&rig.up()).as_slice(), [Body::Hello(_)]));
}
