//! Notifications in threads not known yet (S10): where they happened is
//! looked for in the followed threads of their workspace, once per
//! workspace, like people's names; a thread found is known from then on
//! (the inbox names its parent channel), one not found isn't asked for
//! again until the next signed-in connection.

use kizuna_client_core::backend::conversation::limits::FOLLOWED_PAGE_MAX;
use kizuna_client_core::backend::{
    BackendError, Channel, ChannelKind, ChannelList, ConversationCommand, ConversationReply,
    FollowedThread, FollowedThreads, InboxCounts, Notification, NotificationKind,
    NotificationsPage, Push, ReadStatePush, ReadStateReply, Reply, Thread, ThreadsQuery,
    WorkspaceChannels, WorkspaceId,
};
use kizuna_client_engine::{Intent, Outcome, ReadStateIntent, Topic};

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

fn thread(name: &str) -> FollowedThread {
    FollowedThread {
        thread: Thread {
            id: ch(name),
            channel: ch("general"),
            root: Some(id(&format!("{name}-root"))),
            workspace: Some(team()),
            created_by: None,
            created_at_ms: 1,
            following: true,
        },
        reply_count: 1,
        last_reply_at_ms: 1,
        recent_authors: Vec::new(),
        last_message_seq: 1,
        last_read_seq: 0,
        unread: true,
        activity_ms: 1,
        root: None,
    }
}

fn followed(threads: Vec<FollowedThread>) -> Result<Reply, BackendError> {
    Ok(Reply::Conversation(ConversationReply::FollowedThreads(
        FollowedThreads {
            threads,
            more: false,
            unread_count: 0,
        },
    )))
}

/// The lookups sent since last asked: their ids and queries.
fn lookups(script: &Script) -> Vec<(CommandId, ThreadsQuery)> {
    script
        .take_sent()
        .into_iter()
        .filter_map(|(id, c)| match c {
            Command::Conversation(ConversationCommand::FetchFollowedThreads(q)) => Some((id, q)),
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
    let query = ThreadsQuery {
        workspace: Some(team()),
        before: None,
        limit: FOLLOWED_PAGE_MAX,
    };
    let [(lookup, q)] = &sent[..] else {
        panic!("one lookup for the workspace, not one per notification: {sent:?}")
    };
    assert_eq!(*q, query);
    assert!(e.thread(ch("t1")).is_none());

    script.say(Event::Reply(*lookup, followed(vec![thread("t1")])));
    let topics = e.poll(at(4)).topics;
    assert!(
        topics.contains(&Topic::Threads) && topics.contains(&Topic::Inbox),
        "{topics:?}"
    );
    let found = e.thread(ch("t1")).expect("known now");
    assert_eq!(found.channel, ch("general"), "its parent channel");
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
    script.say(Event::Reply(*lookup, followed(Vec::new())));
    e.poll(at(6));
    script.say(push("e", "t2"));
    e.poll(at(7));
    assert!(lookups(&script).is_empty(), "not found: not asked again");
}
