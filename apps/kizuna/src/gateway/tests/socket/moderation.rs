//! Moderation on the wire (slice 10.4): Ada slows #general and Bo's
//! second message is refused `RATE_LIMITED` with when to try again; she
//! times him out and he hears it and that his permissions changed; she
//! bans him and his sessions hear that he left, banned.

use kizuna_contract_access::{Message as _, moderation as m, permissions as p};
use kizuna_contract_conversation::settings as conv;
use kizuna_contract_directory::{self as directory, Departure};
use kizuna_contract_messaging as messaging;

use super::*;

fn say(id: u64, channel: &[u8], text: &str) -> Frame {
    identity_command(
        id,
        messaging::SEND_MESSAGE,
        messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            ..messaging::SendMessage::default()
        }
        .encode_to_vec(),
    )
}

#[tokio::test]
async fn slow_mode_timeouts_and_bans_reach_the_person() {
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
    let general = made.default_channel.as_ref().unwrap().id.clone();

    // Slow mode: Bo hears the channel change, then waits.
    let slow = conv::UpdateChannel {
        channel_id: general.clone(),
        slowmode_seconds: Some(60),
        ..conv::UpdateChannel::default()
    };
    send(
        &mut as_ada,
        &identity_command(1, conv::UPDATE_CHANNEL, slow.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("slowed")
    };
    let heard = next_of(&mut as_bo, conv::CHANNEL_UPDATED).await;
    assert_eq!(
        conv::ChannelUpdated::decode(heard.payload.as_slice())
            .unwrap()
            .slowmode_seconds,
        60
    );
    send(&mut as_bo, &say(2, &general, "one")).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("sent")
    };
    let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
    assert!(sent.next_post_at_ms > sent.created_at_ms);
    send(&mut as_bo, &say(3, &general, "two")).await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_bo).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::RateLimited);
    assert!((1..=60_000).contains(&e.retry_after_ms));

    // A timeout: Bo hears it, and that his permissions changed.
    let out = m::TimeoutMember {
        workspace_id: made.id.clone(),
        principal_id: bo_id.as_bytes().to_vec(),
        duration: m::TimeoutFor::FiveMinutes.into(),
        reason: String::new(),
    };
    send(
        &mut as_ada,
        &identity_command(4, m::TIMEOUT_MEMBER, out.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("timed out")
    };
    let heard = next_of(&mut as_bo, m::MEMBER_TIMED_OUT).await;
    assert!(
        m::Timeout::decode(heard.payload.as_slice())
            .unwrap()
            .until_ms
            > 0
    );
    node.relay_all().await;
    next_of(&mut as_bo, p::PERMISSIONS_CHANGED).await;

    // A ban: Bo's session hears he left, banned.
    let ban = m::BanMember {
        workspace_id: made.id.clone(),
        principal_id: bo_id.as_bytes().to_vec(),
        reason: String::new(),
        delete_messages: m::DeleteWindow::Hour.into(),
    };
    send(
        &mut as_ada,
        &identity_command(5, m::BAN_MEMBER, ban.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("banned")
    };
    assert_eq!(
        m::Ban::decode(any.value.as_slice())
            .unwrap()
            .deleted_messages,
        1
    );
    let left = next_of(&mut as_bo, directory::MEMBER_LEFT).await;
    let left = directory::MemberLeft::decode(left.payload.as_slice()).unwrap();
    assert_eq!(left.departure(), Departure::Banned);
    node.stop().await;
}
