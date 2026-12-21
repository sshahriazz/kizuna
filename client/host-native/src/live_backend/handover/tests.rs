//! The hand-over's rules (C11), through the app's poll: what still goes
//! in past the bound, what is left out, what takes another's place, and
//! the one resync that ends the poll.

use std::sync::Arc;
use std::time::{Duration, Instant};

use kizuna_client_core::backend::{
    Backend, CommandId, Event, Id, Push, Reply, ServerInfo, SessionStart, SignedOutReason, Status,
    Typing,
};
use kizuna_client_core::time::Moment;

use super::super::{FromConn, HANDOVER_LIMIT, LiveBackend};
use super::Handover;

/// When the app polls.
const NOW: Moment = Moment::from_millis(1_000);

/// A backend polling only what the test hands over, signed out.
fn rig() -> (LiveBackend, Arc<Handover>) {
    let handover = Arc::new(Handover::default());
    (LiveBackend::on(handover.clone(), None), handover)
}

/// Push `n` (a session revoked), as the app gets it.
fn pushed(n: usize) -> Event {
    let n = u128::try_from(n).unwrap();
    Event::Pushed(Push::SessionRevoked {
        id: Id::from_u128(n),
    })
}

/// `event`, as the socket thread hands it over.
fn from(event: Event) -> FromConn {
    FromConn::Event(Box::new(event))
}

fn push(n: usize) -> FromConn {
    from(pushed(n))
}

fn answered(id: CommandId) -> Event {
    Event::Reply(id, Ok(Reply::Pong))
}

fn connected(ms: u64) -> Event {
    Event::Status(Status::Connected {
        rtt: Duration::from_millis(ms),
    })
}

/// Lost, trying again now (as the app gets it, polled at [`NOW`]).
fn reconnecting() -> (FromConn, Event) {
    let lost = FromConn::Reconnecting {
        attempt: 1,
        retry_at: Instant::now(),
    };
    let event = Event::Status(Status::Reconnecting {
        attempt: 1,
        retry_at: NOW,
    });
    (lost, event)
}

