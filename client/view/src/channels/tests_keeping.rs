//! The pins panel and the Saved screen (S14), on an engine with a scripted
//! backend.

use kizuna_client_core::backend::{
    Body, ChatMessage, MessageKind, MessagingReply, Pin, Reply, SavedEntry, SavedItem, SavedPage,
    ScheduledMessage, ScheduledStatus,
};
use kizuna_client_engine::{Intent, MessagingIntent};

use super::tests::{HOUR, NOON, answered, calendar, team};
use super::*;
use crate::tests::{engine, id};
use crate::{Memo, ViewModel, Window};

fn message(channel_name: &str, name: &str, text: &str, at: i64) -> ChatMessage {
    ChatMessage::new(
        id(channel_name),
        id(name),
        1,
        id("ada"),
        MessageKind::Text(Body::plain(text)),
        at,
    )
}

#[test]
fn the_pins_panel_lists_newest_first_with_who_and_when() {
    let (mut e, s) = engine();
    team(&mut e, &s);
    let args = PinsArgs {
        channel: id("design"),
        workspace: None,
        calendar: calendar(),
        now_ms: NOON,
    };
    let mut memo = Memo::<PinsModel>::new(&e, args.clone());
    assert_eq!(memo.model().note, Some(words::PINS_LOADING));
    let pin = Pin {
        message: message("design", "m1", "Ship it", NOON - HOUR),
        pinned_by: None,
        pinned_at_ms: NOON,
    };
    let fetch = Intent::Messaging(MessagingIntent::FetchPins {
        channel: id("design"),
    });
    answered(
        &mut e,
        &s,
        fetch,
        Reply::Messaging(MessagingReply::Pins(vec![pin])),
    );
    let _ = memo.refresh(&e, &args);
    let m = memo.model();
    assert_eq!(m.note, None);
    assert_eq!(m.heading, "Pinned messages, 1");
    assert_eq!(m.rows[0].text, "Ship it");
    assert_eq!(m.rows[0].time, "11:00");
    assert!(m.rows[0].a11y_label.ends_with(", 11:00: Ship it"));
    assert!(m.may_unpin, "a DM's people may");
}

#[test]
fn the_saved_screen_shows_each_tab_s_list_and_says_when() {
    let (mut e, s) = engine();
    team(&mut e, &s);
    let args = SavedArgs {
        tab: SavedTab::Saved,
        calendar: calendar(),
        now_ms: NOON,
        window: Window::top(50),
    };
    let m = SavedModel::build(&e, &args);
    assert!(
        m.wanted && m.note == Some(words::SAVED_LOADING),
        "the host asks"
    );
    let item = SavedItem {
        channel: id("design"),
        message: id("m1"),
        remind_at_ms: Some(NOON + 2 * HOUR),
        reminded_at_ms: None,
        done_at_ms: None,
        saved_at_ms: NOON - HOUR,
    };
    let page = SavedPage {
        entries: vec![SavedEntry {
            item,
            message: Some(message("design", "m1", "Read this", NOON - HOUR)),
        }],
        more: false,
    };
    let fetch = Intent::Messaging(MessagingIntent::FetchSaved { done: false });
    answered(
        &mut e,
        &s,
        fetch,
        Reply::Messaging(MessagingReply::SavedPage(page)),
    );
    let m = SavedModel::build(&e, &args);
    assert!(!m.wanted && m.note.is_none());
    let row = &m.rows.as_slice()[0];
    assert_eq!(
        (row.place.as_str(), row.text.as_str()),
        ("#design", "Read this")
    );
    assert_eq!(row.when, "Reminder 14:00");
    assert!(row.target.is_some());
    // A menu acts on the item as it is now: a stale copy is read again, one gone is nothing.
    let stale = Item::Saved {
        channel: id("design"),
        message: id("m1"),
        done: false,
        remind_at_ms: None,
    };
    assert_eq!(crate::channels::saved::current(&e, stale), Some(row.item));
    let gone = Item::Saved {
        channel: id("design"),
        message: id("m9"),
        done: false,
        remind_at_ms: None,
    };
    assert_eq!(crate::channels::saved::current(&e, gone), None);
    let done = SavedModel::build(
        &e,
        &SavedArgs {
            tab: SavedTab::Completed,
            ..args.clone()
        },
    );
    assert!(
        done.wanted,
        "the store keeps the open list: Completed is asked for"
    );
    let scheduled = ScheduledMessage {
        id: id("s1"),
        channel: id("design"),
        text: Some("Morning all".into()),
        send_at_ms: NOON + 21 * HOUR,
        status: ScheduledStatus::Failed,
        message: None,
        failure: "You can't post here.".into(),
        created_at_ms: NOON,
    };
    let fetch = Intent::Messaging(MessagingIntent::FetchScheduled);
    let reply = Reply::Messaging(MessagingReply::ScheduledList(vec![scheduled]));
    answered(&mut e, &s, fetch, reply);
    let m = SavedModel::build(
        &e,
        &SavedArgs {
            tab: SavedTab::Scheduled,
            ..args
        },
    );
    let row = &m.rows.as_slice()[0];
    assert_eq!(row.when, "Was due tomorrow 09:00");
    assert_eq!(row.problem.as_deref(), Some("You can't post here."));
    assert_eq!(m.a11y_summary, "1 scheduled message");
}
