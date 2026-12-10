//! Sessions kept for a resume (O1): the replay's end comes once the
//! pushes kept for it are delivered, whatever comes live meanwhile.

use crate::backend::{Lifecycle, Push};

use super::*;

/// The newest seq a pushed head names, if `event` is one.
fn head(event: &Event) -> Option<u64> {
    match event {
        Event::Pushed(Push::ChannelHeadAdvanced(h)) => Some(h.last_message_seq),
        _ => None,
    }
}

#[test]
fn the_replays_end_follows_the_pushes_kept_for_it() {
    let mut b = MockBackend::connected().with_session();
    let general = general(&mut b);
    let t = Moment::ZERO + ms(100);

    // A send under high latency: its head (seq 1) is due 1.5 s later.
    // The computer sleeps a moment after: the head is kept for a resume.
    b.simulate(Simulation::Network(Network::HighLatency), t);
    b.send(say(general, "kept"), t);
    b.lifecycle(Lifecycle::Suspend, t + ms(1));
    b.simulate(Simulation::Network(Network::Normal), t + ms(2));
    b.lifecycle(Lifecycle::Resume, t + ms(2));
    b.poll(t + ms(2));

    // Resumed, but the kept head isn't due yet: no end.
    let up = t + ms(2) + CONNECT;
    let welcomed = b.poll(up);
    assert!(
        welcomed.iter().any(|e| matches!(e, Event::Welcome(_))),
        "{welcomed:?}"
    );
    assert!(!welcomed.contains(&Event::Replayed), "{welcomed:?}");

    // A live head (seq 2), due sooner than the kept one: still no end.
    b.send(say(general, "live"), up);
    let live = b.poll(up + BASE_RTT);
    assert_eq!(live.iter().filter_map(head).collect::<Vec<_>>(), [2]);
    assert!(!live.contains(&Event::Replayed), "{live:?}");

    // The kept head, then the end, once.
    let kept = b.poll(t + HIGH_LATENCY);
    let end = kept.iter().position(|e| *e == Event::Replayed);
    let replayed = kept.iter().position(|e| head(e) == Some(1));
    assert!(
        replayed.is_some() && end == replayed.map(|at| at + 1),
        "{kept:?}"
    );
    b.send(Command::Ping, t + HIGH_LATENCY);
    let after = b.poll(t + HIGH_LATENCY + BASE_RTT);
    assert!(!after.contains(&Event::Replayed), "once: {after:?}");
}

/// Nothing kept: the end comes with the welcome's poll.
#[test]
fn a_resume_with_nothing_kept_ends_at_once() {
    let mut b = MockBackend::connected().with_session();
    let t = Moment::ZERO;
    b.lifecycle(Lifecycle::Suspend, t);
    b.lifecycle(Lifecycle::Resume, t);
    let events = b.poll(t + CONNECT);
    let welcome = events.iter().position(|e| matches!(e, Event::Welcome(_)));
    let end = events.iter().position(|e| *e == Event::Replayed);
    assert!(welcome.is_some() && welcome < end, "{events:?}");
}
