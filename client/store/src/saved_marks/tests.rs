use kizuna_client_core::backend::MessageKind;

use super::*;
use crate::test_id as id;

fn message(name: &str) -> ChatMessage {
    ChatMessage::new(
        id("general"),
        id(name),
        1,
        id("mei"),
        MessageKind::Text(name.into()),
        1,
    )
}

fn item(name: &str, done_at_ms: Option<i64>) -> SavedItem {
    SavedItem {
        channel: id("general"),
        message: id(name),
        remind_at_ms: None,
        reminded_at_ms: None,
        done_at_ms,
        saved_at_ms: 2,
    }
}

#[test]
fn pages_say_which_are_saved_and_saves_keep_it() {
    let mut marks = SavedMarks::default();
    assert_eq!(marks.get(id("open")), SavedMark::Unknown);
    let page = [message("open"), message("done"), message("not")];
    assert!(marks.paged(&page, &[item("open", None), item("done", Some(5))]));
    let done = marks.get(id("done"));
    assert!(matches!(done, SavedMark::Saved(i) if i.done_at_ms == Some(5)));
    assert!(marks.get(id("open")).is_saved());
    assert_eq!(
        marks.get(id("not")),
        SavedMark::NotSaved,
        "known: not saved"
    );
    assert_eq!(marks.get(id("elsewhere")), SavedMark::Unknown);
    assert!(!marks.paged(&page, &[item("open", None), item("done", Some(5))]));

    // Saved elsewhere, then unsaved (known not saved, not unknown); a
    // later page that no longer has it.
    let saved = SavedUpdate {
        item: item("not", None),
        removed: false,
        reminder: false,
    };
    assert!(marks.updated(&saved));
    assert!(marks.get(id("not")).is_saved());
    assert!(marks.updated(&SavedUpdate {
        removed: true,
        ..saved
    }));
    assert_eq!(marks.get(id("not")), SavedMark::NotSaved);
    assert!(marks.paged(&page[..1], &[]));
    assert_eq!(marks.get(id("open")), SavedMark::NotSaved, "the page says");
    assert!(marks.get(id("done")).is_saved(), "not on that page: kept");
    assert_eq!(marks.saved().count(), 1);
    assert_eq!(marks.known_among(&page), Some(vec![item("done", Some(5))]));
}

#[test]
fn forgotten_marks_are_unknown_not_unsaved() {
    let mut marks = SavedMarks::default();
    let page = [message("a"), message("b")];
    marks.paged(&page, &[item("a", Some(1))]);
    assert_eq!(marks.take_changed(), [id("general")].into());
    assert!(marks.take_changed().is_empty(), "taken");
    assert!(marks.forget([id("a"), id("z")]));
    assert_eq!(marks.take_changed(), [id("general")].into());
    assert_eq!(marks.get(id("a")), SavedMark::Unknown);
    assert!(!marks.get(id("a")).is_known());
    assert_eq!(marks.known_among(&page), None, "one isn't known");
    assert!(!marks.forget([id("a")]), "already unknown");
    assert!(marks.get(id("b")).is_known());
    assert!(marks.forget_all());
    assert_eq!(marks.get(id("b")), SavedMark::Unknown);
    assert!(!marks.forget_all());
}

/// A resync's whole list for a channel makes every message held of it
/// known; a deleted one isn't saved whatever is listed.
#[test]
fn a_whole_channel_makes_every_message_held_known() {
    let mut marks = SavedMarks::default();
    let mut gone = message("gone");
    gone.kind = MessageKind::Deleted;
    let held = [message("a"), message("b"), gone];
    let listed = [item("a", Some(3)), item("gone", None), item("far", None)];
    assert!(marks.whole(id("general"), &held, &listed));
    assert!(matches!(marks.get(id("a")), SavedMark::Saved(i) if i.done_at_ms == Some(3)));
    assert_eq!(marks.get(id("b")), SavedMark::NotSaved);
    assert_eq!(marks.get(id("gone")), SavedMark::NotSaved, "a tombstone");
    assert!(marks.get(id("far")).is_saved(), "listed, not held: saved");
    assert!(!marks.whole(id("general"), &held, &listed), "nothing new");
    // Another channel's messages aren't touched.
    assert!(!marks.whole(id("random"), &held, &[]));
}

/// Pushed live, a new message isn't saved; one already known stays.
#[test]
fn a_message_posted_live_is_not_saved() {
    let mut marks = SavedMarks::default();
    assert!(marks.posted(&message("new")));
    assert_eq!(marks.get(id("new")), SavedMark::NotSaved);
    marks.paged(&[message("kept")], &[item("kept", None)]);
    assert!(!marks.posted(&message("kept")));
    assert!(marks.get(id("kept")).is_saved());
}
