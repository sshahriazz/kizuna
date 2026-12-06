//! Read state on the wire (slice 8.3): a mention reaches every session of
//! the person mentioned, and read on A clears the badge on B.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate as readstate;

use super::*;

/// The next `readstate.read_state_updated`, skipping other events.
async fn next_read_state(ws: &mut Client) -> readstate::ReadState {
    for _ in 0..10 {
        let e = next_event(ws).await;
        if e.r#type == readstate::READ_STATE_UPDATED {
            let mut s = readstate::ReadStates::decode(e.payload.as_slice()).unwrap();
            assert_eq!(s.states.len(), 1);
            return s.states.remove(0);
        }
    }
    panic!("no read state update");
}

#[tokio::test]
async fn a_mention_reaches_every_session_and_read_on_one_clears_the_others() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let ada_phone = node.sign_in_admin("ada", "Ada's phone").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut on_mac, _) = node.open_as(&ada.token).await;
    let (mut on_phone, _) = node.open_as(&ada_phone.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;

    send(
        &mut on_mac,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    node.relay_all().await;
    kizuna_module_directory::Directory::new(node.pool.clone())
        .create_invite(&kizuna_module_directory::NewInvite {
            code: "8XK2PQ7M4D9R",
            workspace: uuid::Uuid::from_slice(&made.id).unwrap(),
            by: ada_id,
            expires_in_s: Some(3_600),
            max_uses: Some(5),
        })
        .await
        .unwrap()
        .expect("made");
    send(
        &mut as_bo,
        &identity_command(
            2,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    node.relay_all().await;

    // Bo mentions Ada: both of her sessions hear her count.
    send(
        &mut as_bo,
        &identity_command(
            3,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: format!("{} look", user_token(ada_id.as_bytes())),
                }),
                reply_to_id: Vec::new(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("sent")
    };
    let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    for ws in [&mut on_mac, &mut on_phone] {
        let s = next_read_state(ws).await;
        assert_eq!(
            (s.channel_id.as_slice(), s.mention_count),
            (general.as_slice(), 1)
        );
    }

    // Read on the Mac: its reply, and the phone hears it, cleared.
    send(
        &mut on_mac,
        &identity_command(
            4,
            readstate::MARK_READ,
            readstate::MarkRead {
                marks: vec![readstate::ReadMark {
                    channel_id: general.clone(),
                    seq: sent.seq,
                }],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("marked")
    };
    assert_eq!(any.type_url, readstate::READ_STATES_TYPE);
    let s = next_read_state(&mut on_phone).await;
    assert_eq!((s.last_read_seq, s.mention_count), (sent.seq, 0));
    assert_eq!(s.last_read_message_id, sent.id);

    // A fetch agrees.
    send(
        &mut on_phone,
        &identity_command(
            5,
            readstate::FETCH_READ_STATES,
            readstate::FetchReadStates::default().encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_phone).await.result else {
        panic!("fetched")
    };
    let all = readstate::ReadStates::decode(any.value.as_slice()).unwrap();
    let g = all.states.iter().find(|s| s.channel_id == general).unwrap();
    assert_eq!((g.last_read_seq, g.mention_count), (sent.seq, 0));

    // Muting #general on the phone: the Mac hears the mutes in force.
    send(
        &mut on_phone,
        &identity_command(
            6,
            readstate::SET_NOTIFICATION_PREFS,
            readstate::SetNotificationPrefs {
                prefs: vec![readstate::NotificationPref {
                    scope_kind: readstate::ScopeKind::Channel.into(),
                    scope_id: general.clone(),
                    muted: true,
                    muted_until_ms: 0,
                }],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut on_phone).await.result,
        Some(reply::Result::Ok(_))
    ));
    let e = next_event(&mut on_mac).await;
    assert_eq!(e.r#type, readstate::NOTIFICATION_PREFS_UPDATED);
    let prefs = readstate::NotificationPrefs::decode(e.payload.as_slice()).unwrap();
    assert_eq!(prefs.prefs.len(), 1);
    assert!(prefs.prefs[0].muted && prefs.prefs[0].scope_id == general);

    // Muting a channel Ada can't see: refused.
    send(
        &mut on_phone,
        &identity_command(
            7,
            readstate::SET_NOTIFICATION_PREFS,
            readstate::SetNotificationPrefs {
                prefs: vec![readstate::NotificationPref {
                    scope_kind: readstate::ScopeKind::Channel.into(),
                    scope_id: uuid::Uuid::now_v7().as_bytes().to_vec(),
                    muted: true,
                    muted_until_ms: 0,
                }],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut on_phone).await.result,
        Some(reply::Result::Error(_))
    ));
    node.stop().await;
}
