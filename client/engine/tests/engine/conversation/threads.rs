//! Threads (9.3, 9.4), scripted: a thread opened beside the open channel,
//! the inbox moved by replies and read here, and posting that follows.

use kizuna_client_core::backend::{
    ChannelHead, FollowedThread, FollowedThreads, History, HistoryAnchor, MessagingReply,
    SendOptions, Thread, ThreadSummary,
};
use kizuna_client_engine::{MessagingIntent, ReadStateIntent};

use super::*;
use crate::support::commands;

fn thread(name: &str, following: bool) -> Thread {
    Thread {
        id: ch(name),
        channel: ch("general"),
        root: Some(id(&format!("root-{name}"))),
        workspace: Some(team()),
        created_by: Some(ada()),
        created_at_ms: 1,
        following,
    }
}

fn row(name: &str, activity_ms: i64, last_message_seq: u64, last_read_seq: u64) -> FollowedThread {
    FollowedThread {
        thread: thread(name, true),
        reply_count: 2,
        last_reply_at_ms: activity_ms,
        recent_authors: Vec::new(),
        last_message_seq,
        last_read_seq,
        unread: last_message_seq > last_read_seq,
        activity_ms,
        root: None,
    }
}

fn inbox(e: &Engine) -> Vec<ChannelId> {
    e.threads().inbox().iter().map(|r| r.thread.id).collect()
}

/// Signed in, the inbox fetched with `rows`.
fn with_inbox(rows: Vec<FollowedThread>) -> (Engine, Script) {
    let (mut e, script) = signed_in();
    let Outcome::Sent(fetch) = e.handle(
        conversation(ConversationIntent::FetchFollowedThreads { workspace: None }),
        at(1),
    ) else {
        panic!("sent")
    };
    let unread = u32::try_from(rows.iter().filter(|r| r.unread).count()).unwrap_or(0);
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::FollowedThreads(FollowedThreads {
            threads: rows,
            more: false,
            unread_count: unread,
        })),
    ));
    e.poll(at(1));
    script.take_sent();
    (e, script)
}

#[test]
fn a_thread_opens_beside_the_open_channel() {
    let (mut e, script) = signed_in();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    script.take_sent();

    let open = conversation(ConversationIntent::OpenThread { thread: ch("plan") });
    assert_eq!(e.handle(open.clone(), at(2)), Outcome::Done);
    assert_eq!(
        e.poll(at(2)).topics,
        [
            Topic::Outbox,
            Topic::Subscriptions,
            Topic::Messages(ch("plan"))
        ]
    );
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert_eq!(
        sent,
        [
            commands::subscribe(vec![ch("general"), ch("plan")]),
            commands::history(ch("plan"), HistoryAnchor::Latest)
        ]
    );
    assert_eq!(e.messages().open(), Some(ch("general")), "still open");

    // Again: nothing changes, nothing goes.
    assert_eq!(e.handle(open, at(3)), Outcome::Unchanged);
    quiet(&mut e, at(3));
    assert!(script.take_sent().is_empty());
}

#[test]
fn replies_move_the_inbox_and_reading_one_here_clears_it() {
    let (mut e, script) = with_inbox(vec![row("a", 30, 2, 2), row("b", 20, 2, 2)]);
    let b = e.threads().inbox()[1].clone();
    assert!(!e.followed_thread_unread(&b));

    // A reply in b (its head goes to its followers): b moves up, unread.
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(ChannelHead {
        last_message_at_ms: 40,
        ..head("b", 3)
    })));
    let update = e.poll(at(2));
    assert!(update.topics.contains(&Topic::Threads));
    assert!(update.topics.contains(&Topic::Head(ch("b"))));
    assert_eq!(inbox(&e), [ch("b"), ch("a")]);
    let b = e.threads().inbox()[0].clone();
    assert!(e.followed_thread_unread(&b));
    assert_eq!(e.followed_threads_unread_count(), 1);

    // Its summary brings the count and who replied.
    script.say(Event::Pushed(Push::ThreadUpdated(ThreadSummary {
        thread: ch("b"),
        channel: ch("general"),
        root: id("root-b"),
        reply_count: 3,
        last_reply_at_ms: 40,
        recent_authors: vec![id("mei")],
        last_message_seq: 3,
    })));
    assert!(e.poll(at(3)).topics.contains(&Topic::Threads));
    assert_eq!(e.threads().inbox()[0].reply_count, 3);

    // Read here (the threads inbox's Mark all read, or the panel).
    e.handle(
        Intent::ReadState(ReadStateIntent::MarkRead {
            channel: ch("b"),
            seq: 3,
        }),
        at(4),
    );
    let b = e.threads().inbox()[0].clone();
    assert!(!e.followed_thread_unread(&b));
    assert_eq!(e.followed_threads_unread_count(), 0);
}

