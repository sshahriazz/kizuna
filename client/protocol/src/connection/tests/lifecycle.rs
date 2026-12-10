//! Sleep, wake and a new network (C5.2): asleep it lets the socket go and
//! times nothing; awake it connects at once, not at the next backoff; a
//! network change checks an open connection and replaces a dead one at
//! once, keeping a live one.

use kizuna_client_core::backend::Lifecycle;
use kizuna_contract_envelope::{Heartbeat, UpdateRequired};

use super::super::{CHECK_TIMEOUT, CONNECT_TIMEOUT, backoff_ceiling};
use super::*;

/// A heartbeat long enough that no beat comes during a test.
const LONG_HB: u32 = 60_000;

const ONE_HOUR: u64 = 3_600_000;

impl Rig {
    fn life(&mut self, change: Lifecycle) -> Vec<Output> {
        self.conn.lifecycle(change, self.now);
        self.take()
    }

    /// Up and welcomed with [`LONG_HB`].
    fn admit_long(&mut self) {
        self.up();
        self.say(welcome(LONG_HB));
    }
}

/// The ids of the connection's own pings among `outputs`.
fn pings(outputs: &[Output]) -> Vec<u64> {
    written(outputs)
        .into_iter()
        .filter_map(|b| match b {
            Body::Command(c) if c.req_id & PING_BIT != 0 => Some(c.req_id),
            _ => None,
        })
        .collect()
}

fn opens(outputs: &[Output]) -> usize {
    outputs
        .iter()
        .filter(|o| matches!(o, Output::Open(_)))
        .count()
}

/// Asleep: a goodbye, `Suspended`, then nothing for an hour (no beats,
/// no attempts); commands wait, and a late word from the old socket is
/// ignored.
#[test]
fn asleep_it_says_goodbye_and_times_nothing() {
    let mut rig = Rig::new();
    let socket = rig.socket;
    rig.admit_long();
    rig.send(1, Command::Ping);
    rig.set(1_000);
    let asleep = rig.life(Lifecycle::Suspend);
    assert_eq!(
        asleep,
        [
            Output::Close(socket),
            Output::Event(Box::new(Event::Status(Status::Suspended))),
        ]
    );
    assert_eq!(rig.conn.next_wake(), None, "nothing timed");
    assert!(rig.at(ONE_HOUR).is_empty(), "no attempts while asleep");
    assert_eq!(events(&rig.send(2, Command::Ping)), [Event::Queued(2)]);
    rig.conn.closed(socket, Closed::Lost, rig.now);
    assert!(rig.take().is_empty(), "the old socket is gone already");
    assert!(rig.life(Lifecycle::Suspend).is_empty(), "asleep already");
}

/// Awake: `Connecting` and a new socket at once; welcomed, the unanswered
/// command and the one queued while asleep go, with their keys.
#[test]
fn awake_it_connects_at_once_and_sends_what_waited() {
    let mut rig = Rig::new();
    rig.admit_long();
    rig.send(1, Command::Ping);
    rig.life(Lifecycle::Suspend);
    rig.send(2, Command::Ping);

    rig.set(ONE_HOUR);
    let awake = rig.life(Lifecycle::Resume);
    assert_eq!(events(&awake), [Event::Status(Status::Connecting)]);
    assert_eq!(awake.last(), Some(&Output::Open(rig.socket)));
    let welcomed = rig.admit();
    let sent = commands(&welcomed);
    let ids: Vec<u64> = sent.iter().map(|c| c.req_id).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(sent[0].idempotency_key, key(1), "the same key");
}

/// Six failures in, the next attempt may be seconds away: waking
/// connects now (no tick: the lifecycle, not the clock), and a failure
/// after it backs off from the first step. Asleep in the wait, the wait
/// never ends by itself.
#[test]
fn waking_skips_the_backoff_and_starts_it_over() {
    for asleep in [false, true] {
        let mut rig = Rig::with(None, 3);
        for _ in 0..5 {
            rig.lose();
            rig.wake();
        }
        let (attempt, retry_at) = reconnecting(&rig.lose());
        assert_eq!(attempt, 6);
        if asleep {
            assert_eq!(
                events(&rig.life(Lifecycle::Suspend)),
                [Event::Status(Status::Suspended)]
            );
            assert!(rig.at(retry_at.as_millis() + ONE_HOUR).is_empty());
        }

        let awake = rig.life(Lifecycle::Resume);
        assert_eq!(events(&awake), [Event::Status(Status::Connecting)]);
        assert_eq!(opens(&awake), 1, "at once: {awake:?}");
        let (attempt, retry_at) = reconnecting(&rig.lose());
        assert_eq!(attempt, 1, "the backoff starts over");
        assert!(retry_at <= rig.now + backoff_ceiling(1));
    }
}

/// Asleep while opening: the attempt is let go of, and its deadline and a
/// late `opened` do nothing.
#[test]
fn asleep_while_opening_lets_the_attempt_go() {
    let mut rig = Rig::new();
    let socket = rig.socket;
    assert_eq!(
        rig.life(Lifecycle::Suspend),
        [
            Output::Abandon(socket),
            Output::Event(Box::new(Event::Status(Status::Suspended))),
        ]
    );
    assert!(rig.at((at(0) + CONNECT_TIMEOUT).as_millis()).is_empty());
    assert!(rig.up().is_empty(), "too late");
}

