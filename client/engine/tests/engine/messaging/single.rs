//! One message fetched on its own (G13): a thread's root that nothing
//! loaded has is asked for once, around its id, one message; the answer
//! keeps it and the thread under it. One the server says isn't there is
//! gone for good; any other failure may be asked again (Try again), and is
//! wanted anew once the connection is back.

use kizuna_client_core::backend::{ApiError, ErrorCode, HistoryAnchor, MessageId, ThreadSummary};
use kizuna_client_store::Single;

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
        ..History::default()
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
    assert_eq!(
        e.handle(fetch(id("general-7")), at(2)),
        Outcome::Unchanged,
        "nobody to fetch for"
    );
    let topics = e.poll(at(2)).topics;
    assert!(script.take_sent().is_empty());
    assert!(
        topics.is_empty(),
        "nothing changed: a reader still alive isn't told to ask again: {topics:?}"
    );
    assert_eq!(e.messages().single(id("general-7")), None);
}

/// Asks for `root` and answers with `result`.
fn ask_and_answer(
    e: &mut Engine,
    script: &Script,
    root: MessageId,
    result: Result<Reply, BackendError>,
    now: u64,
) {
    assert_eq!(e.handle(fetch(root), at(now)), Outcome::Done);
    e.poll(at(now));
    let (asked, _) = sent_one(script);
    script.say(Event::Reply(asked, result));
    e.poll(at(now + 1));
}

#[test]
fn a_root_the_server_says_is_not_there_is_gone_and_never_asked_again() {
    let (mut e, script) = signed_in();
    e.poll(at(1));
    script.take_sent();
    let root: MessageId = id("general-7");
    let not_found = Err(ApiError::new(ErrorCode::NotFound, messages::CANNOT_READ).into());
    ask_and_answer(&mut e, &script, root, not_found, 2);
    assert_eq!(e.messages().single(root), Some(Single::Gone));
    assert_eq!(e.handle(fetch(root), at(4)), Outcome::Unchanged, "gone");

    // An answer around its id without it: deleted, gone too.
    let other: MessageId = id("general-8");
    let empty = History {
        messages: Vec::new(),
        more_before: false,
        more_after: false,
        last_seq: 9,
        quoted: Vec::new(),
        threads: Vec::new(),
        ..History::default()
    };
    ask_and_answer(
        &mut e,
        &script,
        other,
        answer(MessagingReply::History(empty)),
        5,
    );
    assert_eq!(e.messages().single(other), Some(Single::Gone));
}

#[test]
fn a_root_that_failed_is_asked_again_on_try_again_and_after_a_reconnect() {
    let (mut e, script) = signed_in();
    e.poll(at(1));
    script.take_sent();
    let root: MessageId = id("general-7");
    let failed = || Err(ApiError::new(ErrorCode::Unspecified, "down").into());
    ask_and_answer(&mut e, &script, root, failed(), 2);
    assert_eq!(e.messages().single(root), Some(Single::Failed));
    assert!(e.messages().quoted(root).is_none());

    // Try again: asked anew, and it fails again.
    ask_and_answer(&mut e, &script, root, failed(), 4);
    assert_eq!(e.messages().single(root), Some(Single::Failed));

    // The connection comes back: no longer failed, so its reader asks.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(6));
    script.take_sent();
    assert_eq!(e.messages().single(root), None, "may be wanted again");
    let page = History {
        messages: vec![message("general", 7, ada())],
        more_before: true,
        more_after: true,
        last_seq: 9,
        quoted: Vec::new(),
        threads: Vec::new(),
        ..History::default()
    };
    ask_and_answer(
        &mut e,
        &script,
        root,
        answer(MessagingReply::History(page)),
        7,
    );
    assert!(e.messages().quoted(root).is_some(), "the root shows");
    assert_eq!(e.messages().single(root), None);
}
