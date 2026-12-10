//! A channel's settings, joining, details, the channels two people share
//! and search, in and out of the wire (C21).

use kizuna_client_core::backend::{
    Channel, ChannelChange, ChannelDetails, ChannelGone, ChannelKind, ChannelPlace, ChannelUpdate,
    ConversationCommand, ConversationReply, PlacedChannel,
};
use kizuna_contract_conversation::{self as conversation, details, joining, search, settings};
use kizuna_contract_envelope::Message as _;

use super::*;

const SPACE: [u8; 16] = [7; 16];
const GENERAL: [u8; 16] = [4; 16];
const RULES: [u8; 16] = [3; 16];
const INFO: [u8; 16] = [1; 16];

fn conv(command: ConversationCommand) -> Command {
    Command::Conversation(command)
}

/// #general as the server sends it: joined, hidden, slow.
fn wire_general() -> conversation::Channel {
    conversation::Channel {
        id: GENERAL.to_vec(),
        workspace_id: SPACE.to_vec(),
        kind: conversation::ChannelKind::Text.into(),
        name: "general".into(),
        member_count: 3,
        can_post: true,
        can_mention_everyone: true,
        joined: true,
        hidden: true,
        slowmode_seconds: 30,
        ..Default::default()
    }
}

/// #general as the app keeps it.
fn app_general() -> Channel {
    Channel {
        id: id(&GENERAL),
        workspace_id: id(&SPACE),
        kind: ChannelKind::Text,
        category_id: None,
        name: "general".into(),
        topic: String::new(),
        position: 0,
        member_count: 3,
        is_private: false,
        created_by: None,
        created_at_ms: 0,
        can_post: true,
        can_mention_everyone: true,
        joined: true,
        hidden: true,
        slowmode_seconds: 30,
    }
}

#[test]
fn a_settings_change_goes_out_and_comes_back() {
    let mut change = ChannelChange::of(id(&GENERAL));
    change.topic = Some("Say hi".into());
    change.place = Some(ChannelPlace {
        category: None,
        position: 2,
    });
    change.slowmode_seconds = Some(0);
    let update = conv(ConversationCommand::UpdateChannel(change));
    let asked: settings::UpdateChannel = sent(&update, settings::UPDATE_CHANNEL);
    assert_eq!(
        asked,
        settings::UpdateChannel {
            channel_id: GENERAL.to_vec(),
            name: None,
            topic: Some("Say hi".into()),
            place: Some(settings::ChannelPlace {
                category_id: Vec::new(),
                position: 2,
            }),
            slowmode_seconds: Some(0),
        },
        "unset stays unset; 0 turns slow mode off"
    );

    let now = settings::ChannelUpdated {
        workspace_id: SPACE.to_vec(),
        channel_id: GENERAL.to_vec(),
        name: "general".into(),
        topic: "Say hi".into(),
        places: vec![
            settings::PlacedChannel {
                channel_id: GENERAL.to_vec(),
                category_id: Vec::new(),
                position: 2,
            },
            settings::PlacedChannel {
                channel_id: RULES.to_vec(),
                category_id: INFO.to_vec(),
                position: 0,
            },
        ],
        slowmode_seconds: 0,
    };
    let want = ChannelUpdate {
        workspace: id(&SPACE),
        channel: id(&GENERAL),
        name: "general".into(),
        topic: "Say hi".into(),
        places: vec![
            PlacedChannel {
                channel: id(&GENERAL),
                category: None,
                position: 2,
            },
            PlacedChannel {
                channel: id(&RULES),
                category: Some(id(&INFO)),
                position: 0,
            },
        ],
        slowmode_seconds: 0,
    };
    assert_eq!(
        result(&update, yes(settings::CHANNEL_UPDATED_TYPE, &now)),
        Ok(Reply::Conversation(ConversationReply::ChannelUpdated(
            want.clone()
        )))
    );
    assert_eq!(
        result(&update, yes(conversation::CHANNEL_TYPE, &now)),
        Err(BackendError::NotUnderstood),
        "another type"
    );
    assert_eq!(
        pushed(settings::CHANNEL_UPDATED, &now.encode_to_vec()),
        Some(Push::ChannelUpdated(want))
    );
    let mut bad = now;
    bad.places[1].category_id = vec![1, 2];
    assert_eq!(
        pushed(settings::CHANNEL_UPDATED, &bad.encode_to_vec()),
        None
    );

    let archive = conv(ConversationCommand::ArchiveChannel {
        channel: id(&RULES),
    });
    let asked: settings::ArchiveChannel = sent(&archive, settings::ARCHIVE_CHANNEL);
    assert_eq!(asked.channel_id, RULES.to_vec());
    let gone = settings::ChannelArchived {
        workspace_id: SPACE.to_vec(),
        channel_id: RULES.to_vec(),
    };
    let want = ChannelGone {
        workspace: id(&SPACE),
        channel: id(&RULES),
    };
    assert_eq!(
        result(&archive, yes(settings::CHANNEL_ARCHIVED_TYPE, &gone)),
        Ok(Reply::Conversation(ConversationReply::ChannelArchived(
            want
        )))
    );
    assert_eq!(
        pushed(settings::CHANNEL_ARCHIVED, &gone.encode_to_vec()),
        Some(Push::ChannelArchived(want))
    );
    assert_eq!(
        result(&archive, Some(reply_error(settings::NO_MANAGE))),
        forbidden(settings::NO_MANAGE)
    );
}

