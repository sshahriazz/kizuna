//! The retry policy's conformance (C17): for each way a command can fail,
//! what the engine does (sends it again by itself or not, after what
//! wait) and what views see meanwhile, on the scripted backend and the
//! fake clock. The table itself is `kizuna_client_engine::retry`'s.

use kizuna_client_core::backend::{
    ApiError, BackendError, ErrorCode, Refusal, Reply, ServerCode, WorkspaceId,
};
use kizuna_client_engine::retry::{self, HOLD_MAX, RETRIES, Shown};
use kizuna_client_engine::{Intent, Notice, Outcome, Topic};

use crate::support::commands;
use crate::support::*;

pub fn team() -> WorkspaceId {
    id("team")
}

pub fn api(code: impl Into<ServerCode>) -> BackendError {
    ApiError::new(code, "no").with_error_id("e1").into()
}

/// Signed in, one dialog's command (`directory.fetch_invites`) sent as
/// command 1 at 0 ms, and the wire read.
pub fn asked() -> (Engine, Script) {
    let (mut e, script) = signed_in();
    assert_eq!(
        e.handle(Intent::FetchInvites { workspace: team() }, at(0)),
        Outcome::Sent(1)
    );
    e.poll(at(0));
    script.take_sent();
    (e, script)
}

pub fn invites_again() -> Vec<(CommandId, Command)> {
    vec![(1, commands::invites(team()))]
}

/// Every failure the policy doesn't retry is the answer at once: one
/// reply, nothing sent again, nothing to wake for; and each shows as its
/// row says.
#[test]
fn failures_never_retried_are_the_answer_at_once() {
    let rows: Vec<(BackendError, Shown)> = vec![
        (api(ErrorCode::Unauthenticated), Shown::SignIn),
        (api(ErrorCode::Forbidden), Shown::NotAllowed),
        (api(ErrorCode::NotFound), Shown::NotFound),
        (api(ErrorCode::Invalid), Shown::Invalid),
        (api(ErrorCode::Conflict), Shown::Conflict),
        // A newer server's code, and none.
        (api(ServerCode::from_wire(42)), Shown::TryAgain),
        (api(ServerCode::from_wire(0)), Shown::TryAgain),
        (Refusal::NotConnected.into(), Shown::TryAgain),
        (Refusal::NotResent.into(), Shown::TryAgain),
        (BackendError::NotUnderstood, Shown::TryAgain),
    ];
    for (error, shown) in rows {
        let (mut e, script) = asked();
        script.say(Event::Reply(1, Err(error.clone())));
        let update = e.poll(at(10));
        assert_eq!(update.topics, [Topic::Outbox], "{error:?}");
        assert_eq!(update.notices, [Notice::Replied(1, Err(error.clone()))]);
        assert_eq!(update.next_wake, None, "{error:?}");
        assert_eq!(e.unanswered(), 0);
        e.poll(at(60_000));
        assert!(script.take_sent().is_empty(), "never again: {error:?}");
        assert_eq!(retry::policy(&error).shown, shown, "{error:?}");
    }
}

/// `UNAVAILABLE` and `INTERNAL`: held (unanswered, nothing shows), sent
/// again under its id after 1 s, 2 s and 4 s; the fourth failure is the
/// answer.
#[test]
fn unavailable_and_internal_go_again_backing_off_then_are_the_answer() {
    for code in [ErrorCode::Unavailable, ErrorCode::Internal] {
        backs_off_then_answers(&api(code));
        assert_eq!(retry::policy(&api(code)).shown, Shown::TryAgain);
    }
}

