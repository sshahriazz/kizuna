//! A refresh touches only what changed: the rows whose signature moved
//! are made again and remeasured, arrivals are pushed, history is spliced,
//! a message deleted on screen fades out, and scrolling makes only the
//! rows newly in view.

use kizuna_client_core::backend::{MessageGone, MessageKind, ReactionChange};

use super::*;
use crate::Refresh;
use crate::channel::{ChannelRow, Content, ListEdit, RowKey};

/// #general with Mei's three messages, a minute apart, an hour ago.
fn chat() -> Chat {
    let t = NOW_MS - HOUR;
    Chat::with(vec![
        msg(1, mei(), t, "one"),
        msg(2, mei(), t + MINUTE, "two"),
        msg(3, mei(), t + 2 * MINUTE, "three"),
    ])
}

#[test]
fn nothing_changed_nothing_built() {
    let mut chat = chat();
    let update = chat.refresh();
    assert_eq!((update.refresh, update.built), (Refresh::Current, 0));
    assert!(update.edits.is_empty());
}

#[test]
fn a_reaction_remakes_its_row_only() {
    let mut chat = chat();
    chat.say(Push::ReactionAdded(ReactionChange {
        channel: general(),
        message: mid(2),
        emoji: "🎉".into(),
        person: sam(),
        count: 1,
    }));
    let update = chat.refresh();
    let at = chat.at(RowKey::Message(mid(2)));
    assert_eq!(update.edits, [ListEdit::Changed(at)]);
    assert_eq!((update.refresh, update.built), (Refresh::Changed, 1));
    let reactions = chat.row(RowKey::Message(mid(2))).reactions.clone().unwrap();
    assert_eq!(reactions.chips.len(), 1);
    assert!(!reactions.chips[0].mine);
}

#[test]
fn arrivals_are_pushed_and_change_nothing_above() {
    let mut chat = chat();
    chat.post(msg(4, mei(), NOW_MS - HOUR + 3 * MINUTE, "four"));
    chat.post(msg(5, sam(), NOW_MS, "five"));
    let update = chat.refresh();
    assert_eq!(update.edits, [ListEdit::Push(2)]);
    assert_eq!(update.built, 2);
    assert!(!chat.row(RowKey::Message(mid(4))).first_in_group);
}

#[test]
fn far_from_the_newest_arrivals_are_counted_not_shown() {
    let mut chat = Chat::new();
    let page = chat.asked_page();
    let history = History {
        last_seq: 9,
        messages: many(5, 1, MINUTE, NOW_MS - HOUR),
        more_before: false,
        more_after: true,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    chat.reply(page, Ok(Reply::Messaging(MessagingReply::History(history))));
    chat.refresh();
    assert!(!chat.view.model().present.at_latest);
    chat.post(msg(10, sam(), NOW_MS, "ten"));
    let update = chat.refresh();
    assert!(update.edits.is_empty());
    assert!(!chat.keys().contains(&RowKey::Message(mid(10))));
    let present = &chat.view.model().present;
    assert_eq!(
        (present.unseen, present.jump.as_str()),
        (1, "1 new message")
    );
}

#[test]
fn an_older_page_is_spliced_in_above() {
    let mut chat = Chat::new();
    let today = (11..=13).map(|s| msg(s, mei(), NOW_MS - HOUR, "today"));
    chat.page(today.collect(), true);
    chat.refresh();
    assert_eq!(chat.keys().len(), 4, "a day and three messages");
    let older = (1..=2).map(|s| msg(s, sam(), MIDNIGHT_MS - HOUR, "older"));
    chat.older(older.collect(), false);
    let update = chat.refresh();
    // The top (the start now), yesterday's divider and its two, above
    // today's divider: nothing below moved.
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at: 0,
            removed: 0,
            added: 4
        }]
    );
    assert_eq!(update.built, 4);
    assert_eq!(chat.keys()[4], RowKey::Day(TODAY));
}

