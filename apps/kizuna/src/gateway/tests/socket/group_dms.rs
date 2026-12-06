//! Group DMs on the wire (slice 9.2): Ada opens a group with Bo and Cy; Bo
//! names it and the others hear it as they see it; Cy leaves and the two
//! left hear the group without her.

use kizuna_contract_conversation::group_dms::{
    DM_UPDATED, DmUpdated, LEAVE_GROUP_DM, LeaveGroupDm, RENAME_GROUP_DM, RenameGroupDm,
};
use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_directory as directory;

use super::*;

/// The next `conversation.dm_updated`, past other events.
async fn next_dm(ws: &mut Client) -> conv::Dm {
    let e = next_of(ws, DM_UPDATED).await;
    DmUpdated::decode(e.payload.as_slice()).unwrap().dm.unwrap()
}

/// The reply's `Dm`.
async fn dm_reply(ws: &mut Client) -> conv::Dm {
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("a DM")
    };
    assert_eq!(any.type_url, conv::DM_TYPE);
    conv::Dm::decode(any.value.as_slice()).unwrap()
}

#[tokio::test]
async fn a_group_dms_people_hear_its_changes() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let bo_id = uuid::Uuid::parse_str(&bo.principal.id).unwrap();
    let cy_id = uuid::Uuid::parse_str(&cy.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (mut as_cy, _) = node.open_as(&cy.token).await;
    team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    send(
        &mut as_cy,
        &identity_command(
            1,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_cy).await.result,
        Some(reply::Result::Ok(_))
    ));
    node.relay_all().await;

    let open = conv::OpenDm {
        principal_ids: vec![bo_id.as_bytes().to_vec(), cy_id.as_bytes().to_vec()],
    };
    send(
        &mut as_ada,
        &identity_command(2, conv::OPEN_DM, open.encode_to_vec()),
    )
    .await;
    let group = dm_reply(&mut as_ada).await;
    assert!(group.group);
    node.relay_all().await;

    let rename = RenameGroupDm {
        channel_id: group.channel_id.clone(),
        name: "Launch crew".into(),
    };
    send(
        &mut as_bo,
        &identity_command(3, RENAME_GROUP_DM, rename.encode_to_vec()),
    )
    .await;
    assert_eq!(dm_reply(&mut as_bo).await.name, "Launch crew");
    for (ws, me) in [(&mut as_ada, ada_id), (&mut as_cy, cy_id)] {
        let seen = next_dm(ws).await;
        assert_eq!(seen.name, "Launch crew");
        assert_eq!(seen.participant_ids.len(), 2);
        assert!(!seen.participant_ids.contains(&me.as_bytes().to_vec()));
    }

    let leave = LeaveGroupDm {
        channel_id: group.channel_id.clone(),
    };
    send(
        &mut as_cy,
        &identity_command(4, LEAVE_GROUP_DM, leave.encode_to_vec()),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_cy).await.result,
        Some(reply::Result::Ok(_))
    ));
    let seen = next_dm(&mut as_ada).await;
    assert_eq!(seen.participant_ids, vec![bo_id.as_bytes().to_vec()]);
    let seen = next_dm(&mut as_bo).await;
    assert_eq!(seen.participant_ids, vec![ada_id.as_bytes().to_vec()]);
    node.stop().await;
}
