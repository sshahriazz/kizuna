//! Going too fast, and your messages' order (C17 review): what the
//! server refused for going too fast goes again oldest first, one at a
//! time, and only for so long; sends written meanwhile wait behind it;
//! "Slow down" is said once per episode; later sends to a channel wait
//! behind an earlier one that failed there.

use kizuna_client_core::backend::{
    ApiError, BackendError, ErrorCode, MessagingReply, Reply, SearchQuery, WorkspaceId,
};
use kizuna_client_engine::retry::{self, HOLD_MAX, Shown};
use kizuna_client_engine::{Effect, Intent, MessagingIntent, Notice, Outcome, Topic};
use kizuna_client_store::{Delivery, LocalId};

use super::retry::api;
use crate::support::commands;
use crate::support::*;

/// Refused for going too fast, the server naming `ms` to wait.
fn limited(ms: u64) -> BackendError {
    ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(Duration::from_millis(ms))
        .into()
}

/// How many times screen readers heard "Slow down" in `update`.
fn slow_downs(update: &Update) -> usize {
    update
        .effects
        .iter()
        .filter(|e| matches!(e, Effect::Announce { text, .. } if text.starts_with("Slow down")))
        .count()
}

fn write(e: &mut Engine, channel: &str, text: &str, ms: u64) -> LocalId {
    let Outcome::Posted(local) = e.handle(
        Intent::SendMessage {
            workspace: id("team"),
            channel: ch(channel),
            text: text.into(),
            written_at_ms: 42,
        },
        at(ms),
    ) else {
        panic!("posted")
    };
    local
}

fn sent(seq: u64) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(MessagingReply::MessageSent {
        id: id(&format!("m{seq}")),
        seq,
        created_at_ms: 50,
        channel: ch("general"),
        next_post_at_ms: None,
    }))
}

fn delivery(e: &Engine, local: LocalId) -> Option<Delivery> {
    e.messages()
        .outgoing_message(local)
        .map(|o| o.delivery.clone())
}

/// A send refused again and again, each time with a wait it believes:
/// it goes again until the next try would come more than [`HOLD_MAX`]
/// after the first refusal, then the refusal is the answer. "Slow down"
/// was said once; the retries refused only moved the countdown.
#[test]
fn going_too_fast_runs_out_after_the_hold() {
    let (mut e, script) = signed_in();
    write(&mut e, "general", "one", 0);
    e.poll(at(0));
    script.take_sent();
    let again = || vec![(1, commands::send_message(ch("general"), "one"))];
    let slow = limited(10_000);
    script.say(Event::Reply(1, Err(slow.clone())));
    let mut said = slow_downs(&e.poll(at(0)));
    for now in [10_000, 20_000] {
        e.poll(at(now));
        assert_eq!(script.take_sent(), again());
        script.say(Event::Reply(1, Err(slow.clone())));
        let update = e.poll(at(now));
        assert!(update.notices.is_empty(), "held at {now}");
        assert_eq!(update.next_wake, Some(at(now + 10_000)));
        said += slow_downs(&update);
    }
    e.poll(at(30_000));
    assert_eq!(script.take_sent(), again());
    script.say(Event::Reply(1, Err(slow.clone())));
    let update = e.poll(at(30_000));
    said += slow_downs(&update);
    assert_eq!(update.notices, [Notice::Replied(1, Err(slow.clone()))]);
    assert_eq!(retry::policy(&slow).shown, Shown::SlowDown);
    assert_eq!(said, 1, "said once");
    assert_eq!(HOLD_MAX, Duration::from_secs(30));
}

