//! Security activity on the wire (slice 3.5): Ada's Mac hears her phone
//! sign in from a new device, and that session end, as they're recorded;
//! the Mac reads them back, newest first. Bo reads none of hers.

use kizuna_contract_audit::{self as audit, Message as _};

use super::*;

/// The next `audit.event_recorded`, past other frames.
async fn next_recorded(ws: &mut Client) -> audit::AuditEvent {
    loop {
        match next_any(ws).await {
            Some(Body::Event(e)) if e.r#type == audit::EVENT_RECORDED => {
                return audit::EventRecorded::decode(e.payload.as_slice())
                    .unwrap()
                    .event
                    .unwrap();
            }
            Some(_) => {}
            None => panic!("closed before an audit event"),
        }
    }
}

fn fetch(req_id: u64, kinds: &[audit::SecurityKind]) -> Frame {
    identity_command(
        req_id,
        audit::FETCH_AUDIT_EVENTS,
        audit::FetchAuditEvents {
            kinds: kinds.iter().map(|k| (*k).into()).collect(),
            ..audit::FetchAuditEvents::default()
        }
        .encode_to_vec(),
    )
}

async fn events(ws: &mut Client, req_id: u64, kinds: &[audit::SecurityKind]) -> audit::AuditEvents {
    send(ws, &fetch(req_id, kinds)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("the events")
    };
    assert_eq!(any.type_url, audit::AUDIT_EVENTS_TYPE);
    audit::AuditEvents::decode(any.value.as_slice()).unwrap()
}

#[tokio::test]
async fn a_new_sign_in_and_its_end_reach_the_other_devices_and_are_listed() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let mac = node.sign_in("ada", "Ada's Mac").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let phone = node.sign_in("ada", "Ada's Phone").await;
    let heard = next_recorded(&mut on_mac).await;
    assert_eq!(
        (
            heard.action.as_str(),
            heard.kind(),
            heard.device.as_str(),
            heard.session_id.as_slice()
        ),
        (
            audit::SIGNED_IN_NEW_DEVICE,
            audit::SecurityKind::NewDevice,
            "Ada's Phone",
            phone.session_id.as_bytes().as_slice()
        )
    );
    node.identity.sign_out(phone.session_id).await.unwrap();
    let ended = next_recorded(&mut on_mac).await;
    assert_eq!(
        (ended.action.as_str(), ended.detail.as_str()),
        (audit::SESSION_ENDED, "Signed out")
    );

    let all = events(&mut on_mac, 1, &[]).await;
    let actions: Vec<&str> = all.events.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            audit::SESSION_ENDED,
            audit::SIGNED_IN_NEW_DEVICE,
            audit::SIGNED_IN_NEW_DEVICE
        ]
    );
    assert_eq!((all.total, all.more), (3, false));
    let ended_only = events(&mut on_mac, 2, &[audit::SecurityKind::EndedSession]).await;
    assert_eq!(ended_only.events.len(), 1);

    // Bo's own list is empty; a kind that doesn't exist is refused.
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let his = events(&mut as_bo, 1, &[audit::SecurityKind::EndedSession]).await;
    assert!(his.events.is_empty());
    send(
        &mut as_bo,
        &identity_command(
            2,
            audit::FETCH_AUDIT_EVENTS,
            audit::FetchAuditEvents {
                kinds: vec![42],
                ..Default::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_bo).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Invalid);
    node.stop().await;
}
