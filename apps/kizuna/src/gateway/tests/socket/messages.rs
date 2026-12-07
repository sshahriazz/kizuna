//! Messages: subscribers hear them, members hear the head.

use super::*;

/// Slice 6.1's done-check over sockets: a subscriber hears each
/// message (the sender too, after its reply), a member who isn't
/// subscribed hears only that the channel moved on, someone outside
/// hears nothing and can't subscribe, and a subscriber banned since
/// hears nothing more.
#[tokio::test]
async fn a_message_reaches_subscribers_and_members_hear_the_head() {
    use kizuna_contract_directory::{self as directory, Message as _};
    use kizuna_contract_messaging as messaging;
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (mut as_cy, _) = node.open_as(&cy.token).await;

    // Ada makes a team; Bo joins it, which says so in #general.
    send(
        &mut as_ada,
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
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    node.relay_all().await;
    kizuna_module_directory::Directory::new(node.pool.clone())
        .create_invite(&kizuna_module_directory::NewInvite {
            code: "8XK2PQ7M4D9R",
            workspace: uuid::Uuid::from_slice(&made.id).unwrap(),
            by: uuid::Uuid::parse_str(&ada.principal.id).unwrap(),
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
    // Ada hears #general moved on. Bo doesn't yet: who hears is
    // checked for every message, and SpiceDB learns of his joining
    // from the relay (moments later; here, when the test runs it).
    let heard = next_event(&mut as_ada).await;
    assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
    let head = messaging::ChannelHeadAdvanced::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(
        (head.channel_id.as_slice(), head.last_seq),
        (general.as_slice(), 1)
    );
    node.relay_all().await;

    let subscribe = |req_id: u64, ids: Vec<Vec<u8>>| {
        identity_command(
            req_id,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels { channel_ids: ids }.encode_to_vec(),
        )
    };
    // Bo subscribes to #general; Cy (outside) is refused it.
    send(&mut as_bo, &subscribe(3, vec![general.clone()])).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("subscribed")
    };
    assert_eq!(any.type_url, messaging::SUBSCRIBED_TYPE);
    let subscribed = messaging::Subscribed::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (subscribed.channel_ids, subscribed.refused),
        (vec![general.clone()], vec![])
    );
    send(&mut as_cy, &subscribe(4, vec![general.clone()])).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_cy).await.result else {
        panic!("answered")
    };
    let subscribed = messaging::Subscribed::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (subscribed.channel_ids, subscribed.refused),
        (vec![], vec![general.clone()])
    );

    let say = |req_id: u64, text: &str| {
        identity_command(
            req_id,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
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
    // Ada (not subscribed) says hello: her reply, then only the head.
    send(&mut as_ada, &say(5, "hello")).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("sent")
    };
    assert_eq!(any.type_url, messaging::MESSAGE_SENT_TYPE);
    let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    assert_eq!(sent.seq, 2);
    let heard = next_event(&mut as_ada).await;
    assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
    // Bo (subscribed) gets the message, then the head.
    let heard = next_event(&mut as_bo).await;
    assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
    let posted = messaging::MessagePosted::decode(heard.payload.as_slice())
        .unwrap()
        .message
        .unwrap();
    assert_eq!(
        (
            posted.id.as_slice(),
            posted.seq,
            posted.body.as_ref().unwrap().text.as_str(),
            posted.created_at_ms,
            posted.kind()
        ),
        (
            sent.id.as_slice(),
            2,
            "hello",
            sent.created_at_ms,
            messaging::MessageKind::Default
        )
    );
    assert_eq!(
        posted.author_id,
        uuid::Uuid::parse_str(&ada.principal.id).unwrap().as_bytes()
    );
    assert_eq!(
        next_event(&mut as_bo).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );

    // Bo (subscribed) answers: his reply comes first, then his own
    // message and the head.
    send(&mut as_bo, &say(6, "hi")).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("sent")
    };
    let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    assert_eq!(sent.seq, 3);
    assert_eq!(
        next_event(&mut as_bo).await.r#type,
        messaging::MESSAGE_POSTED
    );
    assert_eq!(
        next_event(&mut as_bo).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );
    assert_eq!(
        next_event(&mut as_ada).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );

    // Cy can't post there, and heard nothing of any of it: the next
    // thing on his connection is that answer.
    send(&mut as_cy, &say(7, "let me in")).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, messaging::CANNOT_POST)
    );

    // Unsubscribing (an empty set) stops the messages.
    send(&mut as_bo, &subscribe(8, vec![])).await;
    assert!(matches!(
        next_reply(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    send(&mut as_ada, &say(9, "anyone?")).await;
    assert!(matches!(
        next_reply(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    assert_eq!(
        next_event(&mut as_ada).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED
    );
    assert_eq!(
        next_event(&mut as_bo).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED,
        "the head only"
    );

    // Subscribed again, then banned: Bo hears nothing more, the
    // subscription notwithstanding (checked on every message).
    send(&mut as_bo, &subscribe(10, vec![general.clone()])).await;
    assert!(matches!(
        next_reply(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    let (access, _, _) = node.authz.as_ref().unwrap();
    let principal =
        |s: &kizuna_module_identity::NewSession| uuid::Uuid::parse_str(&s.principal.id).unwrap();
    access
        .store()
        .ban(
            uuid::Uuid::from_slice(&made.id).unwrap(),
            principal(&bo),
            None,
            principal(&ada),
        )
        .await
        .unwrap();
    node.relay_all().await;
    send(&mut as_ada, &say(11, "after the ban")).await;
    assert!(matches!(
        next_reply(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    send(&mut as_bo, &command(12, "gateway.ping")).await;
    assert_eq!(
        next_reply(&mut as_bo).await.req_id,
        12,
        "nothing before the answer: no message, no head"
    );

    // History (6.2): Ada reads the channel, oldest first, opened;
    // Bo (banned) and Cy (outside) are refused alike.
    assert_eq!(
        next_event(&mut as_ada).await.r#type,
        messaging::CHANNEL_HEAD_ADVANCED,
        "her own last message's head"
    );
    let history = |req_id: u64| {
        identity_command(
            req_id,
            messaging::FETCH_HISTORY,
            messaging::FetchHistory {
                channel_id: general.clone(),
                ..messaging::FetchHistory::default()
            }
            .encode_to_vec(),
        )
    };
    send(&mut as_ada, &history(13)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("a page")
    };
    assert_eq!(any.type_url, messaging::HISTORY_TYPE);
    let page = messaging::History::decode(any.value.as_slice()).unwrap();
    let read: Vec<(u64, Option<&str>)> = page
        .messages
        .iter()
        .map(|m| (m.seq, m.body.as_ref().map(|b| b.text.as_str())))
        .collect();
    assert_eq!(
        read,
        [
            (1, None),
            (2, Some("hello")),
            (3, Some("hi")),
            (4, Some("anyone?")),
            (5, Some("after the ban")),
        ]
    );
    assert_eq!(page.messages[0].kind(), messaging::MessageKind::System);
    assert!(!page.more_before && !page.more_after && page.last_seq == 5);
    for (who, req_id) in [(&mut as_bo, 14), (&mut as_cy, 15)] {
        send(who, &history(req_id)).await;
        let Some(reply::Result::Error(e)) = next_reply(who).await.result else {
            panic!("refused")
        };
        assert_eq!(
            (e.code(), e.message.as_str()),
            (ErrorCode::Forbidden, messaging::CANNOT_READ)
        );
    }
    node.stop().await;
}
