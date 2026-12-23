//! Sending and paging (moved from `kizuna-session`, C14): optimistic
//! sends checked here first, Retry under the same id, Discard, history
//! pages, and Developer → Network.

use kizuna_client_core::backend::SendOptions;
use kizuna_client_core::backend::{
    ApiError, Channel, ChannelKind, ChannelList, ConversationReply, ErrorCode, Event,
    HistoryAnchor, MessagingReply, Network, Refusal, Reply, Simulation, WorkspaceChannels,
    WorkspaceId, messages,
};
use kizuna_client_engine::{Effect, Intent, MessagingIntent, Notice, Outcome, Topic};
use kizuna_client_store::{Delivery, MessageKey, NOT_SENT};

use crate::support::commands;
use crate::support::*;

fn team() -> WorkspaceId {
    id("team")
}

fn say(e: &mut Engine, channel: &str, text: &str) -> Outcome {
    e.handle(
        Intent::SendMessage {
            workspace: team(),
            channel: ch(channel),
            text: text.into(),
            written_at_ms: 42,
        },
        at(1),
    )
}

/// `team`'s channels as the server says them, `general` read-only.
fn read_only_general(e: &mut Engine, script: &Script) {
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
        can_post: false,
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

#[test]
fn a_send_shows_at_once_and_becomes_the_message() {
    let (mut e, script) = signed_in();
    let Outcome::Posted(local) = say(&mut e, "general", "  hi  ") else {
        panic!("posted")
    };
    let update = e.poll(at(1));
    assert_eq!(
        update.topics,
        [Topic::Outbox, Topic::Messages(ch("general"))]
    );
    assert_eq!(
        update.notices,
        [Notice::Arrived {
            channel: ch("general"),
            added: vec![MessageKey::Local(local)],
        }]
    );
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "hi"))],
        "checked: trimmed"
    );
    let shown = e.messages().outgoing_message(local).cloned().unwrap();
    assert_eq!((shown.author, shown.written_at_ms), (ada(), 42));
    assert_eq!(shown.delivery, Delivery::Sending);

    let sent = MessagingReply::MessageSent {
        id: id("m1"),
        seq: 1,
        created_at_ms: 50,
        channel: ch("general"),
        next_post_at_ms: None,
    };
    script.say(Event::Reply(1, Ok(Reply::Messaging(sent))));
    let update = e.poll(at(2));
    assert_eq!(
        update.topics,
        [Topic::Outbox, Topic::Messages(ch("general"))]
    );
    assert!(update.notices.contains(&Notice::Sent {
        channel: ch("general"),
        local,
        id: id("m1"),
    }));
    assert!(e.messages().outgoing_message(local).is_none());
}

/// A send naming no workspace (a DM's composer, S8).
fn say_anywhere(e: &mut Engine, channel: &str) -> Outcome {
    e.handle(
        Intent::Messaging(MessagingIntent::Send {
            workspace: None,
            channel: ch(channel),
            text: "hi".into(),
            options: SendOptions::default(),
            written_at_ms: 42,
        }),
        at(1),
    )
}

#[test]
fn a_send_with_no_workspace_is_checked_against_whichever_list_has_its_channel() {
    let (mut e, script) = signed_in();
    read_only_general(&mut e, &script);
    // The workspace is only a hint: #general is read-only wherever it is named.
    assert_eq!(
        say_anywhere(&mut e, "general"),
        Outcome::Refused(Refusal::Forbidden(messages::CANNOT_POST.into()))
    );
    assert!(script.take_sent().is_empty());
    // A channel no workspace lists (a DM): its rights are the server's, so it goes.
    assert!(matches!(
        say_anywhere(&mut e, "with-aiko"),
        Outcome::Posted(_)
    ));
    assert_eq!(script.take_sent().len(), 1, "sent");
}

#[test]
fn a_send_that_breaks_a_rule_is_refused_here_and_nothing_goes() {
    let (mut e, script) = signed_in();
    assert_eq!(
        say(&mut e, "general", " \n\t"),
        Outcome::Refused(Refusal::Invalid(messages::EMPTY_BODY.into()))
    );
    read_only_general(&mut e, &script);
    assert_eq!(
        say(&mut e, "general", "hi"),
        Outcome::Refused(Refusal::Forbidden(messages::CANNOT_POST.into()))
    );
    quiet(&mut e, at(2));
    assert!(script.take_sent().is_empty());

    // Live with nobody signed in: no author, nothing sent.
    let (mut e, script) = signed_out();
    assert_eq!(
        say(&mut e, "general", "hi"),
        Outcome::Refused(Refusal::NotSignedIn)
    );
    assert!(script.take_sent().is_empty());
}

#[test]
fn the_simulation_sends_as_the_mock_s_person() {
    let (mut e, _) = engine_in(connected(), Mode::Sample);
    let Outcome::Posted(local) = say(&mut e, "general", "hi") else {
        panic!("posted")
    };
    assert_eq!(
        e.messages().outgoing_message(local).map(|o| o.author),
        Some(kizuna_client_core::mock::ME_ID)
    );
}

