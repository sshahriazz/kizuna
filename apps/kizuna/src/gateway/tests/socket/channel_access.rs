//! Mutes on the wire (slice 10.2): Ada (the owner) mutes Bo in #general and
//! Bo hears it; Bo, who may not mute, is refused; Ada unmutes him and he
//! hears that too.

use kizuna_contract_access::{Message as _, channel_access as editor};
use kizuna_contract_envelope::ErrorCode;

use super::*;

#[tokio::test]
async fn a_mute_reaches_the_person_muted() {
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

    let muting = editor::MuteMember {
        channel_id: general.clone(),
        principal_id: bo_id.as_bytes().to_vec(),
        duration: editor::MuteFor::Day.into(),
        reason: "cool off".into(),
    };
    send(
        &mut as_ada,
        &identity_command(1, editor::MUTE_MEMBER, muting.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("a mute")
    };
    assert_eq!(any.type_url, editor::CHANNEL_MUTE_TYPE);
    let mute = editor::ChannelMute::decode(any.value.as_slice()).unwrap();
    assert_eq!(mute.reason, "cool off");
    let heard = next_of(&mut as_bo, editor::MEMBER_MUTED).await;
    assert_eq!(
        editor::ChannelMute::decode(heard.payload.as_slice()).unwrap(),
        mute
    );

    // Bo may not mute (members of a team can't time anyone out). Until the
    // relay has his mute he can't see #general at all.
    node.relay_all().await;
    let back = editor::MuteMember {
        principal_id: ada_id.as_bytes().to_vec(),
        ..muting.clone()
    };
    send(
        &mut as_bo,
        &identity_command(2, editor::MUTE_MEMBER, back.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_bo).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, editor::NO_MUTE)
    );

    let unmuting = editor::UnmuteMember {
        channel_id: general,
        principal_id: bo_id.as_bytes().to_vec(),
    };
    send(
        &mut as_ada,
        &identity_command(3, editor::UNMUTE_MEMBER, unmuting.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("unmuted")
    };
    let heard = next_of(&mut as_bo, editor::MEMBER_UNMUTED).await;
    let ended = editor::ChannelMute::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(
        (ended.principal_id, ended.until_ms),
        (bo_id.as_bytes().to_vec(), 0)
    );
    node.stop().await;
}
