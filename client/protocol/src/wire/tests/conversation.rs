//! Channels and categories in and out of the wire.

use kizuna_client_core::backend::{
    Category, ChannelKind, ChannelList, ConversationCommand, ConversationReply,
};
use kizuna_contract_envelope::{Any, Body, Error, Message as _};

use super::*;

/// Slice 5.1: channels and categories in and out of the wire.
#[test]
fn channels_are_read_from_the_wire() {
    use kizuna_contract_conversation as conversation;

    let space = [7u8; 16];
    let (info, text) = ([1u8; 16], [2u8; 16]);
    let (rules, general, loose) = ([3u8; 16], [4u8; 16], [5u8; 16]);
    let ada = [9u8; 16];
    let wire_category = |cid: [u8; 16], name: &str, position: i32| conversation::Category {
        id: cid.to_vec(),
        workspace_id: space.to_vec(),
        name: name.into(),
        position,
    };
    let wire_channel =
        |cid: [u8; 16], category: &[u8], name: &str, position: i32| conversation::Channel {
            id: cid.to_vec(),
            workspace_id: space.to_vec(),
            kind: conversation::ChannelKind::Text.into(),
            category_id: category.to_vec(),
            name: name.into(),
            topic: String::new(),
            position,
            member_count: 3,
            is_private: false,
            created_by: ada.to_vec(),
            created_at_ms: 40,
            can_post: true,
            can_mention_everyone: false,
            ..Default::default()
        };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    // Out of order on purpose: the app keeps the sidebar's order.
    let list = conversation::Channels {
        workspace_id: space.to_vec(),
        categories: vec![
            wire_category(text, "Text channels", 1),
            wire_category(info, "Information", 0),
        ],
        channels: vec![
            wire_channel(general, &text, "general", 0),
            conversation::Channel {
                can_post: false,
                ..wire_channel(rules, &info, "rules", 0)
            },
            // No category, no creator: listed first, still kept.
            conversation::Channel {
                created_by: Vec::new(),
                kind: conversation::ChannelKind::Unspecified.into(),
                ..wire_channel(loose, &[], "loose", 0)
            },
        ],
        channel_list: conversation::ChannelList::All.into(),
        may_create_channels: false,
        may_create_categories: true,
    };
    let fetch = Command::Conversation(ConversationCommand::FetchChannels {
        workspace: id(&space),
    });
    // Not a UUID: the answer isn't understood (never a channel left out).
    let mut broken = list.clone();
    broken.channels.push(conversation::Channel {
        id: vec![1],
        ..wire_channel(loose, &[], "broken", 0)
    });
    assert_eq!(
        result(
            &fetch,
            ok(conversation::CHANNELS_TYPE, broken.encode_to_vec())
        ),
        Err(BackendError::NotUnderstood)
    );
    let Ok(Reply::Conversation(ConversationReply::Channels(got))) = result(
        &fetch,
        ok(conversation::CHANNELS_TYPE, list.encode_to_vec()),
    ) else {
        panic!("the channels")
    };
    assert_eq!(got.workspace_id, id(&space));
    assert_eq!(got.channel_list, ChannelList::All);
    assert!(!got.may_create_channels && got.may_create_categories);
    let cats: Vec<&str> = got.categories.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cats, ["Information", "Text channels"]);
    let names: Vec<&str> = got.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["loose", "rules", "general"]);
    let loose_one = &got.channels[0];
    assert_eq!(
        (
            &loose_one.category_id,
            &loose_one.created_by,
            loose_one.kind
        ),
        (&None, &None, ChannelKind::Text)
    );
    let rules_one = got.channel_named("rules").unwrap();
    assert_eq!(rules_one.category_id, Some(id(&info)));
    assert_eq!(rules_one.created_by, Some(id(&ada)));
    assert!(!rules_one.can_post);
    assert_eq!((rules_one.member_count, rules_one.created_at_ms), (3, 40));
    // A team's list, unspecified: joined.
    let Ok(Reply::Conversation(ConversationReply::Channels(team))) = result(
        &fetch,
        ok(
            conversation::CHANNELS_TYPE,
            conversation::Channels {
                workspace_id: space.to_vec(),
                ..conversation::Channels::default()
            }
            .encode_to_vec(),
        ),
    ) else {
        panic!("the channels")
    };
    assert_eq!(team.channel_list, ChannelList::Joined);
    assert!(result(&fetch, ok(conversation::CHANNEL_TYPE, Vec::new())).is_err());
    assert!(
        result(
            &fetch,
            ok(
                conversation::CHANNELS_TYPE,
                conversation::Channels::default().encode_to_vec()
            )
        )
        .is_err(),
        "no workspace"
    );

    // Created: the reply, and the push to everyone else.
    let create = Command::Conversation(ConversationCommand::CreateChannel {
        workspace: id(&space),
        name: "plan-2027".into(),
        kind: ChannelKind::Text,
        category: Some(id(&text)),
        private: false,
        topic: "Next year".into(),
        members: Vec::new(),
    });
    let made = conversation::Channel {
        topic: "Next year".into(),
        ..wire_channel([6u8; 16], &text, "plan-2027", 1)
    };
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(c))) = result(
        &create,
        ok(conversation::CHANNEL_TYPE, made.encode_to_vec()),
    ) else {
        panic!("the channel")
    };
    assert_eq!(
        (c.name.as_str(), c.topic.as_str(), c.position, c.category_id),
        ("plan-2027", "Next year", 1, Some(id(&text)))
    );
    assert!(result(&create, ok(conversation::CATEGORY_TYPE, Vec::new())).is_err());
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: conversation::NO_CHANNELS.into(),
        ..Error::default()
    }));
    assert_eq!(
        result(&create, refused),
        forbidden(conversation::NO_CHANNELS)
    );
    let push = conversation::ChannelCreated {
        channel: Some(made),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(conversation::CHANNEL_CREATED, &push),
        Some(Push::ChannelCreated(c))
    );
    assert_eq!(pushed(conversation::CHANNEL_CREATED, b"\xff"), None);
    assert_eq!(
        pushed(
            conversation::CHANNEL_CREATED,
            &conversation::ChannelCreated::default().encode_to_vec()
        ),
        None,
        "no channel"
    );

    let new_category = Command::Conversation(ConversationCommand::CreateCategory {
        workspace: id(&space),
        name: "Projects".into(),
    });
    let projects = wire_category([8u8; 16], "Projects", 2);
    let Ok(Reply::Conversation(ConversationReply::CategoryCreated(p))) = result(
        &new_category,
        ok(conversation::CATEGORY_TYPE, projects.encode_to_vec()),
    ) else {
        panic!("the category")
    };
    assert_eq!(
        p,
        Category {
            id: id(&[8u8; 16]),
            workspace_id: id(&space),
            name: "Projects".into(),
            position: 2,
        }
    );
    let push = conversation::CategoryCreated {
        category: Some(projects),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(conversation::CATEGORY_CREATED, &push),
        Some(Push::CategoryCreated(p))
    );

    // On the wire, as the gateway expects.
    let Some(Body::Command(cmd)) = wire(8, None, &fetch).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::FETCH_CHANNELS);
    assert_eq!(
        conversation::FetchChannels::decode(cmd.payload.as_slice())
            .unwrap()
            .workspace_id,
        space.to_vec()
    );
    let Some(Body::Command(cmd)) = wire(9, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::CREATE_CHANNEL);
    let asked = conversation::CreateChannel::decode(cmd.payload.as_slice()).unwrap();
    assert_eq!(
        asked,
        conversation::CreateChannel {
            workspace_id: space.to_vec(),
            name: "plan-2027".into(),
            kind: conversation::ChannelKind::Text.into(),
            category_id: text.to_vec(),
            private: false,
            topic: "Next year".into(),
            member_ids: Vec::new(),
        }
    );
    // No category: empty bytes.
    let loose_create = Command::Conversation(ConversationCommand::CreateChannel {
        workspace: id(&space),
        name: "ideas".into(),
        kind: ChannelKind::Forum,
        category: None,
        private: true,
        topic: String::new(),
        members: Vec::new(),
    });
    let Some(Body::Command(cmd)) = wire(10, None, &loose_create).body else {
        panic!("a command")
    };
    let asked = conversation::CreateChannel::decode(cmd.payload.as_slice()).unwrap();
    assert!(asked.category_id.is_empty() && asked.private);
    assert_eq!(asked.kind(), conversation::ChannelKind::Forum);
    let Some(Body::Command(cmd)) = wire(11, None, &new_category).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::CREATE_CATEGORY);
    let asked = conversation::CreateCategory::decode(cmd.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.workspace_id, asked.name.as_str()),
        (space.to_vec(), "Projects")
    );
}
