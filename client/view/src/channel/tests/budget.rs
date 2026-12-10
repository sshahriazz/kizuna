//! A big window stays cheap: 500 loaded messages are walked and signed
//! whole (no row made), rows are made only for the window, and a refresh
//! after one change makes one row.

use std::time::{Duration as Elapsed, Instant};

use kizuna_client_core::backend::ReactionChange;

use super::*;
use crate::Refresh;
use crate::channel::{ListEdit, RowKey};

/// 500 messages over four days, in runs of five, the window near the
/// newest (rows 440 to 499 of 505).
fn big() -> Chat {
    let mut chat = Chat::new();
    chat.args.window = Window::new(440, 60);
    chat.page(many(500, 5, 9 * MINUTE, NOW_MS - MINUTE), false);
    chat
}

#[test]
fn five_hundred_messages_make_only_the_windows_rows() {
    let mut chat = big();
    let update = chat.refresh();
    let total = chat.keys().len();
    assert_eq!(total, 505, "the top, four days and the messages");
    assert_eq!(update.built, 60);
    assert_eq!(chat.rows().len(), 60);
    assert_eq!(chat.view.model().rows.total, total);

    // One reaction: one row made, one remeasured.
    chat.say(Push::ReactionAdded(ReactionChange {
        channel: general(),
        message: mid(480),
        emoji: "🎉".into(),
        person: mei(),
        count: 1,
    }));
    let update = chat.refresh();
    assert_eq!(update.built, 1);
    assert_eq!(
        update.edits,
        [ListEdit::Changed(chat.at(RowKey::Message(mid(480))))]
    );

    // One outside the window: remeasured where it is, nothing made.
    chat.say(Push::ReactionAdded(ReactionChange {
        channel: general(),
        message: mid(3),
        emoji: "🎉".into(),
        person: mei(),
        count: 1,
    }));
    let update = chat.refresh();
    assert_eq!((update.built, update.refresh), (0, Refresh::Same));
    assert_eq!(update.edits.len(), 1);
}

#[test]
fn rebuilding_five_hundred_stays_well_inside_a_frame() {
    let mut chat = big();
    chat.refresh();
    // Each minute turning walks and signs all 500 again; nothing changes.
    let started = Instant::now();
    for minute in 1..=20 {
        chat.args.now = Minute::of_unix_ms(NOW_MS + minute * MINUTE);
        let update = chat.refresh();
        assert_eq!(update.built, 0);
    }
    let each = started.elapsed() / 20;
    // A generous bound for an unoptimised test build on a busy machine;
    // a release build is far below it.
    assert!(each < Elapsed::from_millis(50), "{each:?} a rebuild");
}
