//! Commands while events flow, and commands sent again.

use super::*;

/// Slice 2.6's chaos suite found it: a command waiting on the
/// database (here a send queued behind a locked channel head, as in
/// a Postgres restart) must not hold up the session's events, or the
/// session falls behind and is closed. Events go out meanwhile; the
/// next command waits its turn; the reply comes when the wait ends.
#[tokio::test]
async fn events_keep_coming_while_a_command_waits() {
    use kizuna_contract_directory::{self as directory, Message as _};
    use kizuna_contract_messaging as messaging;
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let (mut waiting, _) = node.open_as(&ada.token).await;
    let (mut other, _) = node.open_as(&ada.token).await;
    send(
        &mut other,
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
    let Some(reply::Result::Ok(any)) = next_reply(&mut other).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let random: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND name = 'random'",
    )
    .bind(uuid::Uuid::from_slice(&made.id).unwrap())
    .fetch_one(&node.pool)
    .await
    .unwrap();
    node.relay_all().await;
    let say = |req_id: u64, channel: Vec<u8>, text: &str| {
        identity_command(
            req_id,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: channel,
                body: Some(messaging::Body {
                    text: text.into(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        )
    };
    // #general has a head to lock once it has a message.
    send(&mut other, &say(2, general.clone(), "first")).await;
    assert!(matches!(
        next_reply(&mut other).await.result,
        Some(reply::Result::Ok(_))
    ));
    for ws in [&mut waiting, &mut other] {
        assert_eq!(
            next_event(ws).await.r#type,
            messaging::CHANNEL_HEAD_ADVANCED
        );
    }

    // The head is held: `waiting`'s send queues behind it.
    let mut hold = node.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM messaging.channel_heads WHERE channel_id = $1 FOR UPDATE")
        .bind(uuid::Uuid::from_slice(&general).unwrap())
        .execute(&mut *hold)
        .await
        .unwrap();
    send(&mut waiting, &say(3, general.clone(), "stuck")).await;
    send(&mut waiting, &command(4, "gateway.ping")).await;
    let mut queued = false;
    for _ in 0..500 {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&node.pool)
        .await
        .unwrap();
        if n > 0 {
            queued = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(queued, "the send waits on the lock");

    // Meanwhile #random moves on: the waiting session hears it
    // before any reply (its ping waits its turn).
    send(&mut other, &say(5, random.as_bytes().to_vec(), "meanwhile")).await;
    assert!(matches!(
        next_reply(&mut other).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_event(&mut waiting).await;
    assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
    let head = messaging::ChannelHeadAdvanced::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(head.channel_id, random.as_bytes().to_vec());

    // The lock goes: the send is answered, then its head, then the
    // ping; nothing was closed.
    hold.rollback().await.unwrap();
    let answered = next_reply(&mut waiting).await;
    assert_eq!(answered.req_id, 3);
    let Some(reply::Result::Ok(any)) = answered.result else {
        panic!("sent")
    };
    assert_eq!(
        messaging::MessageSent::decode(any.value.as_slice())
            .unwrap()
            .seq,
        2
    );
    assert_eq!(
        next_event(&mut waiting).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );
    assert_eq!(next_reply(&mut waiting).await.req_id, 4);
    assert_eq!(node.gateway.sessions().len(), 2);
    node.stop().await;
}

/// Slice 6.3 on the wire: a command sent again with its key is
/// answered as the first time and does nothing again: a workspace
/// (the other devices hear of it once), a message whose reply was
/// lost with its connection (sent once, heard once), signing a
/// session out (counted once). A key reused for another command and
/// a key that isn't 16 bytes are refused.
#[tokio::test]
async fn a_command_sent_again_with_its_key_runs_once() {
    use kizuna_contract_directory::{self as directory, Message as _};
    use kizuna_contract_identity::sessions;
    use kizuna_contract_messaging as messaging;
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let pc = node.sign_in_admin("ada", "Ada's PC").await;
    let (mut mac, _) = node.open_as(&ada.token).await;
    let (mut on_pc, _) = node.open_as(&pc.token).await;
    let keyed = |req_id: u64, key: &[u8], kind: &str, payload: Vec<u8>| {
        frame(Body::Command(Command {
            req_id,
            idempotency_key: key.to_vec(),
            r#type: kind.to_owned(),
            payload,
            ..Command::default()
        }))
    };
    let ok_of = |reply: Reply| match reply.result {
        Some(reply::Result::Ok(any)) => any,
        other => panic!("ok, got {other:?}"),
    };

    // A workspace, twice with one key: the same answer; the PC
    // hears of it once.
    let create = directory::CreateWorkspace {
        name: "Studio".into(),
        kind: directory::Kind::Team.into(),
    }
    .encode_to_vec();
    let k1 = [1u8; 16];
    send(
        &mut mac,
        &keyed(1, &k1, directory::CREATE_WORKSPACE, create.clone()),
    )
    .await;
    let first = ok_of(next_reply(&mut mac).await);
    send(
        &mut mac,
        &keyed(2, &k1, directory::CREATE_WORKSPACE, create.clone()),
    )
    .await;
    let again = ok_of(next_reply(&mut mac).await);
    assert_eq!(again, first);
    let made = directory::Workspace::decode(first.value.as_slice()).unwrap();
    assert_eq!(
        next_event(&mut on_pc).await.r#type,
        directory::WORKSPACE_CREATED
    );
    send(&mut on_pc, &command(3, "gateway.ping")).await;
    assert_eq!(next_reply(&mut on_pc).await.req_id, 3, "heard once");
    node.relay_all().await;

    // The PC listens to #general.
    let general = made.default_channel.as_ref().unwrap().id.clone();
    send(
        &mut on_pc,
        &identity_command(
            4,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: vec![general.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    ok_of(next_reply(&mut on_pc).await);

    // The Mac sends and its connection drops before the reply.
    let hello = messaging::SendMessage {
        channel_id: general.clone(),
        body: Some(messaging::Body {
            text: "hello".into(),
            rich: None,
        }),
        reply_to_id: Vec::new(),
        attachment_ids: Vec::new(),
        also_to_channel: false,
        new_post: None,
    }
    .encode_to_vec();
    let k2 = [2u8; 16];
    send(
        &mut mac,
        &keyed(5, &k2, messaging::SEND_MESSAGE, hello.clone()),
    )
    .await;
    drop(mac);
    let heard = next_event(&mut on_pc).await;
    assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
    let posted = messaging::MessagePosted::decode(heard.payload.as_slice())
        .unwrap()
        .message
        .unwrap();
    assert_eq!(posted.idempotency_key, k2, "hers: it names her send (O7)");
    assert_eq!(
        next_event(&mut on_pc).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );
    // Back, the app sends it again: the same message.
    let (mut mac, _) = node.open_as(&ada.token).await;
    send(&mut mac, &keyed(6, &k2, messaging::SEND_MESSAGE, hello)).await;
    let any = ok_of(next_reply(&mut mac).await);
    assert_eq!(any.type_url, messaging::MESSAGE_SENT_TYPE);
    let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (sent.id.as_slice(), sent.seq, sent.created_at_ms),
        (posted.id.as_slice(), posted.seq, posted.created_at_ms)
    );
    send(&mut on_pc, &command(7, "gateway.ping")).await;
    assert_eq!(
        next_reply(&mut on_pc).await.req_id,
        7,
        "nothing heard again: no message, no head"
    );

    // The same key with another body: refused, and nothing sent.
    let edited = messaging::SendMessage {
        channel_id: general.clone(),
        body: Some(messaging::Body {
            text: "hello?".into(),
            rich: None,
        }),
        reply_to_id: Vec::new(),
        attachment_ids: Vec::new(),
        also_to_channel: false,
        new_post: None,
    }
    .encode_to_vec();
    send(&mut mac, &keyed(14, &k2, messaging::SEND_MESSAGE, edited)).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Invalid, crate::workspaces::KEY_REUSED)
    );
    send(&mut on_pc, &command(15, "gateway.ping")).await;
    assert_eq!(next_reply(&mut on_pc).await.req_id, 15, "nothing heard");

    // A key used for another command; a key of 3 bytes.
    send(
        &mut mac,
        &keyed(8, &k2, directory::CREATE_WORKSPACE, create),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Invalid, crate::workspaces::KEY_REUSED)
    );
    send(
        &mut mac,
        &keyed(9, &[1, 2, 3], messaging::SEND_MESSAGE, Vec::new()),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Invalid);

    // Signing the PC out, twice with one key: 1 both times.
    let revoke = sessions::RevokeSession {
        target: Some(sessions::Target::SessionId(
            pc.session_id.as_bytes().to_vec(),
        )),
    }
    .encode_to_vec();
    let k3 = [3u8; 16];
    // The reply, and the `session_revoked` events heard before it.
    async fn reply_and_events(ws: &mut Client) -> (Reply, usize) {
        let mut events = 0;
        loop {
            match next(ws).await {
                Some(Body::Reply(r)) => return (r, events),
                Some(Body::Event(e)) if e.r#type == sessions::SESSION_REVOKED => events += 1,
                Some(Body::Heartbeat(_)) => {}
                other => panic!("reply, got {other:?}"),
            }
        }
    }
    let mut told = 0;
    for req_id in [10, 11] {
        send(
            &mut mac,
            &keyed(req_id, &k3, sessions::REVOKE_SESSION, revoke.clone()),
        )
        .await;
        let (reply, events) = reply_and_events(&mut mac).await;
        told += events;
        let any = ok_of(reply);
        assert_eq!(
            sessions::SessionsRevoked::decode(any.value.as_slice())
                .unwrap()
                .revoked,
            1
        );
    }
    // Without a key, it's gone already.
    send(
        &mut mac,
        &identity_command(12, sessions::REVOKE_SESSION, revoke),
    )
    .await;
    let (reply, events) = reply_and_events(&mut mac).await;
    told += events;
    let any = ok_of(reply);
    assert_eq!(
        sessions::SessionsRevoked::decode(any.value.as_slice())
            .unwrap()
            .revoked,
        0
    );
    send(&mut mac, &command(13, "gateway.ping")).await;
    told += reply_and_events(&mut mac).await.1;
    assert_eq!(told, 1, "the other sessions told once");
    node.stop().await;
}
