//! Typing on the wire (slice 8.2): Bo types in #general; Ada, subscribed,
//! hears it; Bo's own connection doesn't.

use kizuna_contract_messaging::typing::{self as t, StartTyping, TypingStarted};
use kizuna_contract_messaging::{self as messaging, Message as _};

use super::*;

#[tokio::test]
async fn subscribers_hear_someone_typing() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let bo_id = uuid::Uuid::parse_str(&bo.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;
    for ws in [&mut as_ada, &mut as_bo] {
        send(
            ws,
            &identity_command(
                1,
                messaging::SUBSCRIBE_CHANNELS,
                messaging::SubscribeChannels {
                    channel_ids: vec![general.clone()],
                }
                .encode_to_vec(),
            ),
        )
        .await;
        assert!(matches!(
            reply_past_events(ws).await.result,
            Some(reply::Result::Ok(_))
        ));
    }

    send(
        &mut as_bo,
        &identity_command(
            2,
            t::START_TYPING,
            StartTyping {
                channel_id: general.clone(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    // Bo's answer comes with no typing event before it.
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("answered")
    };
    assert_eq!(any.type_url, crate::gateway::commands::EMPTY_TYPE_URL);
    let heard = next_of(&mut as_ada, t::TYPING_STARTED).await;
    let heard = TypingStarted::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(
        (heard.channel_id, heard.principal_id),
        (general, bo_id.as_bytes().to_vec())
    );
}