#[test]
fn posting_in_a_thread_looked_up_follows_it() {
    let (mut e, script) = with_inbox(Vec::new());
    // The panel looks the thread up: made already, not followed.
    let Outcome::Sent(look) = e.handle(
        conversation(ConversationIntent::CreateThread {
            channel: ch("general"),
            message: id("root-plan"),
        }),
        at(2),
    ) else {
        panic!("sent")
    };
    script.say(Event::Reply(
        look,
        answer(ConversationReply::Thread(thread("plan", false))),
    ));
    e.poll(at(2));
    script.take_sent();
    assert_eq!(e.threads().following(ch("plan")), Some(false));

    // A reply posted there: following now, and the inbox fetched again.
    let Outcome::Posted(_) = e.handle(
        Intent::Messaging(MessagingIntent::Send {
            workspace: Some(team()),
            channel: ch("plan"),
            text: "on it".into(),
            options: SendOptions::default(),
            written_at_ms: 3,
        }),
        at(3),
    ) else {
        panic!("posted")
    };
    let (sent, _) = sent_one(&script);
    script.say(Event::Reply(
        sent,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("plan-1"),
            seq: 1,
            created_at_ms: 3,
            channel: ch("plan"),
            next_post_at_ms: None,
        })),
    ));
    assert!(e.poll(at(4)).topics.contains(&Topic::Threads));
    assert_eq!(e.threads().following(ch("plan")), Some(true));
    let refetch = script
        .take_sent()
        .into_iter()
        .filter(|(_, c)| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchFollowedThreads(_))
            )
        })
        .count();
    assert_eq!(refetch, 1, "the inbox misses it");
}

#[test]
fn mark_all_read_reads_every_loaded_thread_with_new_replies() {
    let (mut e, script) = with_inbox(vec![
        row("a", 30, 4, 2),
        row("b", 20, 2, 2),
        row("c", 10, 6, 1),
    ]);
    assert_eq!(e.followed_threads_unread_count(), 2);
    // c's head moved on past what was listed: read up to the head.
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("c", 7))));
    e.poll(at(2));
    let mark = conversation(ConversationIntent::MarkFollowedThreadsRead);
    assert_eq!(e.handle(mark.clone(), at(3)), Outcome::Done);
    assert_eq!(e.poll(at(3)).topics, [Topic::ReadStates]);
    assert_eq!(e.followed_threads_unread_count(), 0);
    assert_eq!(e.read_states().read_seq(ch("a")), Some(4));
    assert_eq!(e.read_states().read_seq(ch("c")), Some(7));
    assert_eq!(e.read_states().read_seq(ch("b")), None, "read already");
    // Nothing left to read.
    assert_eq!(e.handle(mark, at(4)), Outcome::Unchanged);
}

/// Posts a reply in thread "plan" and answers as the server does: sent, no follow push. What
/// changed.
fn reply_in_plan(e: &mut Engine, script: &Script) -> Vec<Topic> {
    let Outcome::Posted(_) = e.handle(
        Intent::Messaging(MessagingIntent::Send {
            workspace: Some(team()),
            channel: ch("plan"),
            text: "on it".into(),
            options: SendOptions::default(),
            written_at_ms: 3,
        }),
        at(5),
    ) else {
        panic!("posted")
    };
    let (sent, _) = sent_one(script);
    script.say(Event::Reply(
        sent,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("plan-1"),
            seq: 1,
            created_at_ms: 5,
            channel: ch("plan"),
            next_post_at_ms: None,
        })),
    ));
    e.poll(at(6)).topics.into_iter().collect()
}

#[test]
fn posting_in_a_thread_known_only_from_a_page_follows_it() {
    let (mut e, script) = signed_in();
    e.poll(at(1));
    script.take_sent();
    e.handle(
        Intent::FetchMessage {
            channel: ch("general"),
            message: id("root-plan"),
        },
        at(2),
    );
    e.poll(at(2));
    let (asked, _) = sent_one(&script);
    script.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(History {
            threads: vec![ThreadSummary {
                thread: ch("plan"),
                channel: ch("general"),
                root: id("root-plan"),
                reply_count: 1,
                last_reply_at_ms: 1,
                recent_authors: Vec::new(),
                last_message_seq: 1,
            }],
            ..History::default()
        }))),
    ));
    e.poll(at(3));
    script.take_sent();
    assert!(e.thread(ch("plan")).is_none(), "only its page knows it");
    assert_eq!(e.threads().following(ch("plan")), Some(false));

    assert!(reply_in_plan(&mut e, &script).contains(&Topic::Threads));
    assert_eq!(e.threads().following(ch("plan")), Some(true));
}
