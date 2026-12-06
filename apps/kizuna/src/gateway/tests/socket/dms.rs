//! DMs on the wire (slice 9.1): the other person hears a new DM's first
//! message as a head with no workspace, then finds it in their list.

use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;

/// The next reply, past events.
async fn reply_past_events(ws: &mut Client) -> Reply {
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return r,
            Some(Body::Heartbeat(_) | Body::Event(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_dm_reaches_the_other_person_who_finds_it_in_their_list() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let bo_id = uuid::Uuid::parse_str(&bo.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;

    send(
        &mut as_ada,
        &identity_command(
            1,
            conv::OPEN_DM,
            conv::OpenDm {
                principal_ids: vec![bo_id.as_bytes().to_vec()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("opened")
    };
    assert_eq!(any.type_url, conv::DM_TYPE);
    let dm = conv::Dm::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;

    send(
        &mut as_ada,
        &identity_command(
            2,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: dm.channel_id.clone(),
                body: Some(messaging::Body {
                    text: "hi bo".into(),
                }),
                reply_to_id: Vec::new(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));

    // Bo, not subscribed, hears the head: the DM's channel, no workspace.
    let head = loop {
        let e = next_event(&mut as_bo).await;
        if e.r#type == messaging::CHANNEL_HEAD_ADVANCED
            && e.scope
                .as_ref()
                .is_some_and(|s| s.channel_id == dm.channel_id)
        {
            break e;
        }
    };
    assert!(head.scope.unwrap().workspace_id.is_empty());

    // His list has it, with the preview.
    send(
        &mut as_bo,
        &identity_command(
            3,
            conv::FETCH_DMS,
            conv::FetchDms::default().encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("listed")
    };
    let dms = conv::Dms::decode(any.value.as_slice()).unwrap();
    assert_eq!(dms.dms.len(), 1);
    assert_eq!(dms.dms[0].participant_ids, [ada_id.as_bytes().to_vec()]);
    assert_eq!(dms.dms[0].last_message.as_ref().unwrap().text, "hi bo");
    node.stop().await;
}
