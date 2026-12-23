//! Conversation (C21), scripted: a channel's settings, archiving,
//! joining, leaving and hiding, its details, browsing and search. Each
//! intent sends the command spelled out here, checked first by the
//! contract's rules where it has one; each answer and push marks exactly
//! the topics whose state it changed.

use kizuna_client_core::backend::conversation::limits;
use kizuna_client_core::backend::{
    BackendError, Channel, ChannelChange, ChannelDetails, ChannelGone, ChannelKind, ChannelList,
    ChannelUpdate, ConversationCommand, ConversationReply, Push, Refusal, Reply, WorkspaceChannels,
    WorkspaceId,
};
use kizuna_client_engine::{ConversationIntent, Intent, Notice, Outcome, Topic};

use crate::support::*;

mod forum_refetch;
mod forum_tags;
mod talk;
mod threads;

fn conversation(intent: ConversationIntent) -> Intent {
    Intent::Conversation(intent)
}

fn answer(r: ConversationReply) -> Result<Reply, BackendError> {
    Ok(Reply::Conversation(r))
}

fn team() -> WorkspaceId {
    id("team")
}

fn channel(name: &str, position: i32) -> Channel {
    Channel {
        id: ch(name),
        workspace_id: team(),
        kind: ChannelKind::Text,
        category_id: None,
        name: name.into(),
        topic: String::new(),
        position,
        member_count: 3,
        is_private: false,
        created_by: None,
        created_at_ms: 1,
        can_post: true,
        can_mention_everyone: false,
        joined: true,
        hidden: false,
        slowmode_seconds: 0,
    }
}

fn names(e: &Engine) -> Vec<String> {
    e.channels()
        .get(team())
        .map(|l| l.channels.iter().map(|c| c.name.clone()).collect())
        .unwrap_or_default()
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

/// Signed in; `team`'s list (a team's: joined channels) is `channels`.
fn listed(channels: Vec<Channel>) -> (Engine, Script) {
    let (mut e, script) = signed_in();
    let Outcome::Sent(fetch) = e.handle(Intent::FetchChannels { workspace: team() }, at(1)) else {
        panic!("sent")
    };
    let mut list = WorkspaceChannels {
        workspace_id: team(),
        categories: Vec::new(),
        channels,
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: true,
    };
    list.sort();
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::Channels(list)),
    ));
    e.poll(at(1));
    script.take_sent();
    (e, script)
}

#[test]
fn settings_change_by_their_answer_and_archiving_takes_a_channel_off() {
    let (mut e, script) = listed(vec![channel("general", 0), channel("random", 1)]);
    let mut bad = ChannelChange::of(ch("random"));
    bad.slowmode_seconds = Some(7);
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::UpdateChannel { change: bad }),
            at(2)
        ),
        Outcome::Refused(Refusal::Invalid(limits::BAD_SLOWMODE.into()))
    );
    assert!(script.take_sent().is_empty(), "nothing went");
    let mut change = ChannelChange::of(ch("random"));
    change.name = Some("aaa".into());
    let Outcome::Sent(update) = e.handle(
        conversation(ConversationIntent::UpdateChannel {
            change: change.clone(),
        }),
        at(2),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::UpdateChannel(change))
    );
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    let renamed = ChannelUpdate {
        workspace: team(),
        channel: ch("random"),
        name: "aaa".into(),
        topic: String::new(),
        places: Vec::new(),
        slowmode_seconds: 0,
    };
    script.say(Event::Reply(
        update,
        answer(ConversationReply::ChannelUpdated(renamed.clone())),
    ));
    let polled = e.poll(at(3));
    assert_eq!(polled.topics, [Topic::Outbox, Topic::Channels(team())]);
    assert!(
        polled
            .notices
            .iter()
            .any(|n| matches!(n, Notice::Replied(id, Ok(_)) if *id == update))
    );
    assert_eq!(names(&e), ["general", "aaa"]);
    // From another device: the same again changes nothing.
    script.say(Event::Pushed(Push::ChannelUpdated(renamed)));
    assert!(e.poll(at(3)).topics.is_empty());

    // Archived (keyed: its answer, or someone else's push).
    let Outcome::Sent(_) = e.handle(
        conversation(ConversationIntent::ArchiveChannel {
            channel: ch("random"),
        }),
        at(4),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::ArchiveChannel {
            channel: ch("random")
        })
    );
    e.poll(at(4));
    script.say(Event::Pushed(Push::ChannelArchived(ChannelGone {
        workspace: team(),
        channel: ch("random"),
    })));
    assert_eq!(e.poll(at(5)).topics, [Topic::Channels(team())]);
    assert_eq!(names(&e), ["general"]);
}