#[test]
fn a_failed_send_is_heard_once_then_retried_under_its_id_or_discarded() {
    let (mut e, script) = signed_in();
    let Outcome::Posted(first) = say(&mut e, "general", "one") else {
        panic!("posted")
    };
    let Outcome::Posted(second) = say(&mut e, "general", "two") else {
        panic!("posted")
    };
    e.poll(at(1));
    // Not retried by the policy: failed at once.
    let refused = || Err(ApiError::new(ErrorCode::Forbidden, "down").into());
    script.say(Event::Reply(1, refused()));
    script.say(Event::Reply(2, refused()));
    let update = e.poll(at(2));
    assert_eq!(
        update.effects,
        [Effect::Announce {
            text: NOT_SENT.into(),
            urgent: false,
            connection: false
        }],
        "heard once for both"
    );
    script.take_sent();

    // Retry: the same id (the same idempotency key).
    assert_eq!(
        e.handle(Intent::RetryMessage { local: first }, at(3)),
        Outcome::Done
    );
    assert_eq!(
        e.handle(Intent::RetryMessage { local: first }, at(3)),
        Outcome::Unchanged,
        "on its way"
    );
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "one"))]
    );
    let update = e.poll(at(3));
    assert_eq!(
        update.topics,
        [Topic::Outbox, Topic::Messages(ch("general"))]
    );

    // Discard: gone, never sent.
    assert_eq!(
        e.handle(Intent::DiscardMessage { local: second }, at(4)),
        Outcome::Done
    );
    assert_eq!(e.poll(at(4)).topics, [Topic::Messages(ch("general"))]);
    assert_eq!(e.messages().outgoing(ch("general")).count(), 1);
    assert_eq!(
        e.handle(Intent::DiscardMessage { local: second }, at(5)),
        Outcome::Unchanged
    );
}

#[test]
fn a_send_refused_for_going_too_fast_says_slow_down_and_goes_again_by_itself() {
    let (mut e, script) = signed_in();
    let Outcome::Posted(local) = say(&mut e, "general", "hi") else {
        panic!("posted")
    };
    e.poll(at(1));
    script.take_sent();
    let mut refused = ApiError::new(ErrorCode::RateLimited, "Slow down.");
    refused.retry_after = Some(std::time::Duration::from_secs(2));
    script.say(Event::Reply(1, Err(refused.into())));
    let update = e.poll(at(2));
    assert_eq!(
        update.effects,
        [Effect::Announce {
            text: "Slow down. You can send again in 2 seconds.".into(),
            urgent: true,
            connection: true
        }],
        "heard once, and not as {NOT_SENT:?}"
    );
    assert_eq!(
        e.messages().outgoing_message(local).map(|o| &o.delivery),
        Some(&Delivery::Sending),
        "still on its way"
    );
    assert_eq!(update.next_wake, Some(at(2_002)));
    // When the wait is over: the same command, the same id.
    e.poll(at(2_002));
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "hi"))]
    );
    let sent = MessagingReply::MessageSent {
        id: id("m1"),
        seq: 1,
        created_at_ms: 50,
        channel: ch("general"),
        next_post_at_ms: None,
    };
    script.say(Event::Reply(1, Ok(Reply::Messaging(sent))));
    let update = e.poll(at(2_003));
    assert!(update.notices.contains(&Notice::Sent {
        channel: ch("general"),
        local,
        id: id("m1"),
    }));
    assert!(e.messages().outgoing_message(local).is_none());
}

#[test]
fn older_pages_load_on_asking_and_only_when_there_are_some() {
    let (mut e, script) = signed_in();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    let sent = script.take_sent();
    let (latest, _) = sent.last().cloned().unwrap();
    assert_eq!(
        e.handle(
            Intent::LoadOlder {
                channel: ch("general")
            },
            at(1)
        ),
        Outcome::Unchanged,
        "nothing loaded yet"
    );
    let page = kizuna_client_core::backend::History {
        messages: (5..=6)
            .map(|seq| message("general", seq, id("mei")))
            .collect(),
        more_before: true,
        more_after: false,
        last_seq: 6,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    script.say(Event::Reply(
        latest,
        Ok(Reply::Messaging(MessagingReply::History(page))),
    ));
    e.poll(at(2));
    script.take_sent();
    assert_eq!(
        e.handle(
            Intent::LoadOlder {
                channel: ch("general")
            },
            at(3)
        ),
        Outcome::Done
    );
    let update = e.poll(at(3));
    assert_eq!(
        update.topics,
        [Topic::Outbox, Topic::Messages(ch("general"))]
    );
    assert_eq!(
        script
            .take_sent()
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>(),
        [commands::history(ch("general"), HistoryAnchor::Before(5))]
    );
    assert_eq!(
        e.handle(
            Intent::JumpToPresent {
                channel: ch("general")
            },
            at(4)
        ),
        Outcome::Unchanged,
        "already at the newest"
    );
}

#[test]
fn developer_network_changes_the_connection_topic_once() {
    let mut e = Engine::new(
        Box::new(kizuna_client_core::backend::MockBackend::connected()),
        Mode::Sample,
    );
    e.poll(at(0));
    let offline = Simulation::Network(Network::Offline);
    assert_eq!(
        e.handle(
            Intent::Simulate {
                simulation: offline
            },
            at(1)
        ),
        Outcome::Done
    );
    assert_eq!(e.network(), Network::Offline);
    assert!(e.poll(at(1)).topics.contains(&Topic::Connection));
    // A live backend can't simulate.
    let (mut live, _) = signed_in();
    assert_eq!(
        live.handle(
            Intent::Simulate {
                simulation: offline
            },
            at(1)
        ),
        Outcome::Unchanged
    );
    assert_eq!(live.network(), Network::Normal);
}
