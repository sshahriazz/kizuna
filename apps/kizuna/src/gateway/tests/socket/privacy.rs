//! Deleting the account on the wire (slice 14.2): without the words it is
//! refused; with them Ada's Mac hears it scheduled and her phone hears
//! `compliance.data_request_updated`; the phone undoes it and the Mac
//! hears that. The asking connection never hears its own update.

use kizuna_contract_compliance::{self as compliance, Message as _};

use super::*;

/// `command`'s ok answer as a [`compliance::DataRequest`], with the events
/// met before it.
async fn ask(
    ws: &mut Client,
    command: &Frame,
) -> (
    compliance::DataRequest,
    Vec<kizuna_contract_envelope::Event>,
) {
    send(ws, command).await;
    let (answer, events) = reply_keeping_events(ws).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("ok, got {answer:?}")
    };
    assert_eq!(any.type_url, compliance::DATA_REQUEST_TYPE);
    (
        compliance::DataRequest::decode(any.value.as_slice()).unwrap(),
        events,
    )
}

fn erase(req_id: u64, words: &str) -> Frame {
    identity_command(
        req_id,
        compliance::REQUEST_ACCOUNT_ERASURE,
        compliance::RequestAccountErasure {
            confirm: words.into(),
        }
        .encode_to_vec(),
    )
}

#[tokio::test]
async fn deleting_my_account_is_scheduled_and_undone_on_every_device() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let mac = node.sign_in("ada", "Ada's Mac").await;
    let phone = node.sign_in("ada", "Ada's Phone").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_phone, _) = node.open_as(&phone.token).await;

    // Without the words: refused, nothing scheduled.
    send(&mut on_mac, &erase(1, "delete it")).await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Invalid);

    // With them: scheduled; the phone hears it, the Mac only answers.
    let (scheduled, own) = ask(&mut on_mac, &erase(2, compliance::CONFIRM_WORDS)).await;
    assert_eq!(scheduled.status(), compliance::DataRequestStatus::Scheduled);
    assert!(scheduled.grace_ends_at_ms > scheduled.requested_at_ms);
    assert!(
        own.iter()
            .all(|e| e.r#type != compliance::DATA_REQUEST_UPDATED)
    );
    let heard = next_of(&mut on_phone, compliance::DATA_REQUEST_UPDATED).await;
    let heard = compliance::DataRequest::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard, scheduled);

    // The phone undoes it; the Mac hears.
    let undo = identity_command(
        3,
        compliance::CANCEL_ACCOUNT_ERASURE,
        compliance::CancelAccountErasure {}.encode_to_vec(),
    );
    let (undone, _) = ask(&mut on_phone, &undo).await;
    assert_eq!(undone.status(), compliance::DataRequestStatus::Cancelled);
    assert_eq!(undone.id, scheduled.id);
    let heard = next_of(&mut on_mac, compliance::DATA_REQUEST_UPDATED).await;
    let heard = compliance::DataRequest::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard.status(), compliance::DataRequestStatus::Cancelled);
    node.stop().await;
}