/// The server's `FORBIDDEN` frame, in `why`.
fn reply_error(why: &str) -> reply::Result {
    reply::Result::Error(kizuna_contract_envelope::Error {
        code: ErrorCode::Forbidden.into(),
        message: why.into(),
        ..kizuna_contract_envelope::Error::default()
    })
}

#[test]
fn joining_leaving_and_hiding_answer_with_the_channel() {
    let general = app_general();
    for (command, r#type) in [
        (
            ConversationCommand::JoinChannel {
                channel: id(&GENERAL),
            },
            joining::JOIN_CHANNEL,
        ),
        (
            ConversationCommand::LeaveChannel {
                channel: id(&GENERAL),
            },
            joining::LEAVE_CHANNEL,
        ),
        (
            ConversationCommand::HideChannel {
                channel: id(&GENERAL),
                hidden: true,
            },
            joining::HIDE_CHANNEL,
        ),
    ] {
        let command = conv(command);
        assert_eq!(super::super::request(&command).r#type, r#type);
        assert_eq!(
            result(&command, yes(conversation::CHANNEL_TYPE, &wire_general())),
            Ok(Reply::Conversation(ConversationReply::Membership(
                general.clone()
            )))
        );
    }
    let hide = conv(ConversationCommand::HideChannel {
        channel: id(&GENERAL),
        hidden: false,
    });
    let asked: joining::HideChannel = sent(&hide, joining::HIDE_CHANNEL);
    assert_eq!((asked.channel_id, asked.hidden), (GENERAL.to_vec(), false));
    assert!(general.joined && general.hidden && general.can_mention_everyone);
    assert_eq!(general.slowmode_seconds, 30);
    let push = wire_general().encode_to_vec();
    assert_eq!(
        pushed(joining::CHANNEL_MEMBER_ADDED, &push),
        Some(Push::ChannelJoined(general.clone()))
    );
    assert_eq!(
        pushed(joining::CHANNEL_MEMBER_REMOVED, &push),
        Some(Push::ChannelLeft(general.clone()))
    );
    assert_eq!(
        pushed(joining::CHANNEL_HIDDEN, &push),
        Some(Push::ChannelHidden(general.clone()))
    );
    assert_eq!(pushed(joining::CHANNEL_HIDDEN, b"\xff"), None);

    let browse = conv(ConversationCommand::BrowseChannels {
        workspace: id(&SPACE),
        query: "gen".into(),
    });
    let asked: joining::BrowseChannels = sent(&browse, joining::BROWSE_CHANNELS);
    assert_eq!(
        (asked.workspace_id, asked.query.as_str()),
        (SPACE.to_vec(), "gen")
    );
    let list = joining::BrowsedChannels {
        workspace_id: SPACE.to_vec(),
        channels: vec![wire_general()],
    };
    assert_eq!(
        result(&browse, yes(joining::BROWSED_CHANNELS_TYPE, &list)),
        Ok(Reply::Conversation(ConversationReply::Browsed {
            workspace: id(&SPACE),
            channels: vec![general],
        }))
    );
}

#[test]
fn details_common_channels_and_matches_are_read() {
    let general = app_general();
    let ask = conv(ConversationCommand::FetchChannelDetails {
        channel: id(&GENERAL),
    });
    let asked: details::FetchChannelDetails = sent(&ask, details::FETCH_CHANNEL_DETAILS);
    assert_eq!(asked.channel_id, GENERAL.to_vec());
    let about = details::ChannelDetails {
        channel: Some(wire_general()),
        created_by_name: "Ada".into(),
        can_manage: true,
        everyone: false,
        member_ids: vec![[9; 16].to_vec()],
        next_post_at_ms: 0,
    };
    assert_eq!(
        result(&ask, yes(details::CHANNEL_DETAILS_TYPE, &about)),
        Ok(Reply::Conversation(ConversationReply::Details(Box::new(
            ChannelDetails {
                channel: general.clone(),
                created_by_name: "Ada".into(),
                can_manage: true,
                everyone: false,
                members: vec![id(&[9; 16])],
                next_post_at_ms: None,
            }
        ))))
    );
    let Ok(Reply::Conversation(ConversationReply::Details(slow))) = result(
        &ask,
        yes(
            details::CHANNEL_DETAILS_TYPE,
            &details::ChannelDetails {
                next_post_at_ms: 90,
                ..about.clone()
            },
        ),
    ) else {
        panic!("details")
    };
    assert_eq!(slow.next_post_at_ms, Some(90));
    assert_eq!(
        result(
            &ask,
            yes(
                details::CHANNEL_DETAILS_TYPE,
                &details::ChannelDetails {
                    channel: None,
                    ..about
                }
            )
        ),
        Err(BackendError::NotUnderstood),
        "no channel"
    );

    let common = conv(ConversationCommand::FetchCommonChannels {
        workspace: id(&SPACE),
        person: id(&[9; 16]),
    });
    let asked: conversation::FetchCommonChannels =
        sent(&common, conversation::FETCH_COMMON_CHANNELS);
    assert_eq!(asked.principal_id, [9; 16].to_vec());
    assert_eq!(
        result(
            &common,
            yes(
                conversation::COMMON_CHANNELS_TYPE,
                &conversation::CommonChannels {
                    channel_ids: vec![RULES.to_vec(), GENERAL.to_vec()],
                }
            )
        ),
        Ok(Reply::Conversation(ConversationReply::CommonChannels(
            vec![id(&RULES), id(&GENERAL)]
        )))
    );

    let find = conv(ConversationCommand::SearchChannels {
        query: "#gen".into(),
        workspace: None,
        limit: 5,
    });
    let asked: search::SearchChannels = sent(&find, search::SEARCH_CHANNELS);
    assert_eq!(
        asked,
        search::SearchChannels {
            query: "#gen".into(),
            workspace_id: Vec::new(),
            limit: 5,
        },
        "every workspace: empty bytes"
    );
    assert_eq!(
        result(
            &find,
            yes(
                search::CHANNEL_MATCHES_TYPE,
                &search::ChannelMatches {
                    channels: vec![wire_general()],
                }
            )
        ),
        Ok(Reply::Conversation(ConversationReply::ChannelMatches(
            vec![general]
        )))
    );
}
