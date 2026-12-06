//! Reactions on the wire (slice 7.3): the channel's subscribers hear one
//! in its order, the reactor's own connection included, and the author's
//! inbox is told (13.1); doing it twice is heard by nobody; someone
//! outside is refused.

use kizuna_contract_envelope::Event;
use kizuna_contract_messaging::{self as messaging, Message as _, reactions as r};
use kizuna_contract_readstate as readstate;

use super::*;

/// The next reply, and the events that came before it (the channel's
/// events may overtake the reactor's reply).
async fn reply_keeping_events(ws: &mut Client) -> (Reply, Vec<Event>) {
    let mut events = Vec::new();
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return (r, events),
            Some(Body::Event(e)) => events.push(e),
            Some(Body::Heartbeat(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

/// The next event of `kind`, from `early` (taken out) or past others.
async fn next_of_or(ws: &mut Client, early: &mut Vec<Event>, kind: &str) -> Event {
    if let Some(i) = early.iter().position(|e| e.r#type == kind) {
        return early.remove(i);
    }
    next_of(ws, kind).await
}

/// The next event of `kind`, past others.
async fn next_of(ws: &mut Client, kind: &str) -> Event {
    for _ in 0..10 {
        let e = next_event(ws).await;
        if e.r#type == kind {
            return e;
        }
    }
    panic!("no {kind}");
}

#[tokio::test]
async fn subscribers_hear_a_reaction_in_the_channels_order() {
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
                body: Some(messaging::Body { text: "hi".into() }),
                reply_to_id: Vec::new(),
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
    let react = |req_id: u64, kind: &str, emoji: &str| {
        let payload = messaging::AddReaction {
            channel_id: general.clone(),
            message_id: hi.id.clone(),
            emoji: emoji.into(),
        }
        .encode_to_vec();
        identity_command(req_id, kind, payload)
    };

    // Bo reacts: answered with the count and seq, heard by both.
    send(&mut as_bo, &react(3, r::ADD_REACTION, "👍")).await;
    let (answer, mut early) = reply_keeping_events(&mut as_bo).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("reacted")
    };
    assert_eq!(any.type_url, r::REACTED_TYPE);
    let reacted = messaging::Reacted::decode(any.value.as_slice()).unwrap();
    assert!(reacted.changed && reacted.count == 1 && reacted.seq > hi.seq);
    let mut none = Vec::new();
    for (ws, early) in [(&mut as_ada, &mut none), (&mut as_bo, &mut early)] {
        let heard = next_of_or(ws, early, r::REACTION_ADDED).await;
        assert_eq!(heard.channel_seq, reacted.seq);
        let change = messaging::ReactionChanged::decode(heard.payload.as_slice()).unwrap();
        assert_eq!(
            (change.message_id, change.emoji.as_str(), change.count),
            (hi.id.clone(), "👍", 1)
        );
        assert_eq!(change.principal_id, bo_id.as_bytes().to_vec());
    }
    // Ada wrote it: her inbox hears, with her message's text.
    let told = next_of(&mut as_ada, readstate::NOTIFICATION_CREATED).await;
    let told = readstate::Notification::decode(told.payload.as_slice()).unwrap();
    assert_eq!(
        (told.kind(), told.emoji.as_str(), told.text.as_str()),
        (readstate::NotificationKind::Reaction, "👍", "hi")
    );

    // Twice: answered unchanged; nobody hears (the ping comes first).
    send(&mut as_bo, &react(4, r::ADD_REACTION, "👍")).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("unchanged")
    };
    assert!(
        !messaging::Reacted::decode(any.value.as_slice())
            .unwrap()
            .changed
    );
    send(&mut as_ada, &command(5, "gateway.ping")).await;
    assert_eq!(
        next_reply(&mut as_ada).await.req_id,
        5,
        "no event before it"
    );

    // Taken back: heard as removed, the count 0.
    send(&mut as_bo, &react(6, r::REMOVE_REACTION, "👍")).await;
    assert!(matches!(
        reply_keeping_events(&mut as_bo).await.0.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_of(&mut as_ada, r::REACTION_REMOVED).await;
    let change = messaging::ReactionChanged::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(change.count, 0);
    // And her inbox lets it go.
    let gone = next_of(&mut as_ada, readstate::NOTIFICATION_UPDATED).await;
    let gone = readstate::NotificationsUpdated::decode(gone.payload.as_slice()).unwrap();
    assert_eq!(gone.removed_ids, [told.id]);
    assert_eq!(gone.unread.unwrap().reactions, 0);

    // Cy, outside the workspace: refused as for no channel.
    send(&mut as_cy, &react(7, r::ADD_REACTION, "👍")).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, r::CANNOT_REACT)
    );
    node.stop().await;
}
