//! Presence on the wire (slice 8.1): watching only people one shares a
//! workspace with, and hearing them change.

use kizuna_contract_identity::presence::{self, Message as _, PresenceState};

use super::*;

fn watch(req_id: u64, people: &[uuid::Uuid]) -> Frame {
    identity_command(
        req_id,
        presence::SUBSCRIBE_PRESENCE,
        presence::SubscribePresence {
            principal_ids: people.iter().map(|p| p.as_bytes().to_vec()).collect(),
        }
        .encode_to_vec(),
    )
}

/// The next reply, past events from the join ("bo joined").
async fn reply_past_events(ws: &mut Client) -> Reply {
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return r,
            Some(Body::Heartbeat(_) | Body::Event(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

/// The next `identity.presence_changed`, past other events.
async fn next_presence(ws: &mut Client) -> presence::Presence {
    for _ in 0..10 {
        let e = next_event(ws).await;
        if e.r#type == presence::PRESENCE_CHANGED {
            return presence::Presence::decode(e.payload.as_slice()).unwrap();
        }
    }
    panic!("no presence change");
}

async fn presences(ws: &mut Client) -> Vec<(Vec<u8>, PresenceState)> {
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("watched")
    };
    assert_eq!(any.type_url, presence::PRESENCES_TYPE);
    presence::Presences::decode(any.value.as_slice())
        .unwrap()
        .presences
        .into_iter()
        .map(|p| {
            let state = p.state();
            (p.principal_id, state)
        })
        .collect()
}

#[tokio::test]
async fn members_watch_each_other_and_strangers_are_left_out() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let id =
        |s: &kizuna_module_identity::NewSession| uuid::Uuid::parse_str(&s.principal.id).unwrap();
    let (ada_id, bo_id, cy_id) = (id(&ada), id(&bo), id(&cy));
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (_as_cy, _) = node.open_as(&cy.token).await;
    team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;

    // Bo watches Ada, Cy (no workspace in common) and himself.
    send(&mut as_bo, &watch(1, &[ada_id, cy_id, bo_id])).await;
    let now = presences(&mut as_bo).await;
    assert_eq!(
        now,
        [
            (ada_id.as_bytes().to_vec(), PresenceState::Online),
            (bo_id.as_bytes().to_vec(), PresenceState::Online),
        ],
        "Cy is left out, as an unknown id"
    );

    // Ada chooses do not disturb: Bo hears it; Ada has the reply.
    send(
        &mut as_ada,
        &identity_command(
            2,
            presence::SET_PRESENCE,
            presence::SetPresence {
                state: PresenceState::Dnd.into(),
                ..presence::SetPresence::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("set")
    };
    let mine = presence::Presence::decode(any.value.as_slice()).unwrap();
    assert_eq!(mine.state(), PresenceState::Dnd);
    let heard = next_presence(&mut as_bo).await;
    assert_eq!(heard.state(), PresenceState::Dnd);
    assert_eq!(heard.principal_id, ada_id.as_bytes().to_vec());

    // Offline isn't a choice; too many at once is refused.
    send(
        &mut as_ada,
        &identity_command(
            3,
            presence::SET_PRESENCE,
            presence::SetPresence {
                state: PresenceState::Offline.into(),
                ..presence::SetPresence::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Error(_))
    ));
    let many: Vec<uuid::Uuid> = (0..=presence::WATCH_MAX)
        .map(|_| uuid::Uuid::now_v7())
        .collect();
    send(&mut as_bo, &watch(4, &many)).await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Error(_))
    ));
    node.stop().await;
}
