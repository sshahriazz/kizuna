//! Joining and leaving channels on the wire (slice 5.2): Ada makes #design
//! in a team; Bo joins it on his Mac and his PC hears he's in it, then
//! leaves it and his PC hears that too.

use kizuna_contract_conversation::{self as conv, Message as _, joining};

use super::*;

#[tokio::test]
async fn joining_a_channel_reaches_the_joiners_other_sessions() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo_mac = node.sign_in("bo", "Bo's Mac").await;
    let bo_pc = node.sign_in("bo", "Bo's PC").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut on_mac, _) = node.open_as(&bo_mac.token).await;
    let (mut on_pc, _) = node.open_as(&bo_pc.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut on_mac).await;
    node.relay_all().await;

    send(
        &mut as_ada,
        &identity_command(
            1,
            conv::CREATE_CHANNEL,
            conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "design".into(),
                ..conv::CreateChannel::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("made")
    };
    let design = conv::Channel::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;

    let ask = |req_id, kind: &'static str| {
        let payload = if kind == joining::JOIN_CHANNEL {
            joining::JoinChannel {
                channel_id: design.id.clone(),
            }
            .encode_to_vec()
        } else {
            joining::LeaveChannel {
                channel_id: design.id.clone(),
            }
            .encode_to_vec()
        };
        identity_command(req_id, kind, payload)
    };
    send(&mut on_mac, &ask(2, joining::JOIN_CHANNEL)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("joined")
    };
    let joined = conv::Channel::decode(any.value.as_slice()).unwrap();
    assert!(joined.joined);
    assert_eq!(joined.member_count, 2);
    let heard = next_of(&mut on_pc, joining::CHANNEL_MEMBER_ADDED).await;
    assert_eq!(
        conv::Channel::decode(heard.payload.as_slice()).unwrap(),
        joined
    );

    send(&mut on_mac, &ask(3, joining::LEAVE_CHANNEL)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("left")
    };
    let left = conv::Channel::decode(any.value.as_slice()).unwrap();
    assert!(!left.joined);
    let heard = next_of(&mut on_pc, joining::CHANNEL_MEMBER_REMOVED).await;
    assert_eq!(
        conv::Channel::decode(heard.payload.as_slice()).unwrap(),
        left
    );
}

/// A private channel's people on the wire (5.2 part 2): Ada makes #secret
/// by herself and adds Bo: he hears it appear; she lowers him to seeing and
/// he hears his level; she takes him out and he hears that too.
#[tokio::test]
async fn a_private_channels_people_hear_their_access() {
    use kizuna_contract_access as roles;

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
    node.relay_all().await;

    send(
        &mut as_ada,
        &identity_command(
            1,
            conv::CREATE_CHANNEL,
            conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "secret".into(),
                private: true,
                ..conv::CreateChannel::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("made")
    };
    let secret = conv::Channel::decode(any.value.as_slice()).unwrap();
    assert!(secret.is_private && secret.joined);
    assert_eq!(secret.member_count, 1);
    node.relay_all().await;

    let set = |req_id, level: roles::AccessLevel| {
        identity_command(
            req_id,
            roles::SET_CHANNEL_ACCESS,
            roles::SetChannelAccess {
                channel_id: secret.id.clone(),
                principal_id: bo_id.as_bytes().to_vec(),
                level: level.into(),
                ..roles::SetChannelAccess::default()
            }
            .encode_to_vec(),
        )
    };
    send(&mut as_ada, &set(2, roles::AccessLevel::Post)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("added")
    };
    let added = roles::ChannelAccessChanged::decode(any.value.as_slice()).unwrap();
    assert_eq!(added.member_count, 2);
    let heard = next_of(&mut as_bo, conv::CHANNEL_CREATED).await;
    let appeared = conv::ChannelCreated::decode(heard.payload.as_slice())
        .unwrap()
        .channel
        .unwrap();
    assert_eq!(
        (
            appeared.name.as_str(),
            appeared.is_private,
            appeared.can_post
        ),
        ("secret", true, true)
    );

    send(&mut as_ada, &set(3, roles::AccessLevel::See)).await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("lowered")
    };
    let heard = next_of(&mut as_bo, roles::CHANNEL_ACCESS_SET).await;
    let level = roles::ChannelAccessChanged::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(level.level, i32::from(roles::AccessLevel::See));

    send(
        &mut as_ada,
        &identity_command(
            4,
            roles::REMOVE_CHANNEL_ACCESS,
            roles::RemoveChannelAccess {
                channel_id: secret.id.clone(),
                principal_id: bo_id.as_bytes().to_vec(),
                ..roles::RemoveChannelAccess::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("removed")
    };
    let removed = roles::ChannelAccessChanged::decode(any.value.as_slice()).unwrap();
    assert_eq!(removed.member_count, 1);
    let heard = next_of(&mut as_bo, roles::CHANNEL_ACCESS_REMOVED).await;
    assert_eq!(
        roles::ChannelAccessChanged::decode(heard.payload.as_slice()).unwrap(),
        removed
    );
}
