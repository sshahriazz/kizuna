//! Alerts on the wire (slice 13.2): a mention alerts every session of the
//! person mentioned; in do not disturb they are told in the inbox but not
//! alerted; at level all (13.3) every message alerts.

use kizuna_contract_identity::presence::{self as presence, PresenceState};
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate::{self as readstate, Message as _};

use super::*;

#[tokio::test]
async fn a_mention_alerts_unless_do_not_disturb() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;
    let mention = |req_id: u64, text: &str| {
        identity_command(
            req_id,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: format!("{} {text}", user_token(ada_id.as_bytes())),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        )
    };

    // Alerted: the inbox item, then the alert.
    send(&mut as_bo, &mention(1, "the deck?")).await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    next_of(&mut as_ada, readstate::NOTIFICATION_CREATED).await;
    let e = next_event(&mut as_ada).await;
    assert_eq!(e.r#type, readstate::ALERT);
    let alert = readstate::Alert::decode(e.payload.as_slice()).unwrap();
    assert_eq!(alert.kind(), readstate::AlertKind::Mention);
    assert!(alert.text.ends_with("the deck?"));

    // Do not disturb: told in the inbox, no alert (the ping comes next).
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
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    send(&mut as_bo, &mention(3, "later")).await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    next_of(&mut as_ada, readstate::NOTIFICATION_CREATED).await;
    send(&mut as_ada, &command(4, "gateway.ping")).await;
    assert_eq!(
        next_reply(&mut as_ada).await.req_id,
        4,
        "no alert before it"
    );
    node.stop().await;
}

/// At level all (13.3) every plain message in the channel alerts, as it
/// is delivered.
#[tokio::test]
async fn at_level_all_every_message_alerts() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;
    send(
        &mut as_ada,
        &identity_command(
            1,
            readstate::SET_NOTIFICATION_PREFS,
            readstate::SetNotificationPrefs {
                levels: vec![readstate::LevelPref {
                    scope_kind: readstate::ScopeKind::Global.into(),
                    scope_id: Vec::new(),
                    level: readstate::NotifyLevel::All.into(),
                }],
                ..readstate::SetNotificationPrefs::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    send(
        &mut as_bo,
        &identity_command(
            2,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: "lunch?".into(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    let e = next_of(&mut as_ada, readstate::ALERT).await;
    let alert = readstate::Alert::decode(e.payload.as_slice()).unwrap();
    assert_eq!(alert.kind(), readstate::AlertKind::Message);
    assert_eq!((alert.text.as_str(), alert.channel_id), ("lunch?", general));
    node.stop().await;
}

/// An urgent mention (follow-up of 13.3): Bo is inside his schedule with
/// urgent bypass on; Ada, who manages the workspace, sends `@everyone`:
/// Bo is alerted at once, marked urgent.
#[tokio::test]
async fn an_admins_everyone_passes_the_schedule_with_urgent_bypass() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;
    send(
        &mut as_bo,
        &identity_command(
            1,
            readstate::SET_NOTIFICATION_PREFS,
            readstate::SetNotificationPrefs {
                dnd_schedule: Some(readstate::DndSchedule {
                    enabled: true,
                    from_minute: 0,
                    to_minute: 0,
                    days: readstate::ALL_DAYS,
                    urgent_bypass: true,
                    timezone: "UTC".into(),
                }),
                ..Default::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    send(
        &mut as_ada,
        &identity_command(
            2,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: "<!everyone> fire drill".into(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    let e = next_of(&mut as_bo, readstate::ALERT).await;
    let alert = readstate::Alert::decode(e.payload.as_slice()).unwrap();
    assert_eq!(alert.kind(), readstate::AlertKind::Mention);
    assert!(alert.urgent && alert.notification_id.is_empty());
    assert!(alert.text.ends_with("fire drill"));
    node.stop().await;
}