/// Three fetches refused under one limit go again oldest first, each
/// once the one before is answered, quietly ("Slow down" is your
/// sends').
#[test]
fn many_held_under_one_limit_land_in_order_one_at_a_time() {
    let (mut e, script) = signed_in();
    let places: Vec<WorkspaceId> = ["a", "b", "c"].into_iter().map(id).collect();
    for (n, workspace) in (1..).zip(&places) {
        assert_eq!(
            e.handle(
                Intent::FetchInvites {
                    workspace: *workspace
                },
                at(0)
            ),
            Outcome::Sent(n)
        );
    }
    e.poll(at(0));
    script.take_sent();
    for n in 1..=3 {
        script.say(Event::Reply(n, Err(limited(1_000))));
    }
    let update = e.poll(at(5));
    assert_eq!(slow_downs(&update), 0);
    assert_eq!(e.slow_down(at(5)), None);
    assert!(update.notices.is_empty());
    assert_eq!(update.next_wake, Some(at(1_005)));

    let mut now = 1_005;
    for (n, workspace) in (1..).zip(&places) {
        let update = e.poll(at(now));
        assert_eq!(
            script.take_sent(),
            [(n, commands::invites(*workspace))],
            "only {n}, then nothing until it is answered"
        );
        assert_eq!(update.next_wake, None, "its answer wakes the next");
        script.say(Event::Reply(n, Ok(Reply::Pong)));
        now += 10;
        let update = e.poll(at(now));
        assert!(
            update
                .notices
                .contains(&Notice::Replied(n, Ok(Reply::Pong)))
        );
        assert_eq!(slow_downs(&update), 0);
    }
    assert!(script.take_sent().is_empty());
    assert_eq!(e.unanswered(), 0);
}

/// Sends written while "Slow down" is on aren't sent to be refused: they
/// wait (on their way, as *sending*) behind what was refused, and go in
/// the order written, one at a time.
#[test]
fn sends_written_while_slowed_wait_behind_what_was_refused() {
    let (mut e, script) = signed_in();
    let one = write(&mut e, "general", "one", 0);
    e.poll(at(0));
    script.take_sent();
    script.say(Event::Reply(1, Err(limited(1_000))));
    e.poll(at(10));
    let two = write(&mut e, "random", "two", 20);
    let three = write(&mut e, "general", "three", 30);
    assert!(e.poll(at(30)).topics.contains(&Topic::Outbox));
    assert!(script.take_sent().is_empty(), "never sent to be refused");
    // Unsent work all the same: counted.
    assert_eq!((e.unanswered(), e.waiting()), (3, 2));
    for local in [one, two, three] {
        assert_eq!(delivery(&e, local), Some(Delivery::Sending));
    }

    e.poll(at(1_010));
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "one"))]
    );
    script.say(Event::Reply(1, sent(1)));
    e.poll(at(1_020));
    assert_eq!(
        script.take_sent(),
        [(2, commands::send_message(ch("random"), "two"))]
    );
    script.say(Event::Reply(2, sent(1)));
    e.poll(at(1_030));
    assert_eq!(
        script.take_sent(),
        [(3, commands::send_message(ch("general"), "three"))]
    );
    script.say(Event::Reply(3, sent(2)));
    let update = e.poll(at(1_040));
    assert_eq!(update.next_wake, None);
    assert_eq!(e.unanswered(), 0);
    assert_eq!(e.messages().outgoing(ch("general")).count(), 0);
}

/// A send that failed and waits to go again holds later sends to its
/// channel behind it (they go in the order written); other channels'
/// sends go at once.
#[test]
fn two_sends_to_one_channel_stay_in_order() {
    let (mut e, script) = signed_in();
    write(&mut e, "general", "one", 0);
    e.poll(at(0));
    script.take_sent();
    script.say(Event::Reply(1, Err(api(ErrorCode::Unavailable))));
    e.poll(at(10));
    write(&mut e, "general", "two", 20);
    write(&mut e, "random", "elsewhere", 20);
    e.poll(at(20));
    assert_eq!(
        script.take_sent(),
        [(2, commands::send_message(ch("random"), "elsewhere"))]
    );
    let texts: Vec<String> = e
        .messages()
        .outgoing(ch("general"))
        .map(|o| o.body.text().to_owned())
        .collect();
    assert_eq!(texts, ["one", "two"], "shown in the order written");

    e.poll(at(1_010));
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "one"))],
        "two still waits: one is on its way again"
    );
    script.say(Event::Reply(1, sent(1)));
    e.poll(at(1_020));
    assert_eq!(
        script.take_sent(),
        [(3, commands::send_message(ch("general"), "two"))]
    );
}

