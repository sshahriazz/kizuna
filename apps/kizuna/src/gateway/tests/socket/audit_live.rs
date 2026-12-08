//! The live workspace log on the wire (follow-up 10.5): Ada has her
//! team's log open and hears a new entry as it is written; Bo, refused
//! the log, hears nothing; once Ada reads her own activity instead, the
//! team's entries stop coming.

use kizuna_contract_audit::{self as audit, Message as _};
use kizuna_contract_conversation::settings as conv;

use super::*;
use crate::audit_live::LiveLog;

fn fetch(req_id: u64, workspace: &[u8]) -> Frame {
    identity_command(
        req_id,
        audit::FETCH_AUDIT_EVENTS,
        audit::FetchAuditEvents {
            workspace_id: workspace.to_vec(),
            ..audit::FetchAuditEvents::default()
        }
        .encode_to_vec(),
    )
}

fn slow(req_id: u64, channel: &[u8], seconds: u32) -> Frame {
    identity_command(
        req_id,
        conv::UPDATE_CHANNEL,
        conv::UpdateChannel {
            channel_id: channel.to_vec(),
            slowmode_seconds: Some(seconds),
            ..conv::UpdateChannel::default()
        }
        .encode_to_vec(),
    )
}

#[tokio::test]
async fn an_open_workspace_log_hears_new_entries() {
    let Some(node) = DbNode::start_with_spicedb().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let mut live = LiveLog::new(node.workspaces.clone(), node.gateway.sessions().clone());
    assert_eq!(live.run_once().await.unwrap(), 0, "the first read marks");

    // Ada opens the log; Bo may not.
    send(&mut as_ada, &fetch(1, &made.id)).await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("the log")
    };
    send(&mut as_bo, &fetch(1, &made.id)).await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_bo).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Forbidden);

    // A change is logged; the next read pushes it to Ada's open log only.
    send(&mut as_ada, &slow(2, &general, 30)).await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("slowed")
    };
    assert_eq!(live.run_once().await.unwrap(), 1, "one connection told");
    let heard = loop {
        match next_any(&mut as_ada).await {
            Some(Body::Event(e)) if e.r#type == audit::EVENT_RECORDED => {
                break audit::EventRecorded::decode(e.payload.as_slice())
                    .unwrap()
                    .event
                    .unwrap();
            }
            Some(_) => {}
            None => panic!("closed before the entry"),
        }
    };
    assert_eq!(heard.action, audit::SLOW_MODE_CHANGED);
    assert_eq!(heard.target_id, general);
    assert!(heard.chain_verified);
    assert_eq!(live.run_once().await.unwrap(), 0, "nothing twice");

    // Reading her own activity closes it: the next change isn't pushed.
    send(&mut as_ada, &fetch(3, &[])).await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("her own")
    };
    send(&mut as_ada, &slow(4, &general, 0)).await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("slowed")
    };
    assert_eq!(live.run_once().await.unwrap(), 0);
    node.stop().await;
}
