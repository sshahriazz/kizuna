//! C8: ids at the wire edge: out as their 16 bytes, and a bad one in is
//! an error, never an empty or guessed id.

use kizuna_client_core::backend::CategoryId;
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Any, Body};

use super::*;

/// C8: ids go out as their 16 bytes, an id that isn't there as none
/// (proto3's empty bytes), never as an empty or made-up id.
#[test]
fn ids_go_out_as_their_sixteen_bytes() {
    let text = "0192e0a0-0000-7000-8000-00000000000f";
    let category: CategoryId = Id::parse(text).unwrap();
    let create = |category| Command::CreateChannel {
        workspace: Id::from_bytes([7u8; 16]),
        name: "plans".into(),
        kind: ChannelKind::Text,
        category,
        private: false,
        topic: String::new(),
    };
    let sent = |command: &Command| {
        let Some(Body::Command(cmd)) = wire(1, None, command).body else {
            panic!("a command")
        };
        conversation::CreateChannel::decode(cmd.payload.as_slice()).unwrap()
    };
    let filed = sent(&create(Some(category)));
    assert_eq!(filed.workspace_id, [7u8; 16]);
    assert_eq!(filed.category_id, category.as_bytes());
    assert_eq!(Id::<Category>::from_wire(&filed.category_id), Ok(category));
    assert_eq!(
        Id::<Category>::from_wire(&filed.category_id)
            .unwrap()
            .to_string(),
        text
    );
    assert!(sent(&create(None)).category_id.is_empty(), "none: no bytes");
}

/// C8: an answer carrying a bad id (not 16 bytes, or nil) isn't
/// understood, whole, rather than read with the item left out or its id
/// guessed; a push with one is skipped. A missing optional id is fine.
#[test]
fn a_bad_id_is_an_error_at_the_edge() {
    use kizuna_contract_directory as directory;
    use kizuna_contract_identity::{profiles, sessions};

    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let not_understood = Err(BackendError::NotUnderstood);
    let good = [7u8; 16];
    for bad in [vec![1, 2], vec![0u8; 16], vec![7u8; 17]] {
        // A list with one bad item.
        let list = sessions::SessionList {
            sessions: vec![
                sessions::Session {
                    id: good.to_vec(),
                    ..Default::default()
                },
                sessions::Session {
                    id: bad.clone(),
                    ..Default::default()
                },
            ],
        };
        assert_eq!(
            result(
                &Command::FetchSessions,
                ok(sessions::SESSION_LIST_TYPE, list.encode_to_vec())
            ),
            not_understood
        );
        // A bad optional id (a category): not "uncategorised".
        let made = conversation::Channel {
            id: good.to_vec(),
            workspace_id: good.to_vec(),
            category_id: bad.clone(),
            ..Default::default()
        };
        let create = Command::CreateChannel {
            workspace: Id::from_bytes(good),
            name: "x".into(),
            kind: ChannelKind::Text,
            category: None,
            private: false,
            topic: String::new(),
        };
        assert_eq!(
            result(
                &create,
                ok(conversation::CHANNEL_TYPE, made.encode_to_vec())
            ),
            not_understood
        );
        // A message's own id.
        let sent = messaging::MessageSent {
            id: bad.clone(),
            seq: 1,
            ..Default::default()
        };
        let send = Command::SendMessage {
            channel: Id::from_bytes(good),
            text: "hi".into(),
        };
        assert_eq!(
            result(
                &send,
                ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
            ),
            not_understood
        );
        // Subscribed, refused.
        let done = messaging::Subscribed {
            channel_ids: vec![good.to_vec()],
            refused: vec![bad.clone()],
        };
        let subscribe = Command::SubscribeChannels {
            channels: vec![Id::from_bytes(good)],
        };
        assert_eq!(
            result(
                &subscribe,
                ok(messaging::SUBSCRIBED_TYPE, done.encode_to_vec())
            ),
            not_understood
        );
        // A page with a message by a bad author.
        let page = messaging::History {
            messages: vec![messaging::ChatMessage {
                channel_id: good.to_vec(),
                id: good.to_vec(),
                author_id: bad.clone(),
                seq: 1,
                kind: messaging::MessageKind::Default.into(),
                body: Some(messaging::Body {
                    text: "hi".into(),
                    rich: None,
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let history = Command::FetchHistory {
            channel: Id::from_bytes(good),
            anchor: HistoryAnchor::Latest,
            limit: 0,
        };
        assert_eq!(
            result(&history, ok(messaging::HISTORY_TYPE, page.encode_to_vec())),
            not_understood
        );
        // A profile, a workspace's owner.
        let found = profiles::Profiles {
            profiles: vec![profiles::Profile {
                principal_id: bad.clone(),
                ..Default::default()
            }],
        };
        let fetch = Command::FetchProfiles {
            ids: vec![Id::from_bytes(good)],
        };
        assert_eq!(
            result(&fetch, ok(profiles::PROFILES_TYPE, found.encode_to_vec())),
            not_understood
        );
        let theirs = directory::Workspace {
            id: good.to_vec(),
            owner_id: bad.clone(),
            ..Default::default()
        };
        assert_eq!(
            result(
                &Command::AcceptInvite { code: "x".into() },
                ok(directory::WORKSPACE_TYPE, theirs.encode_to_vec())
            ),
            not_understood
        );
        // A push with a bad id: skipped.
        let gone = sessions::SessionRevoked { session_id: bad };
        assert_eq!(
            pushed(sessions::SESSION_REVOKED, &gone.encode_to_vec()),
            None
        );
    }
}

/// C8 review: a Welcome naming a bad principal (not 16 bytes, or nil) is a
/// lost connection: nobody is taken as signed in, and it comes back.
#[tokio::test]
async fn a_welcome_with_a_bad_principal_is_lost() {
    use super::tests::{accept, connected, gateway, read, until, welcome, write};

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    for bad in [vec![1, 2], vec![0u8; 16]] {
        let mut ws = accept(&mut conns).await;
        assert!(matches!(read(&mut ws).await, Body::Hello(_)));
        let mut odd = welcome(25_000);
        if let Body::Welcome(w) = &mut odd {
            w.principal_id = bad;
        }
        write(&mut ws, odd).await;
        let seen = until(&mut backend, |e| {
            matches!(e, Event::Status(Status::Reconnecting { .. }))
        })
        .await;
        assert!(
            !seen
                .iter()
                .any(|e| matches!(e, Event::Welcome(_)) || connected(e)),
            "lost, not welcomed: {seen:?}"
        );
    }
    let mut ws = accept(&mut conns).await;
    assert!(matches!(read(&mut ws).await, Body::Hello(_)));
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
}
