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

/// The member list (4.3) orders a group by presence as the asker sees it:
/// Ada in do not disturb comes after Bo online, though "Ada" sorts first
/// by name; the group's total comes with the page.
#[tokio::test]
async fn the_member_list_puts_those_online_first() {
    use kizuna_contract_directory as directory;

    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let id =
        |s: &kizuna_module_identity::NewSession| uuid::Uuid::parse_str(&s.principal.id).unwrap();
    let (ada_id, bo_id) = (id(&ada), id(&bo));
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    send(
        &mut as_ada,
        &identity_command(
            1,
            presence::SET_PRESENCE,
            presence::SetPresence {
                state: PresenceState::Dnd.into(),
                ..presence::SetPresence::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    let list = |by_group| {
        identity_command(
            2,
            directory::FETCH_MEMBERS,
            directory::FetchMembers {
                workspace_id: made.id.clone(),
                by_group,
                ..directory::FetchMembers::default()
            }
            .encode_to_vec(),
        )
    };
    let members = |result| {
        let Some(reply::Result::Ok(any)) = result else {
            panic!("the members")
        };
        directory::Members::decode(any.value.as_slice()).unwrap()
    };
    let ids = |m: &directory::Members| -> Vec<Vec<u8>> {
        m.members.iter().map(|x| x.principal_id.clone()).collect()
    };

    send(&mut as_bo, &list(true)).await;
    let grouped = members(reply_past_events(&mut as_bo).await.result);
    let everyone = grouped.groups.last().unwrap();
    assert!(everyone.role_id.is_empty());
    assert_eq!(
        ids(&grouped)[grouped.members.len() - 2..],
        [bo_id.as_bytes().to_vec(), ada_id.as_bytes().to_vec()],
        "{grouped:?}"
    );
    assert_eq!(
        grouped.groups.iter().map(|g| g.total).sum::<u32>(),
        grouped.total
    );

    // Not grouped: by name.
    send(&mut as_bo, &list(false)).await;
    let plain = members(reply_past_events(&mut as_bo).await.result);
    assert_eq!(
        ids(&plain),
        [ada_id.as_bytes().to_vec(), bo_id.as_bytes().to_vec()]
    );
    assert!(plain.groups.is_empty());
}

/// `readstate.set_notification_prefs` with a schedule covering now.
fn schedule(req_id: u64, enabled: bool) -> Frame {
    use kizuna_contract_readstate as readstate;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let minute = u32::try_from(now / 60 % 1440).unwrap();
    identity_command(
        req_id,
        readstate::SET_NOTIFICATION_PREFS,
        readstate::SetNotificationPrefs {
            dnd_schedule: Some(readstate::DndSchedule {
                enabled,
                from_minute: (minute + 1440 - 60) % 1440,
                to_minute: (minute + 60) % 1440,
                days: 0b111_1111,
                urgent_bypass: false,
                timezone: "UTC".into(),
            }),
            ..Default::default()
        }
        .encode_to_vec(),
    )
}

/// The do not disturb schedule as presence (follow-up of 13.3): kept
/// while it covers now, Ada shows as do not disturb to Bo until its end,
/// flipped by the node's timer; turned off, as she chose again.
#[tokio::test]
async fn others_see_someone_inside_their_schedule_as_do_not_disturb() {
    use crate::gateway::presence::schedule::ScheduleClock;
    use kizuna_kernel::{LongLived as _, Pace};

    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    // The timer, as the server runs it.
    let mut clock = ScheduleClock::new(node.gateway.presence().clone(), node.workspaces.clone());
    let timer = tokio::spawn(async move {
        loop {
            if let Pace::After(wait) = clock.step().await {
                tokio::time::sleep(wait).await;
            }
        }
    });
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let id =
        |s: &kizuna_module_identity::NewSession| uuid::Uuid::parse_str(&s.principal.id).unwrap();
    let ada_id = id(&ada);
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    send(&mut as_bo, &watch(1, &[ada_id])).await;
    assert_eq!(
        presences(&mut as_bo).await,
        [(ada_id.as_bytes().to_vec(), PresenceState::Online)]
    );

    send(&mut as_ada, &schedule(2, true)).await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_presence(&mut as_bo).await;
    assert_eq!(heard.state(), PresenceState::Dnd);
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    assert!(
        heard.dnd_until_ms > now_ms && heard.dnd_until_ms <= now_ms + 3_600_000,
        "until the window's end: {}",
        heard.dnd_until_ms
    );
    // Not chosen: presence doesn't silence alerts (the schedule holds them).
    assert!(!node.gateway.presence().in_dnd(ada_id));

    send(&mut as_ada, &schedule(3, false)).await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    assert_eq!(
        next_presence(&mut as_bo).await.state(),
        PresenceState::Online
    );
    timer.abort();
    node.stop().await;
}
