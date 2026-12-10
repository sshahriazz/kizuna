//! The connection's bounds (C11): at most [`MAX_UNANSWERED`] commands wait
//! or are on their way, one more is refused cleanly, and a long outbox
//! costs no more per send than a short one.

use std::time::Instant;

use kizuna_client_core::backend::Refusal;

use super::*;
use crate::connection::MAX_UNANSWERED;

/// The answer to a command refused here: nothing went.
fn refused(id: u64) -> Vec<Event> {
    vec![Event::Reply(id, Err(Refusal::NotConnected.into()))]
}

#[test]
fn at_most_max_unanswered_wait_and_one_more_is_refused() {
    let mut rig = Rig::new();
    let max = u64::try_from(MAX_UNANSWERED).unwrap();
    for id in 1..=max {
        assert_eq!(events(&rig.send(id, Command::Ping)), [Event::Queued(id)]);
    }
    // Full: one more is answered at once, never queued.
    assert_eq!(events(&rig.send(max + 1, Command::Ping)), refused(max + 1));
    // One already waiting is still left to its first answer, not refused.
    assert!(rig.send(1, Command::Ping).is_empty());

    // Connected: every one waiting goes, once, in id order; the refused
    // one never does.
    assert_eq!(ids(&rig.admit()), (1..=max).collect::<Vec<_>>());

    // On their way and unanswered, they still count: full.
    let out = rig.send(max + 2, Command::Ping);
    assert_eq!(events(&out), refused(max + 2));
    assert!(written(&out).is_empty(), "nothing went");
    // Retry of an answered command counts the same.
    rig.conn.resend(max + 1, Command::Ping);
    assert_eq!(events(&rig.take()), refused(max + 1));

    // One answered makes room for one.
    assert_eq!(
        events(&rig.say(ok(1))),
        [Event::Reply(
            1,
            Ok(kizuna_client_core::backend::Reply::Pong)
        )]
    );
    assert_eq!(ids(&rig.send(max + 3, Command::Ping)), [max + 3]);
    assert_eq!(events(&rig.send(max + 4, Command::Ping)), refused(max + 4));

    // Dropped with all of them unanswered: they wait again (none lost,
    // none refused), and go again on the next connection.
    rig.lose();
    rig.wake();
    let mut again = (2..=max).collect::<Vec<_>>();
    again.push(max + 3);
    assert_eq!(ids(&rig.admit()), again);
}

/// C9 review: "already waiting?" scanned the whole outbox on every send,
/// so filling it took quadratic time. It is a lookup now. 100,000
/// commands queue (each sent twice, the second left to the first) in a
/// fraction of a second; a scan per send would compare 10¹⁰ entries, a
/// minute or more in a test build.
#[test]
fn queuing_stays_linear_however_long_the_outbox() {
    const N: u64 = 100_000;
    let mut rig = Rig::new();
    rig.conn.set_max_unanswered(usize::MAX);
    let started = Instant::now();
    let mut queued = 0;
    for id in 1..=N {
        rig.conn.send(id, Command::Ping);
        rig.conn.send(id, Command::Ping);
        while let Some(output) = rig.conn.poll_output() {
            assert_eq!(output, Output::Event(Box::new(Event::Queued(id))));
            queued += 1;
        }
    }
    let took = started.elapsed();
    assert_eq!(queued, N, "each queued once");
    assert!(
        took < Duration::from_secs(5),
        "{N} commands took {took:?} to queue"
    );

    // Welcomed, each goes once, in id order.
    rig.up();
    rig.conn
        .received(rig.socket, &encode(&frame(welcome(HB))), rig.now);
    let mut next = 1;
    while let Some(output) = rig.conn.poll_output() {
        if let Output::Write(_, bytes) = output
            && let Some(Body::Command(command)) = decode(&bytes).unwrap().body
        {
            assert_eq!(command.req_id, next);
            next += 1;
        }
    }
    assert_eq!(next, N + 1, "all of them went");
}
