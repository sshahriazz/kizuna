//! Notifications in threads not known yet (S10, G86): the threads are asked
//! for by their ids, together, like people's names; a thread found is known
//! from then on (the inbox names its parent channel), one not found isn't
//! asked for again until the next signed-in connection, or until the person
//! opens something in it.

use kizuna_client_core::backend::{
    ApiError, BackendError, CANT_DO_YET, Channel, ChannelKind, ChannelList, ConversationCommand,
    ConversationReply, ErrorCode, InboxCounts, MessagingReply, Notification, NotificationKind,
    NotificationsPage, Push, ReadStatePush, ReadStateReply, Refusal, Reply, SendOptions, Thread,
    WorkspaceChannels, WorkspaceId,
};
use kizuna_client_engine::{
    ConversationIntent, Intent, MessagingIntent, Outcome, ReadStateIntent, Topic,
};
use kizuna_client_store::ThreadLookup;

use crate::support::*;

fn team() -> WorkspaceId {
    id("team")
}

/// `team`'s channels: `general` only.
fn channels_in(e: &mut Engine, script: &Script) {
    let Outcome::Sent(fetch) = e.handle(Intent::FetchChannels { workspace: team() }, at(1)) else {
        panic!("sent")
    };
    let general = Channel {
        id: ch("general"),
        workspace_id: team(),
        kind: ChannelKind::Text,
        category_id: None,
        name: "general".into(),
        topic: String::new(),
        position: 0,
        member_count: 1,
        is_private: false,
        created_by: None,
        created_at_ms: 1,
        can_post: true,
        can_mention_everyone: false,
        joined: true,
        hidden: false,
        slowmode_seconds: 0,
    };
    let list = WorkspaceChannels {
        workspace_id: team(),
        categories: Vec::new(),
        channels: vec![general],
        channel_list: ChannelList::default(),
        may_create_channels: false,
        may_create_categories: false,
    };
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    e.poll(at(1));
    script.take_sent();
}

/// A mention in `channel` of `team`.
fn note(name: &str, channel: &str) -> Notification {
    Notification {
        id: id(name),
        kind: NotificationKind::Mention,
        workspace: Some(team()),
        channel: ch(channel),
        message: id(name),
        actor: ada(),
        emoji: String::new(),
        created_at_ms: 10,
        read: false,
        text: "Over to you.".into(),
        unreadable: false,
    }
}

fn thread(name: &str) -> Thread {
    Thread {
        id: ch(name),
        channel: ch("general"),
        root: Some(id(&format!("{name}-root"))),
        workspace: Some(team()),
        created_by: None,
        created_at_ms: 1,
        following: true,
    }
}

fn found(threads: Vec<Thread>) -> Result<Reply, BackendError> {
    Ok(Reply::Conversation(ConversationReply::Threads(threads)))
}

/// The lookups sent since last asked: their ids and threads.
fn lookups(script: &Script) -> Vec<(CommandId, Vec<ChannelId>)> {
    script
        .take_sent()
        .into_iter()
        .filter_map(|(id, c)| match c {
            Command::Conversation(ConversationCommand::FetchThreads { threads }) => {
                Some((id, threads))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_notification_in_an_unknown_thread_finds_its_place() {
    let (mut e, script) = signed_in();
    channels_in(&mut e, &script);
    let fetch = ReadStateIntent::FetchNotifications { kind: None };
    let Outcome::Sent(asked) = e.handle(Intent::ReadState(fetch), at(2)) else {
        panic!("sent")
    };
    script.take_sent();
    let page = NotificationsPage {
        notifications: vec![note("a", "general"), note("b", "t1"), note("c", "t1")],
        more: false,
        unread: InboxCounts::default(),
    };
    script.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::Notifications(page))),
    ));
    e.poll(at(3));
    let sent = lookups(&script);
    let [(lookup, asked)] = &sent[..] else {
        panic!("one lookup, not one per notification: {sent:?}")
    };
    assert_eq!(*asked, [ch("t1")], "each once, and no known channel");
    assert!(e.thread(ch("t1")).is_none());

    script.say(Event::Reply(*lookup, found(vec![thread("t1")])));
    let topics = e.poll(at(4)).topics;
    assert!(
        topics.contains(&Topic::Threads) && topics.contains(&Topic::Inbox),
        "{topics:?}"
    );
    let known = e.thread(ch("t1")).expect("known now");
    assert_eq!(known.channel, ch("general"), "its parent channel");
    assert!(
        e.threads().inbox().is_empty(),
        "the threads inbox is left alone"
    );

    // One not found isn't looked for again.
    let push = |name: &str, channel: &str| {
        Event::Pushed(Push::ReadState(ReadStatePush::NotificationCreated(
            Box::new(note(name, channel)),
        )))
    };
    script.say(push("d", "t2"));
    e.poll(at(5));
    let sent = lookups(&script);
    let [(lookup, _)] = &sent[..] else {
        panic!("{sent:?}")
    };
    script.say(Event::Reply(*lookup, found(Vec::new())));
    e.poll(at(6));
    script.say(push("e", "t2"));
    e.poll(at(7));
    assert!(lookups(&script).is_empty(), "not found: not asked again");
}

