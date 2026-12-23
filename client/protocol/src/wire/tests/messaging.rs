//! Subscribing, sending, history and what's pushed, in and out of the
//! wire.

use kizuna_client_core::backend::{
    ChannelHead, ChatMessage, History, HistoryAnchor, IdempotencyKey, MessageKind,
    MessagingCommand, MessagingReply, SendOptions,
};
use kizuna_contract_envelope::{Any, Body, Error, Message as _};

use super::*;

#[test]
fn messages_are_read_from_the_wire() {
    use kizuna_contract_messaging as messaging;

    let (space, general, other) = ([7u8; 16], [4u8; 16], [5u8; 16]);
    let (ada, message) = ([9u8; 16], [3u8; 16]);
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };

    // Subscribing: the channels go as bytes; the answer keeps the order.
    let subscribe = Command::Messaging(MessagingCommand::SubscribeChannels {
        channels: vec![id(&general), id(&other)],
    });
    let Some(Body::Command(cmd)) = wire(1, None, &subscribe).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, messaging::SUBSCRIBE_CHANNELS);
    assert_eq!(
        messaging::SubscribeChannels::decode(cmd.payload.as_slice())
            .unwrap()
            .channel_ids,
        [general.to_vec(), other.to_vec()]
    );
    let done = messaging::Subscribed {
        channel_ids: vec![general.to_vec()],
        refused: vec![other.to_vec()],
    };
    assert_eq!(
        result(
            &subscribe,
            ok(messaging::SUBSCRIBED_TYPE, done.encode_to_vec())
        ),
        Ok(Reply::Messaging(MessagingReply::Subscribed {
            channels: vec![id(&general)],
            refused: vec![id(&other)],
        }))
    );
    let broken = messaging::Subscribed {
        channel_ids: vec![general.to_vec(), vec![1]],
        ..done
    };
    assert_eq!(
        result(
            &subscribe,
            ok(messaging::SUBSCRIBED_TYPE, broken.encode_to_vec())
        ),
        Err(BackendError::NotUnderstood),
        "a malformed id is never skipped"
    );
    assert!(result(&subscribe, ok(messaging::MESSAGE_SENT_TYPE, Vec::new())).is_err());

    // Sending: the body, as typed (the server trims it too).
    let send = Command::Messaging(MessagingCommand::SendMessage {
        channel: id(&general),
        text: "hello\nthere".into(),
        options: SendOptions::default(),
    });
    let Some(Body::Command(cmd)) = wire(2, Some(vec![1, 2]), &send).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, messaging::SEND_MESSAGE);
    assert_eq!(cmd.idempotency_key, [1, 2]);
    assert_eq!(
        messaging::SendMessage::decode(cmd.payload.as_slice()).unwrap(),
        messaging::SendMessage {
            channel_id: general.to_vec(),
            body: Some(messaging::Body {
                text: "hello\nthere".into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        }
    );
    let sent = messaging::MessageSent {
        id: message.to_vec(),
        seq: 42,
        created_at_ms: 1_700,
        channel_id: Vec::new(),
        ..messaging::MessageSent::default()
    };
    assert_eq!(
        result(
            &send,
            ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
        ),
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id(&message),
            seq: 42,
            created_at_ms: 1_700,
            channel: id(&general),
            next_post_at_ms: None,
        }))
    );
    assert!(
        result(
            &send,
            ok(
                messaging::MESSAGE_SENT_TYPE,
                messaging::MessageSent::default().encode_to_vec()
            )
        )
        .is_err(),
        "no id"
    );
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: messaging::CANNOT_POST.into(),
        ..Error::default()
    }));
    assert_eq!(result(&send, refused), forbidden(messaging::CANNOT_POST));

    // Posted: a person's text, and a system message.
    let posted = |m: messaging::ChatMessage| {
        pushed(
            messaging::MESSAGE_POSTED,
            &messaging::MessagePosted {
                message: Some(m),
                quoted: None,
            }
            .encode_to_vec(),
        )
    };
    let wire_message = messaging::ChatMessage {
        channel_id: general.to_vec(),
        id: message.to_vec(),
        seq: 42,
        author_id: ada.to_vec(),
        kind: messaging::MessageKind::Default.into(),
        body: Some(messaging::Body {
            text: "hi".into(),
            rich: None,
        }),
        system: None,
        created_at_ms: 1_700,
        unreadable: false,
        ..messaging::ChatMessage::default()
    };
    assert_eq!(
        posted(wire_message.clone()),
        Some(Push::MessagePosted(
            Box::new(ChatMessage::new(
                id(&general),
                id(&message),
                42,
                id(&ada),
                MessageKind::Text("hi".into()),
                1_700,
            )),
            None
        ))
    );
    let joined = messaging::ChatMessage {
        kind: messaging::MessageKind::System.into(),
        body: None,
        system: Some(messaging::SystemEvent {
            event: Some(messaging::system_event::Event::Joined(messaging::Joined {})),
        }),
        ..wire_message.clone()
    };
    assert!(matches!(
        posted(joined),
        Some(Push::MessagePosted(m, None)) if m.kind == MessageKind::Joined
    ));
    // Your own copy names your send (O7); a key of another length is none.
    let send_key = |key: &[u8]| match posted(messaging::ChatMessage {
        idempotency_key: key.to_vec(),
        ..wire_message.clone()
    }) {
        Some(Push::MessagePosted(m, _)) => m.send_key,
        other => panic!("posted, got {other:?}"),
    };
    assert_eq!(send_key(&[6; 16]), Some(IdempotencyKey([6; 16])));
    assert_eq!(send_key(&[6; 3]), None);
    // What this build can't show is skipped.
    for unknown in [
        messaging::ChatMessage {
            kind: messaging::MessageKind::Unspecified.into(),
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            body: None,
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            kind: messaging::MessageKind::System.into(),
            system: Some(messaging::SystemEvent::default()),
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            author_id: Vec::new(),
            ..wire_message
        },
    ] {
        assert_eq!(posted(unknown), None);
    }
    assert_eq!(pushed(messaging::MESSAGE_POSTED, b"\xff"), None);

    // A channel moved on.
    let head = messaging::ChannelHeadAdvanced {
        workspace_id: space.to_vec(),
        channel_id: general.to_vec(),
        last_seq: 43,
        last_message_seq: 42,
        last_message_id: message.to_vec(),
        last_message_at_ms: 1_700,
        pin_count: 0,
    };
    assert_eq!(
        pushed(messaging::CHANNEL_HEAD_ADVANCED, &head.encode_to_vec()),
        Some(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: Some(id(&space)),
            channel_id: id(&general),
            last_seq: 43,
            last_message_seq: 42,
            last_message_id: Some(id(&message)),
            last_message_at_ms: 1_700,
            pin_count: 0,
        }))
    );
    // A DM's (or group DM's) head: no workspace, empty on the wire.
    let dm = messaging::ChannelHeadAdvanced {
        workspace_id: Vec::new(),
        ..head
    };
    assert_eq!(
        pushed(messaging::CHANNEL_HEAD_ADVANCED, &dm.encode_to_vec()),
        Some(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: None,
            channel_id: id(&general),
            last_seq: 43,
            last_message_seq: 42,
            last_message_id: Some(id(&message)),
            last_message_at_ms: 1_700,
            pin_count: 0,
        }))
    );
}