fn welcome() -> Event {
    Event::Welcome(ServerInfo {
        server_version: "0.9.0".to_owned(),
        protocol: 0,
        min_client_version: "0.1.0".to_owned(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "ab01".to_owned(),
        principal_id: None,
        start: SessionStart::New,
        presence_kept: false,
    })
}

/// The queue filled to the bound with pushes 1 to [`HANDOVER_LIMIT`];
/// those pushes as the app gets them.
fn fill(handover: &Handover) -> Vec<Event> {
    (1..=HANDOVER_LIMIT)
        .map(|n| {
            handover.put(push(n));
            pushed(n)
        })
        .collect()
}

#[test]
fn within_the_bound_everything_comes_in_order() {
    let (mut backend, handover) = rig();
    handover.put(push(1));
    handover.put(from(answered(1)));
    handover.put(from(Event::Queued(2)));
    handover.put(from(connected(5)));
    handover.put(from(connected(6)));
    handover.put(push(2));
    assert_eq!(
        backend.poll(NOW),
        [
            pushed(1),
            answered(1),
            Event::Queued(2),
            connected(5),
            connected(6),
            pushed(2),
        ]
    );
    assert_eq!(backend.poll(NOW), [], "taken");
}

#[test]
fn past_the_bound_pushes_are_left_out_and_the_poll_ends_in_one_resync() {
    let (mut backend, handover) = rig();
    let mut expected = fill(&handover);
    // Past it, pushes are left out; answers and the connection's own
    // changes still go in, in order.
    let (lost, reconnecting) = reconnecting();
    handover.put(push(9_001));
    handover.put(from(answered(1)));
    handover.put(from(Event::Queued(2)));
    handover.put(push(9_002));
    handover.put(lost);
    handover.put(from(welcome()));
    handover.put(push(9_003));
    handover.put(FromConn::SignedOut {
        reason: SignedOutReason::Revoked,
        token: None,
    });
    handover.put(from(answered(2)));
    handover.put(push(9_004));
    expected.extend([
        answered(1),
        Event::Queued(2),
        reconnecting,
        welcome(),
        Event::SignedOut(SignedOutReason::Revoked),
        answered(2),
        Event::Resync,
    ]);
    assert_eq!(backend.poll(NOW), expected);

    // One resync per fall behind: the next poll has none, and pushes go
    // in again.
    handover.put(push(9_005));
    assert_eq!(backend.poll(NOW), [pushed(9_005)]);
}

#[test]
fn past_the_bound_a_round_trip_takes_the_place_of_the_one_before() {
    let (mut backend, handover) = rig();
    let mut expected = fill(&handover);
    let (lost, reconnecting) = reconnecting();
    for ms in [5, 6, 7] {
        handover.put(from(connected(ms)));
    }
    // Lost and back: the edges stay, each one.
    handover.put(lost);
    handover.put(from(welcome()));
    handover.put(from(connected(8)));
    handover.put(from(connected(9)));
    expected.extend([connected(7), reconnecting, welcome(), connected(9)]);
    assert_eq!(backend.poll(NOW), expected, "nothing left out: no resync");
}

/// The server's `Control.Resync` and falling behind are the same news:
/// one resync, after everything that came.
#[test]
fn the_servers_resync_and_falling_behind_make_one_resync() {
    let (mut backend, handover) = rig();
    handover.put(push(1));
    handover.put(from(Event::Resync));
    handover.put(push(2));
    assert_eq!(backend.poll(NOW), [pushed(1), pushed(2), Event::Resync]);

    let mut expected = fill(&handover);
    handover.put(from(Event::Resync));
    handover.put(push(9_001));
    handover.put(from(Event::Resync));
    expected.push(Event::Resync);
    assert_eq!(backend.poll(NOW), expected);
    assert_eq!(backend.poll(NOW), []);
}

/// O1: past the bound the heartbeat's heads are dropped (the next
/// heartbeat says them again), with no resync of their own; within it
/// they come in order.
#[test]
fn past_the_bound_the_heads_are_dropped() {
    let (mut backend, handover) = rig();
    let heads = Event::Heads(vec![(Id::from_u128(0xc1), 7)]);
    handover.put(from(heads.clone()));
    handover.put(push(1));
    assert_eq!(backend.poll(NOW), [heads.clone(), pushed(1)]);

    let mut expected = fill(&handover);
    handover.put(from(heads));
    handover.put(from(answered(1)));
    expected.push(answered(1));
    assert_eq!(backend.poll(NOW), expected, "nothing left out: no resync");
}

/// Typing is live-only (the server never replays it), over in seconds:
/// past the bound it is dropped, and makes no resync.
#[test]
fn past_the_bound_typing_is_dropped_without_a_resync() {
    let (mut backend, handover) = rig();
    let typing = Event::Pushed(Push::TypingStarted(Typing {
        channel: Id::from_u128(0xc1),
        person: Id::from_u128(0xa1),
        expires_in: Duration::from_secs(6),
    }));
    handover.put(from(typing.clone()));
    assert_eq!(backend.poll(NOW), std::slice::from_ref(&typing));

    let mut expected = fill(&handover);
    handover.put(from(typing));
    handover.put(from(answered(1)));
    expected.push(answered(1));
    assert_eq!(
        backend.poll(NOW),
        expected,
        "nothing else left out: no resync"
    );
}

#[test]
fn quitting_waits_for_the_answers_until_they_are_handed_over() {
    use std::task::{Context, Poll, Waker};

    let (backend, handover) = rig();
    let mut waiting = backend.answered(&[3, 4]).unwrap();
    let mut cx = Context::from_waker(Waker::noop());
    assert!(waiting.as_mut().poll(&mut cx).is_pending());
    handover.put(from(answered(3)));
    handover.put(from(pushed(1)));
    assert!(
        waiting.as_mut().poll(&mut cx).is_pending(),
        "4 isn't answered"
    );
    handover.put(from(answered(4)));
    assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Ready(()));
}
