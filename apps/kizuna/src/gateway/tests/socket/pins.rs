//! Pins, saved and scheduled messages on the wire (slice 7.5): a pin is
//! heard by the channel's subscribers in its order, then "pinned a
//! message" as any message; saving and scheduling are answered and heard
//! by the person's other sessions only; someone outside is refused.

use kizuna_contract_messaging::{
    self as messaging, Message as _, pins as p, saved as s, scheduled as sch,
};

use super::*;

#[tokio::test]
async fn pins_saves_and_schedules_reach_who_they_should() {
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
    send(
        &mut as_ada,
        &identity_command(
            2,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: "hi".into(),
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
    let pin = p::PinMessage {
        channel_id: general.clone(),
        message_id: hi.id.clone(),
    }
    .encode_to_vec();

    // Bo pins: answered; both hear the pin, then the note after it.
    send(
        &mut as_bo,
        &identity_command(3, p::PIN_MESSAGE, pin.clone()),
    )
    .await;
    let (answer, mut early) = reply_keeping_events(&mut as_bo).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("pinned")
    };
    assert_eq!(any.type_url, p::PINNED_TYPE);
    let pinned = p::Pinned::decode(any.value.as_slice()).unwrap();
    assert!(pinned.changed && pinned.pin_count == 1);
    let mut none = Vec::new();
    for (ws, early) in [(&mut as_ada, &mut none), (&mut as_bo, &mut early)] {
        let heard = next_of_or(ws, early, p::MESSAGE_PINNED).await;
        assert_eq!(heard.channel_seq, pinned.seq);
        let change = p::PinChanged::decode(heard.payload.as_slice()).unwrap();
        assert_eq!(change.principal_id, bo_id.as_bytes().to_vec());
        let note = next_of_or(ws, early, messaging::MESSAGE_POSTED).await;
        assert_eq!(note.channel_seq, pinned.seq + 1);
    }

    // Cy, outside: refused as for no channel.
    send(&mut as_cy, &identity_command(4, p::PIN_MESSAGE, pin)).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, p::CANNOT_PIN)
    );

    // Bo saves it on one device: his other one hears, Ada doesn't.
    let phone = node.sign_in("bo", "Bo's Phone").await;
    assert_eq!(phone.principal.id, bo.principal.id);
    let (mut bo_phone, _) = node.open_as(&phone.token).await;
    let save = s::SetSaved {
        channel_id: general.clone(),
        message_id: hi.id.clone(),
        saved: true,
        ..s::SetSaved::default()
    };
    send(
        &mut as_bo,
        &identity_command(5, s::SET_SAVED, save.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("saved")
    };
    assert_eq!(any.type_url, s::SAVED_UPDATED_TYPE);
    let heard = next_of(&mut bo_phone, s::SAVED_UPDATED).await;
    let heard = s::SavedUpdated::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard.item.unwrap().message_id, hi.id);

    // He schedules one: answered, his other device hears.
    let later = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let schedule = sch::ScheduleMessage {
        channel_id: general.clone(),
        body: Some(messaging::Body {
            text: "tomorrow".into(),
            rich: None,
        }),
        send_at_ms: i64::try_from(later).unwrap() + 86_400_000,
    };
    send(
        &mut as_bo,
        &identity_command(6, sch::SCHEDULE_MESSAGE, schedule.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("scheduled")
    };
    assert_eq!(any.type_url, sch::SCHEDULED_UPDATED_TYPE);
    let heard = next_of(&mut bo_phone, sch::SCHEDULED_UPDATED).await;
    let heard = sch::ScheduledUpdated::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard.scheduled.unwrap().body.unwrap().text, "tomorrow");
    send(
        &mut bo_phone,
        &identity_command(7, sch::FETCH_SCHEDULED, Vec::new()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut bo_phone).await.result else {
        panic!("listed")
    };
    let waiting = sch::ScheduledMessages::decode(any.value.as_slice()).unwrap();
    assert_eq!(waiting.scheduled.len(), 1);
    // Ada heard nothing of either (the ping comes after them all).
    send(&mut as_ada, &command(8, "gateway.ping")).await;
    let (pong, before) = reply_keeping_events(&mut as_ada).await;
    assert_eq!(pong.req_id, 8);
    assert!(
        before
            .iter()
            .all(|e| e.r#type != s::SAVED_UPDATED && e.r#type != sch::SCHEDULED_UPDATED),
        "{before:?}"
    );
    node.stop().await;
}
