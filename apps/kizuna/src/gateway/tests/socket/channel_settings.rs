//! A channel's settings and details on the wire (slices 5.3, 5.4): Ada
//! makes #design in a team, renames it and Bo hears; he reads its details;
//! she archives it with a key, Bo hears,
//! and the retry gets the same answer without telling him again.

use kizuna_contract_conversation::details;
use kizuna_contract_conversation::settings as contract;
use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_envelope::v1::Command;

use super::*;

#[tokio::test]
async fn renaming_and_archiving_reach_those_who_see_the_channel() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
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

    send(
        &mut as_ada,
        &identity_command(
            2,
            contract::UPDATE_CHANNEL,
            contract::UpdateChannel {
                channel_id: design.id.clone(),
                name: Some("pixels".into()),
                topic: Some("All things pixels".into()),
                place: None,
                slowmode_seconds: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("renamed")
    };
    assert_eq!(any.type_url, contract::CHANNEL_UPDATED_TYPE);
    let renamed = contract::ChannelUpdated::decode(any.value.as_slice()).unwrap();
    assert_eq!(renamed.name, "pixels");
    let heard = next_of(&mut as_bo, contract::CHANNEL_UPDATED).await;
    assert_eq!(
        contract::ChannelUpdated::decode(heard.payload.as_slice()).unwrap(),
        renamed
    );

    // Bo reads its details: Ada made it and is the one in it.
    send(
        &mut as_bo,
        &identity_command(
            5,
            details::FETCH_CHANNEL_DETAILS,
            details::FetchChannelDetails {
                channel_id: design.id.clone(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("details")
    };
    assert_eq!(any.type_url, details::CHANNEL_DETAILS_TYPE);
    let about = details::ChannelDetails::decode(any.value.as_slice()).unwrap();
    assert_eq!(about.channel.unwrap().name, "pixels");
    assert!(!about.everyone && !about.can_manage);
    assert_eq!(about.member_ids, [ada_id.as_bytes().to_vec()]);

    let key = uuid::Uuid::now_v7();
    let archive = |req_id| {
        frame(Body::Command(Command {
            req_id,
            idempotency_key: key.as_bytes().to_vec(),
            r#type: contract::ARCHIVE_CHANNEL.to_owned(),
            payload: contract::ArchiveChannel {
                channel_id: design.id.clone(),
            }
            .encode_to_vec(),
            ..Command::default()
        }))
    };
    send(&mut as_ada, &archive(3)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("archived")
    };
    let archived = contract::ChannelArchived::decode(any.value.as_slice()).unwrap();
    assert_eq!(archived.channel_id, design.id);
    let heard = next_of(&mut as_bo, contract::CHANNEL_ARCHIVED).await;
    assert_eq!(
        contract::ChannelArchived::decode(heard.payload.as_slice()).unwrap(),
        archived
    );
    // The retry: the same answer.
    send(&mut as_ada, &archive(4)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("replayed")
    };
    assert_eq!(
        contract::ChannelArchived::decode(any.value.as_slice()).unwrap(),
        archived
    );
}
