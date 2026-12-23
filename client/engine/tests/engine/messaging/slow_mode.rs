//! Slow mode is the channel's (10.4): the server paces each channel apart,
//! so its countdown holds your sends to that channel only. A refusal as
//! too soon there waits that channel's wait, however long, and never
//! starts "Slow down" (which stays for going too fast everywhere).

use kizuna_client_core::backend::messaging::limits;
use kizuna_client_core::backend::{ApiError, ErrorCode, MessagingReply, Reply};
use kizuna_client_engine::{Intent, Outcome, Topic};
use kizuna_client_store::Delivery;

use crate::support::commands::send_message;
use crate::support::*;

fn send(e: &mut Engine, channel: &str, text: &str, ms: u64) -> kizuna_client_store::LocalId {
    let sent = e.handle(
        Intent::SendMessage {
            workspace: id("team"),
            channel: ch(channel),
            text: text.into(),
            written_at_ms: 42,
        },
        at(ms),
    );
    let Outcome::Posted(local) = sent else {
        panic!("posted, got {sent:?}")
    };
    local
}

/// Sent to `channel`: its answer, the next post allowed at `next_ms`.
fn sent(channel: &str, seq: u64, next_ms: Option<i64>) -> Event {
    Event::Reply(
        seq,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id(&format!("{channel}-{seq}")),
            seq,
            created_at_ms: 1_000,
            channel: ch(channel),
            next_post_at_ms: next_ms,
        })),
    )
}

#[test]
fn a_slow_mode_refusal_holds_only_its_channel_and_its_send_goes_when_the_wait_ends() {
    let (mut e, script) = signed_in();
    let first = send(&mut e, "a", "hi", 1);
    e.poll(at(1));
    assert_eq!(script.take_sent(), [(1, send_message(ch("a"), "hi"))]);

    // Too soon in #a (another device posted there): a minute, longer than
    // any other hold.
    let mut slowed = ApiError::new(ErrorCode::RateLimited, limits::SLOWED);
    slowed.retry_after = Some(Duration::from_secs(60));
    script.say(Event::Reply(1, Err(slowed.into())));
    let update = e.poll(at(2));
    assert!(update.effects.is_empty(), "no \"Slow down\": {update:?}");
    assert!(!update.topics.contains(&Topic::SlowDown));
    assert_eq!(e.slow_down(at(2)), None);
    assert_eq!(
        e.messages().slow_mode_remaining(ch("a"), at(2)),
        Some(Duration::from_secs(60)),
        "#a's countdown"
    );
    assert_eq!(
        e.messages().outgoing_message(first).map(|o| &o.delivery),
        Some(&Delivery::Sending),
        "still on its way"
    );
    assert_eq!(update.next_wake, Some(at(60_002)));

    // #b isn't slowed: its send goes at once.
    send(&mut e, "b", "yo", 3);
    assert_eq!(script.take_sent(), [(2, send_message(ch("b"), "yo"))]);
    // #a's next waits behind the held one, never sent to be refused.
    let second = send(&mut e, "a", "again", 4);
    assert!(script.take_sent().is_empty());
    assert_eq!(e.waiting(), 1);

    e.poll(at(60_001));
    assert!(script.take_sent().is_empty(), "not before its wait");
    // The wait is over: the same command, the same id; then the next.
    e.poll(at(60_002));
    assert_eq!(script.take_sent(), [(1, send_message(ch("a"), "hi"))]);
    script.say(sent("a", 1, None));
    e.poll(at(60_003));
    assert_eq!(script.take_sent(), [(3, send_message(ch("a"), "again"))]);
    assert!(e.messages().outgoing_message(first).is_none(), "landed");
    assert_eq!(
        e.messages().outgoing_message(second).map(|o| &o.delivery),
        Some(&Delivery::Sending)
    );
}

#[test]
fn a_send_written_while_its_channel_is_slowed_waits_for_the_countdown() {
    let (mut e, script) = signed_in();
    send(&mut e, "a", "hi", 1);
    e.poll(at(1));
    script.take_sent();
    // The channel takes the next one 30 s after this one.
    script.say(sent("a", 1, Some(31_000)));
    e.poll(at(2));
    assert_eq!(
        e.messages().slow_mode_remaining(ch("a"), at(2)),
        Some(Duration::from_secs(30))
    );

    send(&mut e, "a", "soon", 3);
    send(&mut e, "b", "elsewhere", 3);
    assert_eq!(
        script.take_sent(),
        [(2, send_message(ch("b"), "elsewhere"))],
        "only #b's goes"
    );
    let update = e.poll(at(4));
    assert_eq!(update.next_wake, Some(at(30_002)), "#a's countdown ends");
    assert_eq!(e.slow_down(at(4)), None, "no \"Slow down\"");

    e.poll(at(30_002));
    assert_eq!(script.take_sent(), [(3, send_message(ch("a"), "soon"))]);
    assert_eq!(e.messages().slow_mode_remaining(ch("a"), at(30_002)), None);
}

#[test]
fn a_late_answer_to_a_send_that_landed_by_its_own_copy_still_starts_the_countdown() {
    use kizuna_client_core::backend::{History, MessagingCommand, Push};

    let (mut e, script) = signed_in();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    let fetch = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })).then_some(id)
        })
        .unwrap();
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Messaging(MessagingReply::History(History {
            messages: Vec::new(),
            more_before: false,
            more_after: false,
            last_seq: 0,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }))),
    ));
    e.poll(at(1));
    let local = send(&mut e, "general", "hello", 2);
    e.poll(at(2));
    let sent_as = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })).then_some(id)
        })
        .unwrap();
    let key = script.key_of(sent_as).unwrap();

    // Its own copy comes first: landed (O7).
    let mut mine = message("general", 1, ada());
    mine.kind = MessageKind::Text("hello".into());
    mine.send_key = Some(key);
    script.say(Event::Pushed(Push::MessagePosted(Box::new(mine), None)));
    e.poll(at(3));
    assert!(e.messages().outgoing_message(local).is_none(), "landed");

    // Its answer comes late, naming when the channel takes the next one:
    // the countdown starts all the same.
    script.say(Event::Reply(
        sent_as,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("general-1"),
            seq: 1,
            created_at_ms: 1_000,
            channel: ch("general"),
            next_post_at_ms: Some(31_000),
        })),
    ));
    e.poll(at(4));
    assert_eq!(
        e.messages().slow_mode_remaining(ch("general"), at(4)),
        Some(Duration::from_secs(30))
    );
}
