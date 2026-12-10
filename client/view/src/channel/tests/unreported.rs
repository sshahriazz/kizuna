//! The rows never wait on what the host reports: a deleted message leaves
//! through the key diff whether or not the list's `Removed` reaches the
//! view, and yours shows once whether or not the engine's `Notice::Sent`
//! does. Those reports only steer the fade and keep a row's key.

use std::collections::HashSet;

use kizuna_client_core::backend::MessageGone;

use super::*;
use crate::channel::{ListEdit, RowKey};

fn delete(chat: &mut Chat, seq: u64) {
    chat.say(Push::MessageDeleted(MessageGone {
        channel: general(),
        message: mid(seq),
    }));
}

/// Each key once, and the message `id` (or yours `local`) in one row.
fn once(chat: &Chat, id: MessageId, local: LocalId) {
    let keys: HashSet<&RowKey> = chat.keys().iter().collect();
    assert_eq!(keys.len(), chat.keys().len(), "a key twice");
    let rows = chat
        .messages()
        .into_iter()
        .filter(|m| m.id == Some(id) || m.local == Some(local))
        .count();
    assert_eq!(rows, 1, "shown once");
}

#[test]
fn deleted_out_of_view_it_leaves_at_once_with_no_removed() {
    let mut chat = Chat::new();
    chat.page(many(20, 3, MINUTE, NOW_MS - HOUR), false);
    chat.refresh();
    let total = chat.keys().len();
    chat.args.window = Window::new(total - 5, 5);
    chat.refresh();
    let gone = RowKey::Message(mid(4));
    let at = chat.at(gone);
    assert!(at < total - 5, "out of view");

    delete(&mut chat, 4);
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at,
            removed: 1,
            added: 0
        }],
        "nothing to fade: the key diff takes it out"
    );
    assert!(!chat.keys().contains(&gone));
    assert_eq!(chat.keys().len(), total - 1);
    assert!(!chat.view.removed(at), "nothing was fading");

    // Scrolled back up to where it was: still gone, not a tombstone.
    chat.args.window = Window::top(Window::MAX_ROWS);
    assert!(chat.refresh().edits.is_empty());
    assert!(!chat.keys().contains(&gone));
}

#[test]
fn deleted_in_view_it_leaves_on_the_next_build_with_no_removed() {
    let t = NOW_MS - HOUR;
    let mut chat = Chat::with(vec![
        msg(1, mei(), t, "one"),
        msg(2, mei(), t + MINUTE, "two"),
        msg(3, mei(), t + 2 * MINUTE, "three"),
    ]);
    let gone = RowKey::Message(mid(2));
    let at = chat.at(gone);
    delete(&mut chat, 2);
    assert_eq!(chat.refresh().edits, [ListEdit::Remove(at)], "it fades");
    assert!(chat.keys().contains(&gone), "for the fade");

    // The list's `Removed` never reaches the view; the minute turns.
    chat.args.now = Minute::of_unix_ms(NOW_MS + MINUTE);
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at,
            removed: 1,
            added: 0
        }]
    );
    assert!(!chat.keys().contains(&gone));
    assert!(!chat.row(RowKey::Message(mid(3))).first_in_group);
    assert!(!chat.view.removed(at), "too late: nothing is fading");
}

#[test]
fn a_send_whose_notice_was_missed_changes_key_and_shows_once() {
    let mut chat = Chat::with(vec![msg(1, mei(), NOW_MS - HOUR, "hi")]);
    chat.tells_sent = false;
    let (local, command) = chat.send("hello");
    chat.refresh();
    let at = chat.at(RowKey::Local(local));
    once(&chat, mid(2), local);

    chat.sent(command, 2);
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at,
            removed: 1,
            added: 1
        }],
        "yours on its way leaves, the server's takes its place"
    );
    assert!(!chat.keys().contains(&RowKey::Local(local)));
    assert_eq!(chat.at(RowKey::Message(mid(2))), at);
    once(&chat, mid(2), local);

    // Its push after the answer: still once.
    chat.post(msg(2, ada(), NOW_MS, "hello"));
    chat.refresh();
    once(&chat, mid(2), local);
    assert_eq!(chat.at(RowKey::Message(mid(2))), at);
}