#[test]
fn joining_leaving_and_details_say_how_the_person_sees_a_channel() {
    let (mut e, script) = listed(vec![channel("general", 0)]);
    // Browsing answers with the reply alone: nothing kept.
    let Outcome::Sent(browse) = e.handle(
        conversation(ConversationIntent::BrowseChannels {
            workspace: team(),
            query: "ran".into(),
        }),
        at(2),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::BrowseChannels {
            workspace: team(),
            query: "ran".into(),
        })
    );
    let unjoined = Channel {
        joined: false,
        ..channel("random", 1)
    };
    script.say(Event::Reply(
        browse,
        answer(ConversationReply::Browsed {
            workspace: team(),
            channels: vec![unjoined.clone()],
        }),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::BrowseChannels {
                workspace: team(),
                query: "x".repeat(limits::BROWSE_QUERY_MAX + 1),
            }),
            at(2)
        ),
        Outcome::Refused(Refusal::Invalid(limits::BROWSE_QUERY_TOO_LONG.into()))
    );

    // Joined: listed once answered.
    let Outcome::Sent(join) = e.handle(
        conversation(ConversationIntent::JoinChannel {
            channel: ch("random"),
        }),
        at(3),
    ) else {
        panic!("sent")
    };
    sent_one(&script);
    e.poll(at(3));
    script.say(Event::Reply(
        join,
        answer(ConversationReply::Membership(channel("random", 1))),
    ));
    assert_eq!(
        e.poll(at(4)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    assert_eq!(names(&e), ["general", "random"]);
    // Left on another device: off.
    script.say(Event::Pushed(Push::ChannelLeft(unjoined)));
    assert_eq!(e.poll(at(5)).topics, [Topic::Channels(team())]);
    assert_eq!(names(&e), ["general"]);

    // Details: the person's view of it now, kept where it is listed.
    let Outcome::Sent(details) = e.handle(
        conversation(ConversationIntent::FetchChannelDetails {
            channel: ch("general"),
        }),
        at(6),
    ) else {
        panic!("sent")
    };
    sent_one(&script);
    e.poll(at(6));
    let slow = Channel {
        slowmode_seconds: 30,
        ..channel("general", 0)
    };
    script.say(Event::Reply(
        details,
        answer(ConversationReply::Details(Box::new(ChannelDetails {
            channel: slow,
            created_by_name: "Ada".into(),
            can_manage: true,
            everyone: true,
            members: Vec::new(),
            next_post_at_ms: None,
        }))),
    ));
    assert_eq!(
        e.poll(at(7)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    let general = e
        .channels()
        .get(team())
        .and_then(|l| l.channel(ch("general")));
    assert_eq!(general.map(|c| c.slowmode_seconds), Some(30));

    // Search: checked, then the reply alone.
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::SearchChannels {
                query: "x".repeat(limits::SEARCH_QUERY_MAX + 1),
                workspace: None,
                limit: 0,
            }),
            at(8)
        ),
        Outcome::Refused(Refusal::Invalid(limits::SEARCH_TOO_LONG.into()))
    );
    let Outcome::Sent(_) = e.handle(
        conversation(ConversationIntent::FetchCommonChannels {
            workspace: team(),
            person: id("mei"),
        }),
        at(8),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::FetchCommonChannels {
            workspace: team(),
            person: id("mei"),
        })
    );
}

#[test]
fn hiding_keeps_a_community_s_channel_listed() {
    let (mut e, script) = signed_in();
    let Outcome::Sent(fetch) = e.handle(Intent::FetchChannels { workspace: team() }, at(1)) else {
        panic!("sent")
    };
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::Channels(WorkspaceChannels {
            workspace_id: team(),
            categories: Vec::new(),
            channels: vec![channel("general", 0), channel("rules", 1)],
            channel_list: ChannelList::All,
            may_create_channels: false,
            may_create_categories: false,
        })),
    ));
    e.poll(at(1));
    script.take_sent();
    let Outcome::Sent(hide) = e.handle(
        conversation(ConversationIntent::HideChannel {
            channel: ch("rules"),
            hidden: true,
        }),
        at(2),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::HideChannel {
            channel: ch("rules"),
            hidden: true,
        })
    );
    e.poll(at(2));
    let hidden = Channel {
        hidden: true,
        ..channel("rules", 1)
    };
    script.say(Event::Reply(
        hide,
        answer(ConversationReply::Membership(hidden.clone())),
    ));
    assert_eq!(
        e.poll(at(3)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    assert_eq!(names(&e), ["general", "rules"], "still listed");
    let list = e.channels().get(team()).expect("listed");
    assert!(list.channel(ch("rules")).is_some_and(|c| c.hidden));
    // Pushed from another device: the same, nothing changes.
    script.say(Event::Pushed(Push::ChannelHidden(hidden)));
    assert!(e.poll(at(4)).topics.is_empty());
}
