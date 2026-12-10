//! Sleep, wake and a new network (C5.2), scripted: each change goes to
//! the backend (the connection does its part: `client/protocol`'s
//! lifecycle tests); asleep, the engine times nothing and the status is
//! quiet; waking polls, and a quick return is silent unless the connection
//! was already down; Retry wakes it.

use kizuna_client_core::backend::ErrorCode;
use kizuna_client_engine::{Effect, Intent, Outcome, Topic};

use crate::retry::{api, asked, invites_again};
use crate::support::*;

const ONE_HOUR: u64 = 3_600_000;

/// Hands the engine `change` at `now` and polls.
fn life(e: &mut Engine, change: Lifecycle, now: u64) -> Outcome {
    let outcome = e.handle(Intent::Lifecycle(change), at(now));
    e.poll(at(now));
    outcome
}

/// What screen readers were told in `update`.
fn said(update: &Update) -> Vec<String> {
    update
        .effects
        .iter()
        .filter_map(|f| match f {
            Effect::Announce { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn each_change_goes_to_the_backend_once() {
    let (mut e, script) = signed_in();
    assert_eq!(life(&mut e, Lifecycle::Suspend, 1), Outcome::Done);
    assert!(e.is_suspended());
    // Asleep already, or nothing to check while asleep: not passed on.
    assert_eq!(life(&mut e, Lifecycle::Suspend, 2), Outcome::Unchanged);
    assert_eq!(
        life(&mut e, Lifecycle::NetworkChanged, 3),
        Outcome::Unchanged
    );
    assert_eq!(life(&mut e, Lifecycle::Resume, 4), Outcome::Done);
    assert!(!e.is_suspended());
    assert_eq!(life(&mut e, Lifecycle::NetworkChanged, 5), Outcome::Done);
    // Awake already: the connection checks itself.
    assert_eq!(life(&mut e, Lifecycle::Resume, 6), Outcome::Done);
    assert_eq!(
        script.0.borrow().lifecycle,
        [
            Lifecycle::Suspend,
            Lifecycle::Resume,
            Lifecycle::NetworkChanged,
            Lifecycle::Resume,
        ]
    );
    assert!(script.take_sent().is_empty(), "no command");
}

/// A command the retry policy sends again later, and a backend wake:
/// asleep, the engine asks to be woken for neither; waking polls, and
/// what came due meanwhile goes then.
#[test]
fn asleep_nothing_is_timed_and_waking_polls() {
    let (mut e, script) = asked();
    script.set_wake(Some(at(500)));
    script.say(Event::Reply(1, Err(api(ErrorCode::Unavailable))));
    assert!(e.poll(at(10)).next_wake.is_some());

    assert_eq!(life(&mut e, Lifecycle::Suspend, 20), Outcome::Done);
    assert_eq!(e.next_wake(), None, "nothing timed while asleep");
    assert_eq!(e.poll(at(20)).next_wake, None);
    assert!(script.take_sent().is_empty());

    life(&mut e, Lifecycle::Resume, 20 + ONE_HOUR);
    assert_eq!(script.take_sent(), invites_again(), "due while asleep");
    assert!(e.next_wake().is_some());
}

/// Asleep is quiet (no words, no banner, not "down"), and a connection
/// back soon after waking says nothing either.
#[test]
fn asleep_is_quiet_and_a_quick_return_is_silent() {
    let (mut e, script) = signed_in();
    life(&mut e, Lifecycle::Suspend, 1);
    script.say(Event::Status(Status::Suspended));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Connection]);
    assert!(said(&update).is_empty(), "{update:?}");
    assert!(!e.was_down());

    life(&mut e, Lifecycle::Resume, 10);
    script.say(Event::Status(Status::Connecting));
    script.say(Event::Welcome(welcome(true)));
    script.say(Event::Status(connected()));
    let update = e.poll(at(11));
    assert!(said(&update).is_empty(), "{update:?}");
    assert!(e.status().is_connected());
}

/// Down before sleeping: still down asleep, and its return is announced
/// as any.
#[test]
fn a_drop_before_sleeping_is_announced_when_back() {
    let (mut e, script) = signed_in();
    script.say(Event::Status(Status::Reconnecting {
        attempt: 1,
        retry_at: at(500),
    }));
    e.poll(at(1));
    life(&mut e, Lifecycle::Suspend, 2);
    script.say(Event::Status(Status::Suspended));
    e.poll(at(2));
    assert!(e.was_down());

    life(&mut e, Lifecycle::Resume, 3);
    script.say(Event::Status(Status::Connecting));
    script.say(Event::Status(connected()));
    assert_eq!(said(&e.poll(at(4))), ["Connected again."]);
}

/// Retry while asleep: the person is there, so the app is awake.
#[test]
fn retry_wakes_it() {
    let (mut e, script) = signed_in();
    life(&mut e, Lifecycle::Suspend, 1);
    e.handle(Intent::RetryNow, at(2));
    assert!(!e.is_suspended());
    assert_eq!(script.0.borrow().retries, 1);
    script.set_wake(Some(at(500)));
    assert_eq!(e.next_wake(), Some(at(500)));
}
