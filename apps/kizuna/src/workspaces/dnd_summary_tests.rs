//! Alerts held through the do not disturb schedule and summarised when it
//! ends (follow-up of 13.3), against a real PostgreSQL and SpiceDB, as the
//! workspace tests. The clock is moved by making a window due.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kizuna_contract_conversation as conv;
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate::{self as readstate, AlertKind, AlertSummary};
use uuid::Uuid;

use super::super::files::tests::Team;
use super::super::messages::bytes;
use super::super::tests::relay_all;
use super::super::{Posted, Workspaces};

pub(in crate::workspaces) async fn say(
    w: &Workspaces,
    who: Uuid,
    channel: &[u8],
    text: &str,
) -> Posted {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
}

/// `who`'s schedule, on now (UTC, every day, an hour either side).
pub(in crate::workspaces) async fn on_now(w: &Workspaces, who: Uuid, urgent: bool) {
    let minute = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 60
        % 1440;
    let minute = u32::try_from(minute).unwrap();
    w.set_notification_prefs(
        who,
        &readstate::SetNotificationPrefs {
            dnd_schedule: Some(readstate::DndSchedule {
                enabled: true,
                from_minute: (minute + 1440 - 60) % 1440,
                to_minute: (minute + 60) % 1440,
                days: 0b111_1111,
                urgent_bypass: urgent,
                timezone: "UTC".into(),
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

/// Ends `who`'s window now (a moment after what came before).
pub(in crate::workspaces) async fn end_window(team: &Team, who: Uuid) {
    tokio::time::sleep(Duration::from_millis(5)).await;
    sqlx::query("UPDATE readstate.dnd_summaries SET due_at = now() WHERE principal_id = $1")
        .bind(who)
        .execute(&team.world.pool)
        .await
        .unwrap();
}

fn counts(s: &AlertSummary) -> (u32, u32, u32) {
    (s.mentions, s.reactions, s.direct_messages)
}

/// Inside the schedule nothing alerts; when the window ends one summary
/// counts what it held and is still unread (mentions, a reaction, a DM),
/// once; the next window counts only its own, without what is muted
/// since; a window that held nothing sends nothing; nobody else gets one.
#[tokio::test]
async fn a_window_held_is_summarised_once_when_it_ends() {
    let Some(team) = Team::new(4).await else {
        return;
    };
    let (w, ada, bo) = (&team.w, team.ada, team.bo);
    let general = team.general.clone();
    on_now(w, ada, false).await;

    // Two mentions, a reaction to her message and a DM: none alerts.
    let at_ada = user_token(ada.as_bytes());
    assert!(
        say(w, bo, &general, &format!("{at_ada} one"))
            .await
            .alerts
            .is_empty()
    );
    assert!(
        say(w, bo, &general, &format!("{at_ada} two"))
            .await
            .alerts
            .is_empty()
    );
    let hers = say(w, ada, &general, "mine").await;
    let (_, changed) = w
        .add_reaction(
            bo,
            &messaging::AddReaction {
                channel_id: general.clone(),
                message_id: hers.message.id.clone(),
                emoji: "🎉".into(),
            },
        )
        .await
        .unwrap();
    assert!(changed.is_some_and(|c| !c.alert));
    let dm = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(ada)],
            },
        )
        .await
        .unwrap();
    relay_all(&team.access).await;
    assert!(say(w, bo, &dm.channel_id, "psst").await.alerts.is_empty());
    say(w, bo, &dm.channel_id, "psst again").await;

    // Not over yet: nothing.
    assert!(w.dnd_summaries().await.unwrap().is_empty());
    end_window(&team, ada).await;
    let summaries = w.dnd_summaries().await.unwrap();
    assert_eq!(summaries.len(), 1);
    let (who, alert) = &summaries[0];
    assert_eq!(*who, ada);
    assert_eq!(alert.kind(), AlertKind::Summary);
    let summary = alert.summary.as_ref().unwrap();
    assert_eq!(counts(summary), (2, 1, 1));
    assert_eq!(alert.created_at_ms, summary.to_ms);
    assert!(summary.from_ms < summary.to_ms);
    assert!(alert.text.is_empty() && alert.channel_id.is_empty());
    // Once.
    assert!(w.dnd_summaries().await.unwrap().is_empty());

    // The next window: what was read before isn't counted again, and a
    // channel muted since isn't counted.
    w.set_notifications_read(
        ada,
        &readstate::SetNotificationsRead {
            all: true,
            read: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    say(w, bo, &general, &format!("{at_ada} three")).await;
    say(w, bo, &dm.channel_id, "and now?").await;
    w.set_notification_prefs(
        ada,
        &readstate::SetNotificationPrefs {
            prefs: vec![readstate::NotificationPref {
                scope_kind: readstate::ScopeKind::Channel.into(),
                scope_id: general.clone(),
                muted: true,
                muted_until_ms: 0,
            }],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    end_window(&team, ada).await;
    let summaries = w.dnd_summaries().await.unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(counts(summaries[0].1.summary.as_ref().unwrap()), (0, 0, 1));

    // Nothing held: nothing sent, and the window moves on.
    let before = w.readstate.dnd_planned(ada).await.unwrap().unwrap();
    end_window(&team, ada).await;
    assert!(w.dnd_summaries().await.unwrap().is_empty());
    let after = w.readstate.dnd_planned(ada).await.unwrap().unwrap();
    assert!(after.0 > before.0, "{before:?} {after:?}");
    // Bo has no schedule: no window, no summary.
    assert_eq!(w.readstate.dnd_planned(bo).await.unwrap(), None);
}