#[test]
fn history_is_asked_for_and_read_from_the_wire() {
    use kizuna_contract_messaging as messaging;
    use messaging::fetch_history::Anchor;

    let (general, message, ada) = ([1u8; 16], [3u8; 16], [9u8; 16]);
    // Every anchor, as the server reads it.
    for (anchor, wire_anchor) in [
        (HistoryAnchor::Latest, Anchor::Latest(messaging::Latest {})),
        (HistoryAnchor::Before(40), Anchor::BeforeSeq(40)),
        (HistoryAnchor::After(41), Anchor::AfterSeq(41)),
        (HistoryAnchor::AroundSeq(42), Anchor::AroundSeq(42)),
        (
            HistoryAnchor::AroundId(id(&message)),
            Anchor::AroundId(message.to_vec()),
        ),
    ] {
        let fetch = Command::Messaging(MessagingCommand::FetchHistory {
            channel: id(&general),
            anchor,
            limit: 50,
        });
        let Some(Body::Command(cmd)) = wire(4, None, &fetch).body else {
            panic!("a command")
        };
        assert_eq!(cmd.r#type, messaging::FETCH_HISTORY);
        assert_eq!(
            messaging::FetchHistory::decode(cmd.payload.as_slice()).unwrap(),
            messaging::FetchHistory {
                channel_id: general.to_vec(),
                anchor: Some(wire_anchor),
                limit: 50,
            }
        );
    }

    // A page: a message, one whose key is gone, and one this build can't
    // show (skipped).
    let fetch = Command::Messaging(MessagingCommand::FetchHistory {
        channel: id(&general),
        anchor: HistoryAnchor::Latest,
        limit: 0,
    });
    let said = messaging::ChatMessage {
        channel_id: general.to_vec(),
        id: message.to_vec(),
        seq: 7,
        author_id: ada.to_vec(),
        kind: messaging::MessageKind::Default.into(),
        body: Some(messaging::Body {
            text: "hi".into(),
            rich: None,
        }),
        system: None,
        created_at_ms: 1_700,
        unreadable: false,
        ..messaging::ChatMessage::default()
    };
    let page = messaging::History {
        messages: vec![
            said.clone(),
            messaging::ChatMessage {
                seq: 8,
                body: None,
                unreadable: true,
                ..said.clone()
            },
            messaging::ChatMessage {
                seq: 9,
                kind: messaging::MessageKind::Unspecified.into(),
                ..said
            },
        ],
        more_before: true,
        more_after: false,
        last_seq: 9,
        quoted: Vec::new(),
        threads: Vec::new(),
        // G37: which of them you saved, done ones too.
        saved: vec![messaging::SavedItem {
            channel_id: general.to_vec(),
            message_id: message.to_vec(),
            done_at_ms: 1_900,
            saved_at_ms: 1_800,
            ..messaging::SavedItem::default()
        }],
        // G107: which of its threads you follow, by their roots.
        followed: vec![message.to_vec()],
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let message_at = |seq: u64, kind: MessageKind| {
        ChatMessage::new(id(&general), id(&message), seq, id(&ada), kind, 1_700)
    };
    assert_eq!(
        result(&fetch, ok(messaging::HISTORY_TYPE, page.encode_to_vec())),
        Ok(Reply::Messaging(MessagingReply::History(History {
            messages: vec![
                message_at(7, MessageKind::Text("hi".into())),
                message_at(8, MessageKind::Unreadable),
            ],
            more_before: true,
            more_after: false,
            last_seq: 9,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: vec![kizuna_client_core::backend::SavedItem {
                channel: id(&general),
                message: id(&message),
                remind_at_ms: None,
                reminded_at_ms: None,
                done_at_ms: Some(1_900),
                saved_at_ms: 1_800,
            }],
            followed: vec![id(&message)],
        })))
    );
    assert!(result(&fetch, ok(messaging::SUBSCRIBED_TYPE, Vec::new())).is_err());
}
