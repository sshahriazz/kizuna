//! The catalog's `message_groups` on the list: a run of one author's
//! messages groups while each is within five minutes of the one before, on
//! the same day, with no divider between; system messages and replies
//! stand alone.

use kizuna_client_core::backend::MessageKind;

use super::*;
use crate::channel::spine::{Run, starts_group};
use crate::channel::{ChannelRow, GROUP_MS, RowKey};

/// The first-of-group flag of each message row, in order.
fn firsts(chat: &Chat) -> Vec<bool> {
    chat.messages().iter().map(|m| m.first_in_group).collect()
}

#[test]
fn a_run_groups_within_five_minutes_and_breaks_just_past_them() {
    let t = NOW_MS - 2 * HOUR;
    let five = i64::try_from(GROUP_MS).unwrap();
    let chat = Chat::with(vec![
        msg(1, mei(), t, "one"),
        msg(2, mei(), t + five, "exactly five minutes on: joins"),
        msg(3, mei(), t + 2 * five + 1, "a millisecond past: starts"),
        msg(4, mei(), t + 2 * five + 1, "the same moment: joins"),
    ]);
    assert_eq!(firsts(&chat), [true, false, true, false]);
}

#[test]
fn another_author_starts_a_group_and_the_first_comes_back_with_a_new_one() {
    let t = NOW_MS - HOUR;
    let chat = Chat::with(vec![
        msg(1, mei(), t, "a"),
        msg(2, sam(), t + MINUTE, "b"),
        msg(3, sam(), t + 2 * MINUTE, "c"),
        msg(4, mei(), t + 3 * MINUTE, "d"),
    ]);
    assert_eq!(firsts(&chat), [true, true, false, true]);
    let first = chat.row(RowKey::Message(mid(1)));
    assert_eq!(first.author.name, "Mei Chen");
    let later = chat.row(RowKey::Message(mid(3)));
    assert_eq!(
        later.author.name, "Sam Okafor",
        "a continuation knows its author"
    );
}

#[test]
fn replies_stand_alone_and_the_message_after_one_starts_again() {
    let t = NOW_MS - HOUR;
    let mut reply = msg(3, sam(), t + 2 * MINUTE, "a reply");
    reply.reply_to = Some(mid(2));
    let chat = Chat::with(vec![
        msg(1, sam(), t, "a"),
        msg(2, sam(), t + MINUTE, "b"),
        reply,
        msg(4, sam(), t + 3 * MINUTE, "after the reply"),
        msg(5, sam(), t + 4 * MINUTE, "and on"),
    ]);
    assert_eq!(firsts(&chat), [true, false, true, true, false]);
}

#[test]
fn system_messages_stand_alone_and_break_the_run() {
    let t = NOW_MS - HOUR;
    let chat = Chat::with(vec![
        msg(1, mei(), t, "a"),
        event(2, mei(), t + MINUTE, MessageKind::Joined),
        msg(3, mei(), t + 2 * MINUTE, "after joining"),
    ]);
    assert_eq!(firsts(&chat), [true, true], "the two around the event");
    let kinds: Vec<bool> = chat
        .rows()
        .iter()
        .filter(|r| matches!(r, ChannelRow::Message(_) | ChannelRow::System(_)))
        .map(|r| matches!(r, ChannelRow::System(_)))
        .collect();
    assert_eq!(kinds, [false, true, false]);
}

#[test]
fn a_new_day_starts_a_group_however_close() {
    let chat = Chat::with(vec![
        msg(1, mei(), MIDNIGHT_MS - 2 * MINUTE, "before midnight"),
        msg(2, mei(), MIDNIGHT_MS + MINUTE, "after it"),
    ]);
    assert_eq!(
        chat.keys(),
        [
            RowKey::Top,
            RowKey::Day(TODAY - 1),
            RowKey::Message(mid(1)),
            RowKey::Day(TODAY),
            RowKey::Message(mid(2)),
        ]
    );
    assert_eq!(firsts(&chat), [true, true]);
}

#[test]
fn the_new_messages_divider_starts_a_group() {
    let t = NOW_MS - HOUR;
    let mut chat = Chat::new();
    chat.read_to(1, 2);
    chat.page(
        vec![msg(1, mei(), t, "read"), msg(2, mei(), t + MINUTE, "new")],
        false,
    );
    chat.refresh();
    assert_eq!(firsts(&chat), [true, true]);
}

#[test]
fn tombstones_keep_their_place_in_a_run() {
    let t = NOW_MS - HOUR;
    let chat = Chat::with(vec![
        msg(1, mei(), t, "a"),
        event(2, mei(), t + MINUTE, MessageKind::Deleted),
        msg(3, mei(), t + 2 * MINUTE, "c"),
    ]);
    assert_eq!(firsts(&chat), [true, false, false]);
}

#[test]
fn yours_on_their_way_group_with_yours_sent() {
    let mut chat = Chat::with(vec![msg(1, ada(), NOW_MS - MINUTE, "mine")]);
    chat.send("and more");
    chat.refresh();
    assert_eq!(firsts(&chat), [true, false]);
}

#[test]
fn the_rule_itself() {
    let run = |author, day, at_ms, joins| Run {
        author,
        day,
        at_ms,
        joins,
    };
    let a = run(mei(), 1, 0, true);
    assert!(starts_group(None, a), "the first");
    assert!(!starts_group(Some(a), run(mei(), 1, 300_000, true)));
    assert!(starts_group(Some(a), run(mei(), 1, 300_001, true)));
    assert!(
        !starts_group(Some(a), run(mei(), 1, -300_000, true)),
        "a clock behind"
    );
    assert!(starts_group(Some(a), run(sam(), 1, 1, true)));
    assert!(starts_group(Some(a), run(mei(), 2, 1, true)));
    assert!(starts_group(Some(a), run(mei(), 1, 1, false)));
    assert!(starts_group(
        Some(run(mei(), 1, 0, false)),
        run(mei(), 1, 1, true)
    ));
}