/// Posting follows (9.3) and the server pushes nothing for it: a thread only a lookup knows says
/// so from the send's answer.
#[test]
fn posting_in_a_thread_known_only_from_a_lookup_follows_it() {
    let (mut e, script) = signed_in();
    channels_in(&mut e, &script);
    let fetch = ReadStateIntent::FetchNotifications { kind: None };
    let Outcome::Sent(asked) = e.handle(Intent::ReadState(fetch), at(2)) else {
        panic!("sent")
    };
    script.take_sent();
    script.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::Notifications(
            NotificationsPage {
                notifications: vec![note("a", "t1")],
                more: false,
                unread: InboxCounts::default(),
            },
        ))),
    ));
    e.poll(at(2));
    let sent = lookups(&script);
    let [(lookup, _)] = &sent[..] else {
        panic!("{sent:?}")
    };
    let mut t1 = thread("t1");
    t1.following = false;
    script.say(Event::Reply(*lookup, found(vec![t1])));
    e.poll(at(3));
    script.take_sent();
    assert_eq!(e.threads().following(ch("t1")), None, "only the lookup");
    assert_eq!(e.thread(ch("t1")).map(|t| t.following), Some(false));

    let Outcome::Posted(_) = e.handle(
        Intent::Messaging(MessagingIntent::Send {
            workspace: Some(team()),
            channel: ch("t1"),
            text: "on it".into(),
            options: SendOptions::default(),
            written_at_ms: 4,
        }),
        at(4),
    ) else {
        panic!("posted")
    };
    let sent = script.take_sent();
    let [(asked, _)] = &sent[..] else {
        panic!("the reply alone: {sent:?}")
    };
    script.say(Event::Reply(
        *asked,
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("t1-1"),
            seq: 1,
            created_at_ms: 4,
            channel: ch("t1"),
            next_post_at_ms: None,
        })),
    ));
    assert!(e.poll(at(5)).topics.contains(&Topic::Threads));
    assert_eq!(e.thread(ch("t1")).map(|t| t.following), Some(true));
}

/// A server that can't look threads up, or a moment it fails: no retry
/// loop, and the person opening something hears why, then may try again.
#[test]
fn a_lookup_that_fails_says_why_and_isn_t_repeated_on_its_own() {
    let (mut e, script) = signed_in();
    let look = || Intent::Conversation(ConversationIntent::LookUpThread { thread: ch("t1") });
    assert_eq!(e.handle(look(), at(1)), Outcome::Done);
    let topics = e.poll(at(1)).topics;
    assert!(topics.contains(&Topic::Threads));
    let sent = lookups(&script);
    let [(lookup, asked)] = &sent[..] else {
        panic!("{sent:?}")
    };
    assert_eq!(*asked, [ch("t1")]);
    assert_eq!(e.thread_lookup(ch("t1")), ThreadLookup::Asking);
    // Asked for again while it is on its way: still one request.
    e.handle(look(), at(1));
    e.poll(at(1));
    assert!(lookups(&script).is_empty());

    let why: BackendError = ApiError::new(ErrorCode::Unavailable, CANT_DO_YET).into();
    script.say(Event::Reply(*lookup, Err(why.clone())));
    let topics = e.poll(at(2)).topics;
    assert!(topics.contains(&Topic::Threads), "whoever waits hears");
    assert_eq!(e.thread_lookup(ch("t1")), ThreadLookup::Failed(&why));
    e.poll(at(3));
    assert!(lookups(&script).is_empty(), "not tried again on its own");
    e.handle(look(), at(4));
    e.poll(at(4));
    assert_eq!(lookups(&script).len(), 1, "opened again: asked again");
}

/// With nobody signed in nothing is asked, and the caller is told.
#[test]
fn a_lookup_with_nobody_signed_in_is_refused() {
    let (mut e, script) = signed_in();
    e.handle(Intent::SignOut, at(1));
    e.poll(at(1));
    script.take_sent();
    let look = Intent::Conversation(ConversationIntent::LookUpThread { thread: ch("t1") });
    assert_eq!(
        e.handle(look, at(2)),
        Outcome::Refused(Refusal::NotSignedIn)
    );
    e.poll(at(2));
    assert!(lookups(&script).is_empty());
    assert_eq!(e.thread_lookup(ch("t1")), ThreadLookup::NotAsked);
}
