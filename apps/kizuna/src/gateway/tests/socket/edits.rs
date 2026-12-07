//! Edit and delete on the wire (slice 7.1): the channel's subscribers hear
//! an edit (the message as it is now) and a delete in the channel's order,
//! the editor's own connection included; its revisions are there to read;
//! a delete takes back the mention it made, in Bo's inbox and count; Bo
//! can't delete Ada's message, nor someone outside.

use kizuna_contract_messaging::{self as messaging, Message as _, edits as e, mentions};
use kizuna_contract_readstate as readstate;

use super::*;

#[tokio::test]
async fn subscribers_hear_edits_and_deletes_in_the_channels_order() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let bo_id = uuid::Uuid::parse_str(&bo.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (mut as_cy, _) = node.open_as(&cy.token).await;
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
    let text = format!("hi {}", mentions::user_token(bo_id.as_bytes()));
    send(
        &mut as_ada,
        &identity_command(
            2,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: text.clone(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("sent")
    };
    let hi = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    next_of(&mut as_bo, messaging::MESSAGE_POSTED).await;
    let told = next_of(&mut as_bo, readstate::NOTIFICATION_CREATED).await;
    let told = readstate::Notification::decode(told.payload.as_slice()).unwrap();

    // Ada edits: answered with the seq, heard by both as the message now.
    send(
        &mut as_ada,
        &identity_command(
            3,
            e::EDIT_MESSAGE,
            messaging::EditMessage {
                channel_id: general.clone(),
                message_id: hi.id.clone(),
                body: Some(messaging::Body {
                    text: format!("{text}!"),
                    rich: None,
                }),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let (answer, mut early) = reply_keeping_events(&mut as_ada).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("edited")
    };
    assert_eq!(any.type_url, e::EDITED_TYPE);
    let edited = messaging::Edited::decode(any.value.as_slice()).unwrap();
    assert!(edited.changed && edited.seq > hi.seq);
    let mut none = Vec::new();
    for (ws, early) in [(&mut as_ada, &mut early), (&mut as_bo, &mut none)] {
        let heard = next_of_or(ws, early, e::MESSAGE_EDITED).await;
        assert_eq!(heard.channel_seq, edited.seq);
        let now = messaging::MessageEdited::decode(heard.payload.as_slice())
            .unwrap()
            .message
            .unwrap();
        assert_eq!(
            (now.body.unwrap().text, now.seq, now.edited_at_ms),
            (format!("{text}!"), hi.seq, edited.edited_at_ms)
        );
    }

    // Bo reads the earlier words.
    send(
        &mut as_bo,
        &identity_command(
            4,
            e::FETCH_REVISIONS,
            messaging::FetchRevisions {
                channel_id: general.clone(),
                message_id: hi.id.clone(),
                ..messaging::FetchRevisions::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("revisions")
    };
    let revisions = messaging::Revisions::decode(any.value.as_slice()).unwrap();
    assert_eq!(revisions.revisions.len(), 1);
    assert_eq!(revisions.revisions[0].body.as_ref().unwrap().text, text);

    let delete = |req_id: u64| {
        identity_command(
            req_id,
            e::DELETE_MESSAGE,
            messaging::DeleteMessage {
                channel_id: general.clone(),
                message_id: hi.id.clone(),
            }
            .encode_to_vec(),
        )
    };
    // Bo can't delete it; Cy, outside, neither.
    for (ws, req_id) in [(&mut as_bo, 5), (&mut as_cy, 6)] {
        send(ws, &delete(req_id)).await;
        let Some(reply::Result::Error(err)) = reply_past_events(ws).await.result else {
            panic!("refused")
        };
        assert_eq!(
            (err.code(), err.message.as_str()),
            (ErrorCode::Forbidden, e::CANNOT_DELETE)
        );
    }

    // Ada deletes: heard by both; Bo's mention goes from his inbox and
    // his count.
    send(&mut as_ada, &delete(7)).await;
    let (answer, mut early) = reply_keeping_events(&mut as_ada).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("deleted")
    };
    assert_eq!(any.type_url, e::DELETED_TYPE);
    let deleted = messaging::Deleted::decode(any.value.as_slice()).unwrap();
    assert!(deleted.changed && deleted.seq > edited.seq);
    let mut none = Vec::new();
    for (ws, early) in [(&mut as_ada, &mut early), (&mut as_bo, &mut none)] {
        let heard = next_of_or(ws, early, e::MESSAGE_DELETED).await;
        assert_eq!(heard.channel_seq, deleted.seq);
        let gone = messaging::MessageDeleted::decode(heard.payload.as_slice()).unwrap();
        assert_eq!(gone.message_id, hi.id);
    }
    let state = next_of(&mut as_bo, readstate::READ_STATE_UPDATED).await;
    let state = readstate::ReadStates::decode(state.payload.as_slice()).unwrap();
    assert_eq!(state.states[0].mention_count, 0);
    let inbox = next_of(&mut as_bo, readstate::NOTIFICATION_UPDATED).await;
    let inbox = readstate::NotificationsUpdated::decode(inbox.payload.as_slice()).unwrap();
    assert_eq!(inbox.removed_ids, [told.id]);
    assert_eq!(inbox.unread.unwrap().mentions, 0);
    node.stop().await;
}