fn backs_off_then_answers(down: &BackendError) {
    let (mut e, script) = asked();
    let mut now = 0;
    for wait in [1_000, 2_000, 4_000] {
        script.say(Event::Reply(1, Err(down.clone())));
        let update = e.poll(at(now));
        assert!(update.topics.is_empty() && update.notices.is_empty());
        assert_eq!(update.next_wake, Some(at(now + wait)));
        assert_eq!(e.unanswered(), 1, "still on its way");
        // Not before its time.
        e.poll(at(now + wait - 1));
        assert!(script.take_sent().is_empty());
        now += wait;
        e.poll(at(now));
        assert_eq!(script.take_sent(), invites_again(), "the same id");
    }
    script.say(Event::Reply(1, Err(down.clone())));
    let update = e.poll(at(now));
    assert_eq!(update.topics, [Topic::Outbox]);
    assert_eq!(update.notices, [Notice::Replied(1, Err(down.clone()))]);
    assert_eq!((update.next_wake, e.unanswered()), (None, 0));
    assert_eq!(RETRIES, 3);
}

/// `UNAVAILABLE` with a wait the server named: that wait, but never less
/// than the backoff's first.
#[test]
fn unavailable_believes_the_server_s_wait() {
    for (named, wait) in [(1_500, 1_500), (1, 1_000)] {
        let (mut e, script) = asked();
        let down: BackendError = ApiError::new(ErrorCode::Unavailable, "restarting")
            .with_retry_after(Duration::from_millis(named))
            .into();
        script.say(Event::Reply(1, Err(down)));
        assert_eq!(e.poll(at(10)).next_wake, Some(at(10 + wait)), "{named}");
        e.poll(at(10 + wait - 1));
        assert!(script.take_sent().is_empty());
        e.poll(at(10 + wait));
        assert_eq!(script.take_sent(), invites_again());
    }
}

/// A retry that lands is the one answer: the reply, once.
#[test]
fn a_retry_that_lands_is_answered_once() {
    let (mut e, script) = asked();
    script.say(Event::Reply(1, Err(api(ErrorCode::Unavailable))));
    e.poll(at(10));
    e.poll(at(1_010));
    let reply = Ok(Reply::Pong);
    script.say(Event::Reply(1, reply.clone()));
    let update = e.poll(at(1_020));
    assert_eq!(update.topics, [Topic::Outbox]);
    assert_eq!(update.notices, [Notice::Replied(1, reply)]);
    assert_eq!(e.unanswered(), 0);
}

/// `RATE_LIMITED` for a fetch: it waits quietly (no "Slow down": that is
/// your sends') and goes again when the server's wait is over.
#[test]
fn a_fetch_refused_for_going_too_fast_waits_quietly_and_goes_again() {
    let (mut e, script) = asked();
    let slow: BackendError = ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(Duration::from_millis(1_200))
        .into();
    script.say(Event::Reply(1, Err(slow)));
    let update = e.poll(at(100));
    assert!(update.topics.is_empty() && update.effects.is_empty());
    assert!(update.notices.is_empty(), "not answered yet");
    assert_eq!(update.next_wake, Some(at(1_300)));
    assert_eq!(e.slow_down(at(100)), None);
    e.poll(at(1_300));
    assert_eq!(script.take_sent(), invites_again());
}

/// A wait running past the policy's hold is the answer at once: the
/// person decides.
#[test]
fn a_wait_too_long_is_the_answer_at_once() {
    let (mut e, script) = asked();
    let slow: BackendError = ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(HOLD_MAX + Duration::from_millis(1))
        .into();
    script.say(Event::Reply(1, Err(slow.clone())));
    let update = e.poll(at(0));
    assert_eq!(update.topics, [Topic::Outbox]);
    assert_eq!(update.notices, [Notice::Replied(1, Err(slow))]);
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty());
}

