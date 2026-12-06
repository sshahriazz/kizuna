//! Profile editing on the wire (slice 3.4): Ada changes her profile on her
//! Mac; her phone and Bo, who has her on screen (watching her presence),
//! hear it as it is now; Cy, who shares no workspace with her and so can't
//! watch her, hears nothing. A bad field is refused and nobody hears. A
//! custom status (slice 8.4) is told the same way, on the profile.

use kizuna_contract_identity::presence;
use kizuna_contract_identity::profiles::{self, Message as _};
use kizuna_contract_identity::status;

use super::*;

fn update(req_id: u64, asked: profiles::UpdateProfile) -> Frame {
    identity_command(req_id, profiles::UPDATE_PROFILE, asked.encode_to_vec())
}

/// The next `identity.profile_updated`, past other events.
async fn next_profile(ws: &mut Client) -> profiles::Profile {
    let e = next_of(ws, profiles::PROFILE_UPDATED).await;
    profiles::ProfileUpdated::decode(e.payload.as_slice())
        .unwrap()
        .profile
        .unwrap()
}

#[tokio::test]
async fn a_profile_change_reaches_those_who_see_it() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let phone = node.sign_in_admin("ada", "Ada's Phone").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut on_mac, _) = node.open_as(&ada.token).await;
    let (mut on_phone, _) = node.open_as(&phone.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (mut as_cy, _) = node.open_as(&cy.token).await;
    team_of_two(&node, ada_id, &mut on_mac, &mut as_bo).await;
    let watch = |req_id| {
        identity_command(
            req_id,
            presence::SUBSCRIBE_PRESENCE,
            presence::SubscribePresence {
                principal_ids: vec![ada_id.as_bytes().to_vec()],
            }
            .encode_to_vec(),
        )
    };
    for ws in [&mut as_bo, &mut as_cy] {
        send(ws, &watch(1)).await;
        reply_past_events(ws).await;
    }

    send(
        &mut on_mac,
        &update(
            2,
            profiles::UpdateProfile {
                title: Some("Founder".into()),
                timezone: Some("Africa/Lagos".into()),
                ..profiles::UpdateProfile::default()
            },
        ),
    )
    .await;
    let (answer, own) = reply_keeping_events(&mut on_mac).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("updated, got {answer:?}")
    };
    assert_eq!(any.type_url, profiles::PROFILE_TYPE);
    let now = profiles::Profile::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (now.title.as_str(), now.timezone.as_str()),
        ("Founder", "Africa/Lagos")
    );
    assert!(own.iter().all(|e| e.r#type != profiles::PROFILE_UPDATED));
    assert_eq!(next_profile(&mut on_phone).await, now);
    assert_eq!(next_profile(&mut as_bo).await, now);

    let in_a_day = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
        + 24 * 60 * 60 * 1000;
    let holiday = status::SetStatus {
        emoji: "🌴".into(),
        text: "On holiday".into(),
        expires_at_ms: in_a_day,
    };
    let frame = identity_command(5, status::SET_STATUS, holiday.encode_to_vec());
    send(&mut on_mac, &frame).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("status set")
    };
    let now = profiles::Profile::decode(any.value.as_slice()).unwrap();
    let shown = status::CustomStatus {
        emoji: holiday.emoji,
        text: holiday.text,
        expires_at_ms: in_a_day,
    };
    assert_eq!(now.status.as_ref(), Some(&shown));
    assert_eq!(next_profile(&mut on_phone).await, now);
    assert_eq!(next_profile(&mut as_bo).await, now);

    // Refused: nobody hears. Cy heard nothing all along.
    send(
        &mut on_mac,
        &update(
            3,
            profiles::UpdateProfile {
                display_name: Some(String::new()),
                ..profiles::UpdateProfile::default()
            },
        ),
    )
    .await;
    let Some(reply::Result::Error(err)) = reply_past_events(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(err.message, profiles::NAME_EMPTY);
    for ws in [&mut as_bo, &mut as_cy] {
        send(ws, &watch(4)).await;
        let (_, events) = reply_keeping_events(ws).await;
        assert!(events.iter().all(|e| e.r#type != profiles::PROFILE_UPDATED));
    }
    node.stop().await;
}