/// Sends waiting their turn are waiting messages: coming back online says
/// so.
#[test]
fn sends_waiting_their_turn_are_counted_when_back_online() {
    let (mut e, script) = signed_in();
    write(&mut e, "general", "one", 0);
    e.poll(at(0));
    script.say(Event::Reply(1, Err(limited(1_000))));
    e.poll(at(10));
    write(&mut e, "general", "two", 20);
    e.poll(at(20));
    script.say(Event::Status(Status::Offline));
    e.poll(at(30));
    script.say(Event::Status(connected()));
    let update = e.poll(at(40));
    assert!(update.effects.contains(&Effect::Announce {
        text: "Connected again. Sending 1 waiting message.".into(),
        urgent: false,
        connection: true,
    }));
}

/// Retry by hand while "Slow down" is on waits its turn like a new send,
/// then goes under its first id.
#[test]
fn retry_by_hand_while_slowed_waits_behind_what_was_refused() {
    let (mut e, script) = signed_in();
    let one = write(&mut e, "general", "one", 0);
    e.poll(at(0));
    script.say(Event::Reply(1, Err(api(ErrorCode::Invalid))));
    e.poll(at(5));
    assert!(matches!(delivery(&e, one), Some(Delivery::Failed(_))));
    write(&mut e, "random", "two", 10);
    e.poll(at(10));
    script.take_sent();
    script.say(Event::Reply(2, Err(limited(1_000))));
    e.poll(at(15));

    assert_eq!(
        e.handle(Intent::RetryMessage { local: one }, at(20)),
        Outcome::Done
    );
    e.poll(at(20));
    assert!(script.take_sent().is_empty(), "not sent to be refused");
    assert_eq!(delivery(&e, one), Some(Delivery::Sending));
    assert_eq!(e.unanswered(), 2);

    e.poll(at(1_015));
    assert_eq!(
        script.take_sent(),
        [(2, commands::send_message(ch("random"), "two"))]
    );
    script.say(Event::Reply(2, sent(1)));
    e.poll(at(1_025));
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "one"))],
        "under its first id"
    );
    assert_eq!(e.unanswered(), 1);
}

/// The server limits fetches apart from sends: fetches refused for going
/// too fast after a reconnect wait quietly in their own queue, and a
/// send written meanwhile goes at once, with no "Slow down".
#[test]
fn fetches_refused_after_a_reconnect_neither_delay_a_send_nor_say_slow_down() {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(0));
    let fetches: Vec<CommandId> = script.take_sent().into_iter().map(|(id, _)| id).collect();
    assert!(fetches.len() >= 2, "{fetches:?}");
    for id in &fetches {
        script.say(Event::Reply(*id, Err(limited(2_000))));
    }
    let update = e.poll(at(10));
    assert_eq!(slow_downs(&update), 0);
    assert!(!update.topics.contains(&Topic::SlowDown));
    assert_eq!(e.slow_down(at(10)), None);

    write(&mut e, "general", "hi", 20);
    e.poll(at(20));
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert_eq!(
        sent,
        [commands::send_message(ch("general"), "hi")],
        "the send goes at once"
    );

    // The fetches go again at their wait, one at a time.
    e.poll(at(2_010));
    let again: Vec<CommandId> = script.take_sent().into_iter().map(|(id, _)| id).collect();
    assert_eq!(again, fetches[..1]);
}

/// A message search replaced by a newer one leaves the queue: refused for
/// going too fast, it isn't sent again, whenever the refusal came.
#[test]
fn a_replaced_search_does_not_go_again() {
    let (mut e, script) = signed_in();
    let search = |e: &mut Engine, words: &str, ms: u64| {
        let query = SearchQuery {
            query: words.into(),
            ..SearchQuery::default()
        };
        let intent = Intent::Messaging(MessagingIntent::Search { query });
        let Outcome::Sent(id) = e.handle(intent, at(ms)) else {
            panic!("sent")
        };
        e.poll(at(ms));
        id
    };
    // Refused, then replaced while it waits.
    let first = search(&mut e, "r", 0);
    script.say(Event::Reply(first, Err(limited(1_000))));
    e.poll(at(1));
    let second = search(&mut e, "ra", 2);
    // Replaced while on its way, then refused.
    let third = search(&mut e, "rail", 3);
    script.say(Event::Reply(second, Err(limited(1_000))));
    script.say(Event::Reply(third, Err(limited(1_000))));
    e.poll(at(4));
    script.take_sent();
    e.poll(at(1_100));
    let again: Vec<CommandId> = script.take_sent().into_iter().map(|(id, _)| id).collect();
    assert_eq!(again, [third], "only the newest goes again");
}
