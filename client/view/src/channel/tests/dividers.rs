//! The rows between messages: a day divider wherever the day changes (in
//! the person's time zone), the "New messages" divider placed once and
//! cleared, the top row, and the list's state and notes.

use kizuna_client_core::backend::BackendError;

use super::*;
use crate::Tone;
use crate::channel::{
    ChannelRow, DateWords, Edge, ListEdit, ListState, Retry, RowKey, Zone, words,
};

/// The day dividers' labels, in order.
fn days(chat: &Chat) -> Vec<String> {
    chat.rows()
        .iter()
        .filter_map(|row| match row {
            ChannelRow::Day(day) => Some(day.label.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_divider_wherever_the_day_changes() {
    let chat = Chat::with(vec![
        msg(1, mei(), MIDNIGHT_MS - 8 * 24 * HOUR, "a week and more ago"),
        msg(2, mei(), MIDNIGHT_MS - 2 * 24 * HOUR + HOUR, "on Wednesday"),
        msg(
            3,
            sam(),
            MIDNIGHT_MS - 2 * 24 * HOUR + 2 * HOUR,
            "the same day",
        ),
        msg(4, mei(), MIDNIGHT_MS - HOUR, "yesterday"),
        msg(5, mei(), NOW_MS - HOUR, "today"),
    ]);
    assert_eq!(
        days(&chat),
        ["Thursday, 3 December", "Wednesday", "Yesterday", "Today"]
    );
    assert_eq!(chat.keys()[0], RowKey::Top);
    assert_eq!(chat.keys()[1], RowKey::Day(TODAY - 8));
    assert_eq!(
        chat.row(RowKey::Message(mid(4))).time.label,
        "Yesterday 23:00"
    );
}

#[test]
fn the_days_are_the_persons_time_zone() {
    let messages = || {
        vec![
            msg(1, mei(), MIDNIGHT_MS - 2 * HOUR, "22:00 UTC"),
            msg(2, mei(), MIDNIGHT_MS + 2 * HOUR, "02:00 UTC"),
        ]
    };
    let mut utc = Chat::new();
    utc.page(messages(), false);
    utc.refresh();
    assert_eq!(days(&utc), ["Yesterday", "Today"]);

    let in_zone = |offset_s| {
        let mut chat = Chat::new_in(Calendar {
            zone: Zone::fixed(offset_s),
            words: DateWords::english(),
        });
        chat.page(messages(), false);
        chat.refresh();
        days(&chat)
    };
    assert_eq!(in_zone(3 * 3_600), ["Today"], "both on the 11th in Nairobi");
    assert_eq!(
        in_zone(-5 * 3_600),
        ["Yesterday"],
        "both on the 10th in Lima"
    );
}

#[test]
fn summer_time_moves_a_message_to_the_next_day() {
    let london = Zone::with_changes(0, [(1_774_746_000_000, 3_600)]);
    let messages = || {
        vec![
            msg(1, mei(), 1_774_823_400_000, "22:30 UTC, 23:30 BST"),
            msg(2, mei(), 1_774_827_000_000, "23:30 UTC, 00:30 BST"),
        ]
    };
    let mut there = Chat::new_in(Calendar {
        zone: london,
        words: DateWords::english(),
    });
    there.page(messages(), false);
    there.refresh();
    assert_eq!(days(&there), ["Sunday, 29 March", "Monday, 30 March"]);
    assert_eq!(there.row(RowKey::Message(mid(2))).time.gutter, "00:30");

    let mut utc = Chat::new();
    utc.page(messages(), false);
    utc.refresh();
    assert_eq!(days(&utc), ["Sunday, 29 March"]);
}

#[test]
fn a_message_dated_before_the_day_shown_stays_under_it() {
    let chat = Chat::with(vec![
        msg(1, mei(), NOW_MS - HOUR, "today"),
        msg(2, sam(), NOW_MS - 30 * HOUR, "a clock behind"),
    ]);
    assert_eq!(
        chat.keys(),
        [
            RowKey::Top,
            RowKey::Day(TODAY),
            RowKey::Message(mid(1)),
            RowKey::Message(mid(2)),
        ],
        "one divider per day: every key once"
    );
}

#[test]
fn new_messages_sit_above_the_first_unread_until_left() {
    let t = NOW_MS - HOUR;
    let mut chat = Chat::new();
    chat.read_to(2, 4);
    chat.page((1..=4).map(|s| msg(s, mei(), t, "m")).collect(), false);
    chat.refresh();
    let divider = chat.at(RowKey::NewMessages);
    assert_eq!(chat.keys()[divider + 1], RowKey::Message(mid(3)));
    assert!(
        matches!(&chat.rows()[divider], ChannelRow::NewMessages(row) if row.label == "New messages")
    );

    // Still there as more arrive.
    chat.post(msg(5, sam(), NOW_MS, "more"));
    chat.refresh();
    assert_eq!(chat.at(RowKey::NewMessages), divider);

    // Left: cleared, the gap closed without a fade.
    chat.handle(Intent::ReadState(ReadStateIntent::Viewing {
        channel: None,
    }));
    let update = chat.refresh();
    assert!(!chat.keys().contains(&RowKey::NewMessages));
    assert_eq!(
        update.edits,
        [
            ListEdit::Splice {
                at: divider,
                removed: 1,
                added: 0,
            },
            ListEdit::Changed(divider)
        ],
        "the first unread starts its run no more"
    );
}

#[test]
fn nothing_unread_places_no_divider() {
    let mut chat = Chat::new();
    chat.read_to(3, 3);
    chat.page(
        (1..=3).map(|s| msg(s, mei(), NOW_MS - HOUR, "m")).collect(),
        false,
    );
    chat.refresh();
    assert!(!chat.keys().contains(&RowKey::NewMessages));
    assert_eq!(chat.view.model().present.first_unread, None);
}

#[test]
fn a_first_unread_above_what_is_loaded_is_the_top_pills() {
    let mut chat = Chat::new();
    chat.read_to(2, 10);
    chat.page(
        (5..=10)
            .map(|s| msg(s, mei(), NOW_MS - HOUR, "m"))
            .collect(),
        true,
    );
    chat.refresh();
    assert!(!chat.keys().contains(&RowKey::NewMessages));
    let present = &chat.view.model().present;
    assert_eq!(
        present.first_unread.as_deref(),
        Some("Jump to first unread")
    );
    assert!(present.at_latest);
    assert_eq!(present.jump, "Jump to present");
}

#[test]
fn the_top_says_loading_older_failed_or_the_start() {
    let mut chat = Chat::new();
    chat.page(vec![msg(5, mei(), NOW_MS - HOUR, "m")], true);
    chat.refresh();
    assert_eq!(chat.keys()[0], RowKey::Day(TODAY), "more above: no top row");

    chat.handle(Intent::LoadOlder { channel: general() });
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at: 0,
            removed: 0,
            added: 1
        }]
    );
    let top = |chat: &Chat| match &chat.rows()[0] {
        ChannelRow::Top(top) => top.clone(),
        other => panic!("not the top: {other:?}"),
    };
    assert_eq!(top(&chat).edge, Edge::Loading);
    assert_eq!(top(&chat).text, "Loading older messages…");

    let page = chat.asked_page();
    chat.reply(page, Err(BackendError::NotUnderstood));
    chat.refresh();
    assert_eq!((top(&chat).edge, top(&chat).retry), (Edge::Failed, true));
    assert_eq!(top(&chat).a11y_label, "Couldn't load older messages.");
    assert_eq!(chat.view.model().note, None, "the top row says it");

    chat.older(vec![msg(4, mei(), NOW_MS - 2 * HOUR, "older")], false);
    chat.refresh();
    assert_eq!(top(&chat).edge, Edge::Start);
    assert_eq!(top(&chat).text, "This is the start of this conversation.");
    chat.named();
    chat.refresh();
    assert_eq!(top(&chat).text, "This is the start of #general.");
}

#[test]
fn the_list_loads_fails_and_is_empty_with_its_note() {
    let mut chat = Chat::new();
    assert_eq!(chat.view.model().state, ListState::NotOpen);
    chat.refresh();
    let model = chat.view.model();
    assert_eq!(model.state, ListState::Loading);
    assert_eq!(
        model.note.as_ref().map(|n| n.text.as_str()),
        Some(words::LOADING)
    );

    let page = chat.asked_page();
    chat.reply(page, Err(BackendError::NotUnderstood));
    chat.refresh();
    let model = chat.view.model();
    assert_eq!(model.state, ListState::Failed);
    let note = model.note.clone().unwrap();
    assert_eq!(
        note.text,
        "Couldn't load this channel. Check your connection and try again."
    );
    assert_eq!((note.tone, note.retry), (Tone::Danger, Some(Retry::Latest)));
    assert_eq!(
        Retry::Latest.intent(general()),
        Intent::JumpToPresent { channel: general() }
    );

    chat.handle(Retry::Latest.intent(general()));
    chat.page(Vec::new(), false);
    chat.refresh();
    let model = chat.view.model();
    assert_eq!(model.state, ListState::Ready);
    assert_eq!(
        model.note.as_ref().map(|n| n.text.as_str()),
        Some("No messages yet. Say hello 👋")
    );
    assert!(model.keys.is_empty() && model.rows.total == 0);
}
