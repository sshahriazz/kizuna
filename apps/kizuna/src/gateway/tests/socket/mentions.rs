//! Mentions on the wire (slice 7.4): a subscriber hears whom a message
//! mentions, as the server kept them, and the text as written.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging::{self as messaging, mentions::user_token};

use super::*;

#[tokio::test]
async fn a_subscriber_hears_whom_a_message_mentions() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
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

    // The owner: themself, a stranger (dropped) and @channel.
    let text = format!(
        "{} {} <!channel> standup",
        user_token(ada_id.as_bytes()),
        user_token(uuid::Uuid::now_v7().as_bytes())
    );
    send(
        &mut ws,
        &identity_command(
            3,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body { text: text.clone() }),
                reply_to_id: Vec::new(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_event(&mut ws).await;
    assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
    let message = messaging::MessagePosted::decode(heard.payload.as_slice())
        .unwrap()
        .message
        .unwrap();
    assert_eq!(message.body.unwrap().text, text);
    assert_eq!(message.mention_user_ids, [ada_id.as_bytes().to_vec()]);
    assert!(message.mention_role_ids.is_empty());
    assert!(message.mention_everyone && !message.mention_here);
    node.stop().await;
}
