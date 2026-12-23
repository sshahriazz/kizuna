//! Your sends known by their own messages (O7): the server names a send's
//! idempotency key on the copies of its message it gives whoever sent it,
//! pushed and in pages, so a send lands when its message comes, before
//! its answer or with none to come (every answer lost, or "Not sent"
//! meanwhile, this run or an earlier one): shown once, its "Not sent"
//! gone. Known by the key alone, never by its author and words.

use kizuna_client_core::backend::{
    BackendError, History, MessageId, MessagingCommand, MessagingReply, Push, Refusal, Reply,
};
use kizuna_client_engine::{Effect, Intent, Notice, Outcome, Topic, Update};
use kizuna_client_store::{Delivery, LocalId, NOT_SENT};

use crate::kept_outbox::{Disk, sends, start, write};
use crate::support::*;

/// The connection dropped before the answer came: "Not sent" at once.
fn dropped() -> BackendError {
    BackendError::Refused(Refusal::NotConnected)
}

/// Message `seq` in #general by Ada, saying what she wrote ("hello"), its
/// id `name`, naming `key`.
fn hers(name: &str, seq: u64, key: Option<IdempotencyKey>) -> ChatMessage {
    let mut m = message("general", seq, ada());
    m.id = id(name);
    m.kind = MessageKind::Text("hello".into());
    m.send_key = key;
    m
}

fn pushed(m: ChatMessage) -> Event {
    Event::Pushed(Push::MessagePosted(Box::new(m), None))
}

/// #general opened: its page's request.
fn open_general(e: &mut Engine, script: &Script, now: Moment) -> CommandId {
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        now,
    );
    e.poll(now);
    script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })).then_some(id)
        })
        .unwrap()
}

/// `messages` as #general's newest page.
fn page(messages: Vec<ChatMessage>) -> Result<Reply, BackendError> {
    let last_seq = messages.iter().map(|m| m.seq).max().unwrap_or(0);
    Ok(Reply::Messaging(MessagingReply::History(History {
        messages,
        more_before: false,
        more_after: false,
        last_seq,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    })))
}

/// How many times `update` says send `local` landed as `id`.
fn landed(update: &Update, local: LocalId, id: MessageId) -> usize {
    let sent = Notice::Sent {
        channel: ch("general"),
        local,
        id,
    };
    update.notices.iter().filter(|n| **n == sent).count()
}

fn said_not_sent(update: &Update) -> bool {
    update
        .effects
        .iter()
        .any(|e| matches!(e, Effect::Announce { text, .. } if text == NOT_SENT))
}

/// Ada writes "hello" to #general: shown, and the command it went as.
fn say_hello(e: &mut Engine, script: &Script, now: Moment) -> (LocalId, CommandId) {
    let Outcome::Posted(local) = e.handle(
        Intent::SendMessage {
            workspace: id("team"),
            channel: ch("general"),
            text: "hello".into(),
            written_at_ms: 42,
        },
        now,
    ) else {
        panic!("posted")
    };
    e.poll(now);
    let sent = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })).then_some(id)
        })
        .unwrap();
    (local, sent)
}

#[test]
fn your_own_copy_pushed_before_its_answer_lands_the_send() {
    let (mut e, script) = signed_in();
    let fetch = open_general(&mut e, &script, at(1));
    script.say(Event::Reply(fetch, page(Vec::new())));
    e.poll(at(1));
    let (local, sent) = say_hello(&mut e, &script, at(1));
    let key = script.key_of(sent).unwrap();

    // Hers by author and words, but naming no send, or another: not it.
    script.say(pushed(hers("plain", 1, None)));
    script.say(pushed(hers("other", 2, Some(IdempotencyKey([9; 16])))));
    e.poll(at(2));
    let o = e.messages().outgoing_message(local).unwrap();
    assert_eq!(o.delivery, Delivery::Sending, "never by author and words");

    // Its own copy, naming its key: landed, before its answer, and no
    // longer unanswered.
    let unanswered = e.unanswered();
    script.say(pushed(hers("mine", 3, Some(key))));
    let update = e.poll(at(3));
    assert_eq!(landed(&update, local, id("mine")), 1);
    assert!(e.messages().outgoing_message(local).is_none());
    assert_eq!(e.unanswered(), unanswered - 1);
    assert!(update.topics.contains(&Topic::Outbox));
    let shown: Vec<_> = e
        .messages()
        .get(ch("general"))
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(shown, [id("plain"), id("other"), id("mine")], "once each");

    // Its answer, after: nothing more.
    script.say(Event::Reply(
        sent,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("mine"),
            seq: 3,
            created_at_ms: 50,
            channel: ch("general"),
            next_post_at_ms: None,
        })),
    ));
    let update = e.poll(at(4));
    assert_eq!(landed(&update, local, id("mine")), 0, "landed once");
    assert!(
        !update
            .notices
            .iter()
            .any(|n| matches!(n, Notice::Replied(got, _) if *got == sent)),
        "its answer is nobody's"
    );
    let shown: Vec<_> = e
        .messages()
        .get(ch("general"))
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(shown, [id("plain"), id("other"), id("mine")], "still once");
}

#[test]
fn a_not_sent_send_lands_when_a_page_brings_its_message() {
    let (mut e, script) = signed_in();
    let (local, sent) = say_hello(&mut e, &script, at(1));
    let key = script.key_of(sent);
    script.say(Event::Reply(sent, Err(dropped())));
    assert!(said_not_sent(&e.poll(at(2))));
    let o = e.messages().outgoing_message(local).unwrap();
    assert_eq!(o.delivery, Delivery::Failed(dropped()));

    // The server did take it: the page names its key on it (and another
    // of hers with the same words, naming none, isn't it).
    let fetch = open_general(&mut e, &script, at(3));
    script.say(Event::Reply(
        fetch,
        page(vec![hers("before", 1, None), hers("mine", 2, key)]),
    ));
    let update = e.poll(at(4));
    assert_eq!(landed(&update, local, id("mine")), 1);
    assert!(
        e.messages().outgoing_message(local).is_none(),
        "no Not sent"
    );
    let shown: Vec<_> = e
        .messages()
        .get(ch("general"))
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(shown, [id("before"), id("mine")], "once each");
    assert_eq!(
        e.handle(Intent::RetryMessage { local }, at(5)),
        Outcome::Unchanged,
        "nothing to Retry"
    );
}

#[test]
fn a_not_sent_send_from_an_earlier_run_lands_by_the_key_it_was_kept_with() {
    let disk = Disk::default();
    let (mut e, script) = start(connected(), 1, account(), &disk);
    write(&mut e, "general", "hello");
    let [(first, ..)] = sends(&script).try_into().unwrap();
    let key = script.key_of(first);
    script.say(Event::Reply(first, Err(dropped())));
    e.poll(at(1));
    drop(e);

    // The next run: back as "Not sent", with no command in this run.
    let (mut e, script) = start(connected(), 2, account(), &disk);
    assert!(sends(&script).is_empty());
    let o = e.messages().outgoing(ch("general")).next().unwrap().clone();
    assert_eq!(
        (o.delivery.clone(), o.command_id()),
        (Delivery::Failed(dropped()), None)
    );

    let fetch = open_general(&mut e, &script, at(1));
    script.say(Event::Reply(fetch, page(vec![hers("mine", 1, key)])));
    let update = e.poll(at(2));
    assert_eq!(landed(&update, o.local_id, id("mine")), 1);
    assert!(e.messages().outgoing(ch("general")).next().is_none());
    assert!(disk.rows().is_empty(), "landed: no longer kept");
}
