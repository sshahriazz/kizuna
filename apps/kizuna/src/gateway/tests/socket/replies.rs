//! Replies on the wire (slice 7.2): a subscriber hears a reply with its
//! original in the same event; a reply to a message elsewhere is refused.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;

#[tokio::test]
async fn a_subscriber_hears_a_reply_with_its_quote() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    send(
        &mut ws,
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
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.unwrap().id;
    node.relay_all().await;
    send(
        &mut ws,
        &identity_command(
            2,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: vec![general.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    let say = |req_id: u64, text: &str, reply_to_id: Vec<u8>| {
        identity_command(
            req_id,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: text.into(),
                    rich: None,
                }),
                reply_to_id,
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        )
    };
    // The original: its reply, then its message and its head.
    send(&mut ws, &say(3, "Ship it?", Vec::new())).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("sent")
    };
    let original = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    for _ in 0..2 {
        next_event(&mut ws).await;
    }

    send(&mut ws, &say(4, "Ship it.", original.id.clone())).await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_event(&mut ws).await;
    assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
    let posted = messaging::MessagePosted::decode(heard.payload.as_slice()).unwrap();
    let message = posted.message.unwrap();
    assert_eq!(message.kind(), messaging::MessageKind::Reply);
    assert_eq!(message.reply_to_id, original.id);
    let quoted = posted.quoted.expect("the original, in the same event");
    assert_eq!(
        (quoted.id, quoted.seq, quoted.body.unwrap().text.as_str()),
        (original.id.clone(), original.seq, "Ship it?")
    );
    next_event(&mut ws).await; // its head

    // A reply to a message that isn't in the channel: refused, nothing sent.
    send(
        &mut ws,
        &say(5, "lost", uuid::Uuid::now_v7().as_bytes().to_vec()),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut ws).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::NotFound, messaging::NO_SUCH_MESSAGE)
    );
    send(&mut ws, &command(6, "gateway.ping")).await;
    assert_eq!(next_reply(&mut ws).await.req_id, 6, "no event before it");
    node.stop().await;
}