/// A network change on a live connection: one ping; answered in time,
/// nothing drops (the round trip is measured), and the beats go on.
#[test]
fn a_new_network_keeps_a_live_connection() {
    let mut rig = Rig::new();
    let socket = rig.socket;
    rig.admit_long();
    rig.set(1_000);
    let checked = rig.life(Lifecycle::NetworkChanged);
    assert_eq!(pings(&checked), [PING_BIT | 1]);
    assert!(events(&checked).is_empty());
    assert_eq!(rig.conn.next_wake(), Some(at(1_000) + CHECK_TIMEOUT));
    // Another change during the check: no second ping.
    assert!(rig.life(Lifecycle::NetworkChanged).is_empty());

    rig.set(1_040);
    assert_eq!(
        events(&rig.say(ok(PING_BIT | 1))),
        [Event::Status(Status::Connected { rtt: ms(40) })]
    );
    assert_eq!(rig.conn.next_wake(), Some(at(u64::from(LONG_HB))));
    assert!(rig.at(10_000).is_empty(), "kept");
    assert_eq!(rig.socket, socket);
}

/// A network change on a dead connection: the check's ping goes
/// unanswered (other frames don't count), and at its deadline the socket
/// is dropped and a new one opened at once: `Connecting`, not a backoff.
#[test]
fn a_new_network_replaces_a_dead_connection_at_once() {
    let mut rig = Rig::new();
    let dead = rig.socket;
    rig.admit_long();
    rig.send(1, Command::Ping);
    rig.set(1_000);
    rig.life(Lifecycle::NetworkChanged);
    rig.set(1_500);
    rig.say(Body::Heartbeat(Heartbeat::default()));
    let deadline = (at(1_000) + CHECK_TIMEOUT).as_millis();
    assert!(rig.at(deadline - 1).is_empty());

    let replaced = rig.at(deadline);
    assert_eq!(replaced.first(), Some(&Output::Abandon(dead)), "no goodbye");
    assert_eq!(events(&replaced), [Event::Status(Status::Connecting)]);
    assert_eq!(replaced.last(), Some(&Output::Open(rig.socket)));
    assert_ne!(rig.socket, dead);
    // The unanswered command goes again on the new connection.
    let again = commands(&rig.admit());
    assert_eq!(again.first().map(|c| c.req_id), Some(1));
}

/// Waiting to reconnect, or opening, on a new network: a fresh attempt
/// now.
#[test]
fn a_new_network_retries_at_once() {
    let mut rig = Rig::new();
    let first = rig.socket;
    reconnecting(&rig.lose());
    let retried = rig.life(Lifecycle::NetworkChanged);
    assert_eq!(events(&retried), [Event::Status(Status::Connecting)]);
    assert_eq!(opens(&retried), 1);
    let opening = rig.socket;
    assert_ne!(opening, first);

    // Opening (the socket may be on the old network): started again.
    let again = rig.life(Lifecycle::NetworkChanged);
    assert_eq!(again.first(), Some(&Output::Abandon(opening)));
    assert_eq!(opens(&again), 1);
}

/// Asleep, only waking (or Retry) connects: a network change does
/// nothing, and a new session is kept for the connection after waking.
#[test]
fn asleep_only_waking_or_retry_connects() {
    let mut rig = Rig::new();
    rig.admit_long();
    rig.life(Lifecycle::Suspend);
    assert!(rig.life(Lifecycle::NetworkChanged).is_empty());
    rig.conn.set_session(Some("kzs_new".to_owned()), rig.now);
    assert!(rig.take().is_empty(), "connects once awake");

    rig.conn.retry_now(rig.now);
    let retried = rig.take();
    assert_eq!(events(&retried), [Event::Status(Status::Connecting)]);
    let bodies = written(&rig.up());
    let [Body::Hello(hello)] = bodies.as_slice() else {
        panic!("hello")
    };
    assert_eq!(hello.session_token, b"kzs_new");
}

/// Waking with the connection still open (no `Suspend` came first) checks
/// it, as a network change does.
#[test]
fn waking_with_a_connection_open_checks_it() {
    let mut rig = Rig::new();
    rig.admit_long();
    assert_eq!(pings(&rig.life(Lifecycle::Resume)), [PING_BIT | 1]);
}

/// Too old, or stopped: no lifecycle change does anything.
#[test]
fn too_old_or_stopped_stays_so() {
    let mut rig = Rig::new();
    rig.up();
    rig.say(control(control::Action::UpdateRequired(UpdateRequired {
        min_client_version: "2.0.0".to_owned(),
        release_url: "https://example.test/r".to_owned(),
        protocol: 0,
    })));
    let mut stopped = Rig::new();
    stopped.conn.stop();
    stopped.take();
    for rig in [&mut rig, &mut stopped] {
        for change in [
            Lifecycle::Suspend,
            Lifecycle::Resume,
            Lifecycle::NetworkChanged,
        ] {
            assert!(rig.life(change).is_empty(), "{change:?}");
        }
        assert_eq!(rig.conn.next_wake(), None);
    }
}
