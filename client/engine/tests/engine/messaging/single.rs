//! One message fetched on its own (G13): a thread's root that nothing
//! loaded has is asked for once, around its id, one message; the answer
//! keeps it and the thread under it.

use kizuna_client_core::backend::{HistoryAnchor, MessageId, ThreadSummary};

use super::*;

fn fetch(root: MessageId) -> Intent {
    Intent::FetchMessage {
        channel: ch("general"),
        message: root,
    }
}

#[test]
fn a_root_nothing_has_is_fetched_once_and_kept_with_its_thread() {
    let (mut e, script) = signed_in();
    e.poll(at(1));
    script.take_sent();
    let root: MessageId = id("general-7");

    assert_eq!(e.handle(fetch(root), at(2)), Outcome::Done);
    assert_eq!(
        e.handle(fetch(root), at(2)),
        Outcome::Unchanged,
        "wanted already"
    );
    e.poll(at(2));
    let (asked, command) = sent_one(&script);
    let Command::Messaging(MessagingCommand::FetchHistory {
        channel,
        anchor,
        limit,
        ..
    }) = command
    else {
        panic!("a page, got {command:?}")
    };
    assert_eq!(
        (channel, anchor, limit),
        (ch("general"), HistoryAnchor::AroundId(root), 1)
    );
    assert_eq!(
        e.handle(fetch(root), at(3)),
        Outcome::Unchanged,
        "on its way"
    );

    let mut first = message("general", 7, ada());
    first.thread = Some(id("plan"));
    let summary = ThreadSummary {
        thread: id("plan"),
        channel: ch("general"),
        root,
        reply_count: 4,
        last_reply_at_ms: 1,
        recent_authors: vec![ada()],
        last_message_seq: 4,
    };
    let page = History {
        messages: vec![first],
        more_before: true,
        more_after: true,
        last_seq: 9,
        quoted: Vec::new(),
        threads: vec![summary],
    };
    script.say(Event::Reply(asked, answer(MessagingReply::History(page))));
    e.poll(at(4));
    assert!(e.messages().quoted(root).is_some(), "kept");
    assert_eq!(e.messages().thread(root).map(|t| t.reply_count), Some(4));
    assert!(
        e.messages().window(ch("general")).is_none(),
        "no window opened for it"
    );
    assert_eq!(e.handle(fetch(root), at(5)), Outcome::Unchanged, "loaded");
}

#[test]
fn signed_out_nothing_is_asked() {
    let (mut e, script) = signed_out();
    e.poll(at(1));
    script.take_sent();
    e.handle(fetch(id("general-7")), at(2));
    e.poll(at(2));
    assert!(script.take_sent().is_empty());
}
