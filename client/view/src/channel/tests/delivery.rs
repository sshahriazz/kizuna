//! Yours on their way: shown at once, sending, queued offline, failed with
//! Try again and Delete, then sent. The row keeps its key throughout, so
//! the list sees it change, never leave and come back.

use kizuna_client_core::backend::{BackendError, Event};

use super::*;
use crate::channel::{Content, ListEdit, RowKey, SendState};

/// #general with one message of Mei's.
fn chat() -> Chat {
    Chat::with(vec![msg(1, mei(), NOW_MS - HOUR, "hi")])
}

#[test]
fn yours_shows_at_once_and_keeps_its_key_once_sent() {
    let mut chat = chat();
    let (local, command) = chat.send("hello");
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Push(1)],
        "it arrives at the bottom"
    );
    let key = RowKey::Local(local);
    let row = chat.row(key);
    assert_eq!(row.state, SendState::Sending);
    assert_eq!((row.id, row.local), (None, Some(local)));
    let Content::Form(form) = &row.content else {
        panic!("formatted as sent ones are")
    };
    assert_eq!(
        **form,
        *kizuna_client_core::backend::Body::plain("hello").form()
    );
    assert_eq!(row.author.name, "Ada");
    assert!(row.author.you && row.first_in_group && !row.actions);
    let at = chat.at(key);

    chat.sent(command, 2);
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Changed(at)],
        "the same row, changed"
    );
    assert_eq!(update.built, 1);
    let row = chat.row(key);
    assert_eq!(row.state, SendState::Sent);
    assert_eq!((row.id, row.local), (Some(mid(2)), None));
    assert!(matches!(row.content, Content::Form(_)));
    assert!(row.actions);

    // Later changes to it keep the key too.
    chat.say(Push::MessageEdited(Box::new({
        let mut m = msg(2, ada(), NOW_MS, "hello, edited");
        m.edited_at_ms = Some(NOW_MS);
        m
    })));
    assert_eq!(chat.refresh().edits, [ListEdit::Changed(at)]);
    assert!(chat.row(key).edited.is_some());
}

#[test]
fn a_refused_send_fails_in_place_retries_and_can_be_deleted() {
    let mut chat = chat();
    let (local, command) = chat.send("hello");
    chat.refresh();
    let key = RowKey::Local(local);
    let at = chat.at(key);

    chat.reply(command, Err(BackendError::NotUnderstood));
    assert_eq!(chat.refresh().edits, [ListEdit::Changed(at)]);
    let row = chat.row(key);
    assert_eq!(
        row.state,
        SendState::Failed {
            why: "The server's answer wasn't understood.".into()
        }
    );
    assert_eq!(row.state.note(), Some("Couldn't send."));

    chat.handle(Intent::RetryMessage { local });
    assert_eq!(chat.refresh().edits, [ListEdit::Changed(at)]);
    assert_eq!(chat.row(key).state, SendState::Sending);

    chat.reply(command, Err(BackendError::NotUnderstood));
    chat.refresh();
    chat.handle(Intent::DiscardMessage { local });
    let update = chat.refresh();
    assert_eq!(
        update.edits,
        [ListEdit::Splice {
            at,
            removed: 1,
            added: 0
        }],
        "never sent: it goes, no fade"
    );
    assert!(!chat.keys().contains(&key));
}

#[test]
fn written_offline_it_shows_queued_then_sending() {
    let mut chat = chat();
    let (local, command) = chat.send("later");
    chat.script.say(Event::Queued(command));
    chat.poll();
    chat.refresh();
    let row = chat.row(RowKey::Local(local));
    assert_eq!(row.state, SendState::Queued);
    assert_eq!(row.state.note(), Some("Will send when you're back online"));
    chat.sent(command, 2);
    chat.refresh();
    assert_eq!(chat.row(RowKey::Local(local)).state, SendState::Sent);
}

#[test]
fn its_push_before_the_answer_shows_once_the_answer_comes() {
    let mut chat = chat();
    let (local, command) = chat.send("hello");
    chat.refresh();
    // The channel's push of it beats the answer to the send.
    chat.post(msg(2, ada(), NOW_MS, "hello"));
    chat.refresh();
    chat.sent(command, 2);
    let update = chat.refresh();
    let key = RowKey::Local(local);
    assert_eq!(
        chat.keys()
            .iter()
            .filter(|k| matches!(k, RowKey::Message(_) | RowKey::Local(_)))
            .count(),
        2,
        "Mei's and yours, once"
    );
    assert_eq!(chat.row(key).state, SendState::Sent);
    assert!(
        update.edits.iter().all(|e| !matches!(e, ListEdit::Reset)),
        "{:?}",
        update.edits
    );
}

#[test]
fn several_on_their_way_keep_the_order_written() {
    let mut chat = chat();
    let (first, _) = chat.send("one");
    let (second, _) = chat.send("two");
    chat.refresh();
    let keys = chat.keys();
    let tail = &keys[keys.len() - 2..];
    assert_eq!(tail, [RowKey::Local(first), RowKey::Local(second)]);
    assert!(!chat.row(RowKey::Local(second)).first_in_group);
}

/// F-S3 (4), F-C31: yours on their way show their mentions by name, as a
/// sent message's do, never the raw token.
#[test]
fn yours_on_their_way_show_their_mentions_by_name() {
    let mut chat = chat();
    let (local, _) = chat.send(&format!("thanks <@{}>", mei()));
    chat.refresh();
    let row = chat.row(RowKey::Local(local));
    assert_eq!(row.state, SendState::Sending);
    let names: Vec<&str> = row.mentions.iter().map(|m| m.words.as_str()).collect();
    assert_eq!(names, ["@Mei Chen"]);
    assert!(!row.a11y_label.contains("<@"), "{}", row.a11y_label);
}
