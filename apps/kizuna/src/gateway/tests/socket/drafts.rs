//! Drafts on the wire (slice 6.4): Ada writes on her Mac and her phone
//! hears each update; the phone reads the draft back after a number and
//! clears it, which the Mac hears; the writing connection never hears its
//! own update; Bo hears nothing and has no draft.

use kizuna_contract_messaging::{self as messaging, Message as _, drafts as d};

use super::*;

/// `command`'s ok answer, decoded as `T`, with the events met before it.
async fn ask<T: messaging::Message + Default>(
    ws: &mut Client,
    command: &Frame,
    type_url: &str,
) -> (T, Vec<kizuna_contract_envelope::Event>) {
    send(ws, command).await;
    let (answer, events) = reply_keeping_events(ws).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("ok, got {answer:?}")
    };
    assert_eq!(any.type_url, type_url);
    (T::decode(any.value.as_slice()).unwrap(), events)
}

fn update(req_id: u64, channel: &[u8], update: &[u8], clear: bool) -> Frame {
    identity_command(
        req_id,
        d::UPDATE_DRAFT,
        messaging::UpdateDraft {
            channel_id: channel.to_vec(),
            update: update.to_vec(),
            replaces_seq: 0,
            clear,
        }
        .encode_to_vec(),
    )
}

#[tokio::test]
async fn a_draft_follows_its_writer_across_devices() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let phone = node.sign_in_admin("ada", "Ada's Phone").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    assert_eq!(phone.principal.id, ada.principal.id);
    let (mut on_mac, _) = node.open_as(&ada.token).await;
    let (mut on_phone, _) = node.open_as(&phone.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut on_mac, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;

    // The Mac writes; the phone hears it as sent.
    let (saved, own): (messaging::DraftSaved, _) = ask(
        &mut on_mac,
        &update(1, &general, b"loro:hi", false),
        d::DRAFT_SAVED_TYPE,
    )
    .await;
    assert_eq!(saved.seq, 1);
    assert!(own.iter().all(|e| e.r#type != d::DRAFT_UPDATED));
    let heard = next_of(&mut on_phone, d::DRAFT_UPDATED).await;
    let heard = messaging::DraftUpdated::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(
        (
            heard.channel_id.as_slice(),
            heard.seq,
            heard.update.as_slice()
        ),
        (general.as_slice(), 1, b"loro:hi".as_slice())
    );

    // The phone lists and reads it back.
    let list = identity_command(
        2,
        d::FETCH_DRAFTS,
        messaging::FetchDrafts {}.encode_to_vec(),
    );
    let (drafts, _): (messaging::Drafts, _) = ask(&mut on_phone, &list, d::DRAFTS_TYPE).await;
    assert_eq!(drafts.drafts.len(), 1);
    assert_eq!(drafts.drafts[0].last_seq, 1);
    let read = identity_command(
        3,
        d::FETCH_DRAFT,
        messaging::FetchDraft {
            channel_id: general.clone(),
            after_seq: 0,
        }
        .encode_to_vec(),
    );
    let (draft, _): (messaging::Draft, _) = ask(&mut on_phone, &read, d::DRAFT_TYPE).await;
    assert_eq!(draft.updates.len(), 1);
    assert_eq!(draft.updates[0].update, b"loro:hi");

    // The phone clears it (sent); the Mac hears that, and never heard its
    // own update (the first draft event it meets is the clear).
    let (cleared, _): (messaging::DraftSaved, _) = ask(
        &mut on_phone,
        &update(4, &general, b"", true),
        d::DRAFT_SAVED_TYPE,
    )
    .await;
    assert_eq!(cleared.seq, 1);
    let (_, before): (messaging::Drafts, _) = ask(&mut on_mac, &list, d::DRAFTS_TYPE).await;
    let mut early = before;
    let heard = next_of_or(&mut on_mac, &mut early, d::DRAFT_UPDATED).await;
    let heard = messaging::DraftUpdated::decode(heard.payload.as_slice()).unwrap();
    assert!(heard.cleared && heard.seq == 1);
    assert!(
        early.iter().all(|e| e.r#type != d::DRAFT_UPDATED),
        "one draft event for the Mac: the clear"
    );

    // Bo has none, and heard nothing.
    let (his, events): (messaging::Drafts, _) = ask(&mut as_bo, &list, d::DRAFTS_TYPE).await;
    assert!(his.drafts.is_empty());
    assert!(events.iter().all(|e| e.r#type != d::DRAFT_UPDATED));
    node.stop().await;
}