#[test]
fn a_message_deleted_on_screen_fades_out_and_the_gap_closes() {
    let mut chat = chat();
    let gone = RowKey::Message(mid(2));
    let at = chat.at(gone);
    chat.say(Push::MessageDeleted(MessageGone {
        channel: general(),
        message: mid(2),
    }));
    let update = chat.refresh();
    assert_eq!(update.edits, [ListEdit::Remove(at)], "nothing else moved");
    assert_eq!(update.built, 0, "its last row stays while it fades");
    assert!(matches!(chat.row(gone).content, Content::Form(_)));

    assert!(!chat.view.removed(at - 1), "not one fading");
    assert!(chat.view.removed(at));
    let update = chat.refresh();
    assert!(update.edits.is_empty(), "the list took it out itself");
    assert!(!chat.keys().contains(&gone));
    assert!(!chat.row(RowKey::Message(mid(3))).first_in_group);
}

#[test]
fn deleting_a_groups_first_makes_the_next_first() {
    let mut chat = chat();
    chat.say(Push::MessageDeleted(MessageGone {
        channel: general(),
        message: mid(1),
    }));
    let update = chat.refresh();
    let first = chat.at(RowKey::Message(mid(1)));
    assert_eq!(
        update.edits,
        [ListEdit::Changed(first + 1), ListEdit::Remove(first)]
    );
    assert!(chat.row(RowKey::Message(mid(2))).first_in_group);
}

#[test]
fn deleted_before_it_showed_is_a_tombstone() {
    let chat = Chat::with(vec![
        msg(1, mei(), NOW_MS - HOUR, "one"),
        event(2, mei(), NOW_MS - HOUR, MessageKind::Deleted),
    ]);
    let row = chat.row(RowKey::Message(mid(2)));
    assert_eq!(row.content, Content::Deleted);
    assert!(!row.actions && row.reactions.is_none());
}

#[test]
fn scrolling_makes_only_the_rows_newly_in_view() {
    let mut chat = Chat::new();
    chat.args.window = Window::new(0, 5);
    chat.page(many(20, 3, MINUTE, NOW_MS - HOUR), false);
    let update = chat.refresh();
    assert_eq!((update.built, chat.rows().len()), (5, 5));
    assert_eq!(update.edits, [ListEdit::Reset]);

    chat.args.window = Window::new(2, 5);
    let update = chat.refresh();
    assert_eq!(update.built, 2, "rows 2 to 4 were made already");
    assert!(update.edits.is_empty(), "the list didn't change");
    assert_eq!(chat.view.model().rows.start, 2);
    assert_eq!(chat.view.model().rows.total, chat.keys().len());
}

#[test]
fn a_new_name_remakes_that_persons_rows() {
    let mut chat = Chat::with(vec![
        msg(1, mei(), NOW_MS - HOUR, "one"),
        msg(2, sam(), NOW_MS - HOUR, "two"),
        msg(3, mei(), NOW_MS - HOUR, "three"),
    ]);
    chat.say(Push::ProfileUpdated(Profile::new(mei(), "mei", "Mei C.")));
    let update = chat.refresh();
    assert_eq!(update.built, 2);
    assert_eq!(
        update.edits,
        [
            ListEdit::Changed(chat.at(RowKey::Message(mid(1)))),
            ListEdit::Changed(chat.at(RowKey::Message(mid(3)))),
        ]
    );
    assert_eq!(chat.row(RowKey::Message(mid(3))).author.name, "Mei C.");
}

#[test]
fn the_minute_turning_remakes_only_what_reads_it() {
    let mut chat = chat();
    chat.args.now = Minute::of_unix_ms(NOW_MS + MINUTE);
    let update = chat.refresh();
    assert_eq!((update.refresh, update.built), (Refresh::Same, 0));
    // Midnight: "Today" becomes "Yesterday", and each time with it.
    chat.args.now = Minute::of_unix_ms(MIDNIGHT_MS + 24 * HOUR);
    let update = chat.refresh();
    assert_eq!(update.built, chat.rows().len() - 1, "all but the top");
    let labels: Vec<&str> = chat
        .rows()
        .iter()
        .filter_map(|r| match r {
            ChannelRow::Day(day) => Some(day.label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["Yesterday"]);
}

#[test]
fn another_channel_starts_the_list_again() {
    let mut chat = chat();
    chat.handle(Intent::OpenChannel {
        channel: id("random"),
    });
    chat.args.channel = id("random");
    let update = chat.refresh();
    assert_eq!(update.edits, [ListEdit::Reset]);
    assert!(chat.keys().is_empty());
    assert_eq!(chat.view.model().channel, id("random"));
}