/// How the reader sees a held failure: nowhere. A channel fetch held for
/// a retry shows loading, not an error; its last failure shows.
#[test]
fn a_held_failure_shows_nowhere_until_it_is_the_answer() {
    let (mut e, script) = signed_in();
    e.handle(Intent::FetchChannels { workspace: team() }, at(0));
    e.poll(at(0));
    let down = api(ErrorCode::Unavailable);
    let mut now = 0;
    for wait in [1_000, 2_000, 4_000] {
        script.say(Event::Reply(1, Err(down.clone())));
        assert!(e.poll(at(now)).topics.is_empty());
        assert_eq!(e.channels().error(team()), None);
        assert!(e.channels().fetching(team()));
        now += wait;
        e.poll(at(now));
    }
    script.say(Event::Reply(1, Err(down)));
    assert_eq!(
        e.poll(at(now)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    assert_eq!(e.channels().error(team()), Some("no"));
}

/// Signing out: nothing goes again for the person; what was held is
/// answered now with its last failure, and what is on its way is answered
/// as it comes, without retries.
#[test]
fn signing_out_answers_what_was_held_and_retries_nothing_more() {
    let (mut e, script) = asked();
    let down = api(ErrorCode::Unavailable);
    script.say(Event::Reply(1, Err(down.clone())));
    e.poll(at(10));
    assert_eq!(
        e.handle(Intent::FetchInvites { workspace: team() }, at(20)),
        Outcome::Sent(2)
    );
    e.poll(at(20));
    script.take_sent();

    assert_eq!(e.handle(Intent::SignOut, at(30)), Outcome::Done);
    let update = e.poll(at(30));
    assert!(update.topics.contains(&Topic::Outbox));
    assert_eq!(update.notices, [Notice::Replied(1, Err(down.clone()))]);
    assert_eq!(e.unanswered(), 1, "2 is still on its way");
    // 2 fails the way a retry would follow: answered, not held.
    script.say(Event::Reply(2, Err(down.clone())));
    let update = e.poll(at(40));
    assert_eq!(update.notices, [Notice::Replied(2, Err(down))]);
    assert_eq!(update.next_wake, None);
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty(), "nothing went again");
}

/// The same with someone signing in (a session changed under the held
/// command), and with the server ending the session: what was held is
/// answered now, and nothing goes again.
#[test]
fn signing_in_or_being_signed_out_answers_what_was_held() {
    for ending in ["signed in", "signed out by the server"] {
        let (mut e, script) = asked();
        let down = api(ErrorCode::Unavailable);
        script.say(Event::Reply(1, Err(down.clone())));
        e.poll(at(10));
        if ending == "signed in" {
            assert_eq!(
                e.handle(Intent::SignedIn { account: account() }, at(20)),
                Outcome::Done
            );
        } else {
            script.say(Event::SignedOut(
                kizuna_client_core::backend::SignedOutReason::Revoked,
            ));
        }
        let update = e.poll(at(20));
        assert!(
            update
                .notices
                .contains(&Notice::Replied(1, Err(down.clone()))),
            "{ending}"
        );
        assert_eq!(update.next_wake, None, "{ending}");
        e.poll(at(60_000));
        assert!(
            !script.take_sent().iter().any(|(id, _)| *id == 1),
            "never again: {ending}"
        );
    }
}

/// A retry falling due while offline goes to the backend all the same:
/// it waits queued for the connection (the outbox says so), goes out on
/// connecting, and is answered once.
#[test]
fn a_retry_due_while_offline_waits_queued_and_is_answered_once() {
    let (mut e, script) = asked();
    script.say(Event::Reply(1, Err(api(ErrorCode::Unavailable))));
    e.poll(at(10));
    script.say(Event::Status(Status::Offline));
    e.poll(at(20));
    e.poll(at(1_010));
    assert_eq!(script.take_sent(), invites_again(), "the same id");
    script.say(Event::Queued(1));
    let update = e.poll(at(1_020));
    assert_eq!(update.topics, [Topic::Outbox]);
    assert!(update.notices.is_empty());
    assert_eq!((e.waiting(), e.unanswered()), (1, 1));
    script.say(Event::Status(connected()));
    e.poll(at(2_000));
    assert_eq!((e.waiting(), e.unanswered()), (0, 1), "on its way");
    script.say(Event::Reply(1, Ok(Reply::Pong)));
    let update = e.poll(at(2_010));
    assert_eq!(update.notices, [Notice::Replied(1, Ok(Reply::Pong))]);
    assert_eq!((e.unanswered(), update.next_wake), (0, None));
}
