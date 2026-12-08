//! Urgent mentions (follow-up of 13.3) against a real PostgreSQL and
//! SpiceDB, as the workspace tests: the matrix of what passes the do not
//! disturb schedule.

use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::mentions::user_token;
use kizuna_contract_readstate::{self as readstate, NotifyLevel as L, ScopeKind as S};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::dnd_summary::tests::say;
use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Posted, Workspaces};

/// How Cy takes alerts.
#[derive(Debug, Clone, Copy)]
enum Cy {
    /// No schedule.
    Free,
    /// Inside her schedule, urgent bypass on.
    Bypass,
    /// Inside her schedule, urgent bypass off.
    Resting,
    /// Bypass on, but everything muted.
    BypassMuted,
    /// Bypass on, but her level is nothing.
    BypassNothing,
}

async fn put(w: &Workspaces, cy: Uuid, how: Cy) {
    let (on, urgent, muted, nothing) = match how {
        Cy::Free => (false, false, false, false),
        Cy::Bypass => (true, true, false, false),
        Cy::Resting => (true, false, false, false),
        Cy::BypassMuted => (true, true, true, false),
        Cy::BypassNothing => (true, true, false, true),
    };
    w.set_notification_prefs(
        cy,
        &readstate::SetNotificationPrefs {
            prefs: vec![readstate::NotificationPref {
                scope_kind: S::Global.into(),
                scope_id: Vec::new(),
                muted,
                muted_until_ms: 0,
            }],
            levels: vec![readstate::LevelPref {
                scope_kind: S::Global.into(),
                scope_id: Vec::new(),
                level: if nothing { L::Nothing } else { L::Default }.into(),
            }],
            dnd_schedule: Some(readstate::DndSchedule {
                enabled: on,
                from_minute: 0,
                to_minute: 0,
                days: readstate::ALL_DAYS,
                urgent_bypass: urgent,
                timezone: "UTC".into(),
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

/// Whether `posted` alerts `cy` (at the send or at delivery, `here` being
/// connected), and marked urgent.
async fn alert_for(w: &Workspaces, here: &[Uuid], posted: &Posted, cy: Uuid) -> Option<bool> {
    let at_delivery = w.broad_alerts(posted, here).await;
    posted
        .alerts
        .iter()
        .chain(&at_delivery)
        .find(|(who, _)| *who == cy)
        .map(|(_, a)| a.urgent)
}

/// With her urgent bypass on and inside her schedule, Cy is alerted (and
/// it is marked urgent) by a DM, a group DM, and an `@everyone` or
/// `@here` from Ada, who manages the workspace; not by a direct mention,
/// even Ada's, nor by Bo's `@everyone`. Outside her schedule the same
/// alert as ever (anyone's `@everyone` alerts as a mention, Bo's too);
/// with the bypass off, nothing passes; never through a mute or level
/// nothing.
#[tokio::test]
async fn urgent_mentions_pass_the_schedule_and_nothing_else_does() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let dm = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(cy)],
            },
        )
        .await
        .unwrap();
    let group = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(cy), bytes(ada)],
            },
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let here = [ada, bo, cy];
    let at_cy = user_token(cy.as_bytes());

    // What each sends, and whether it is urgent for those it reaches.
    let sends: [(&str, Uuid, &[u8], String); 7] = [
        ("a DM", bo, &dm.channel_id, "psst".into()),
        ("a group DM", bo, &group.channel_id, "all of us".into()),
        (
            "Ada's @everyone",
            ada,
            &general,
            "<!everyone> fire drill".into(),
        ),
        ("Ada's @here", ada, &general, "<!here> stand-up".into()),
        ("Ada mentions Cy", ada, &general, format!("{at_cy} hi")),
        ("Bo's @everyone", bo, &general, "<!everyone> cake".into()),
        ("Bo mentions Cy", bo, &general, format!("{at_cy} hey")),
    ];
    let urgent_kind = [true, true, true, true, false, false, false];
    // Outside the schedule, at the default level: who is alerted at all.
    let alerts_free = [true, true, true, true, true, true, true];

    for how in [
        Cy::Free,
        Cy::Bypass,
        Cy::Resting,
        Cy::BypassMuted,
        Cy::BypassNothing,
    ] {
        put(&w, cy, how).await;
        for (i, (what, from, channel, text)) in sends.iter().enumerate() {
            let posted = say(&w, *from, channel, text).await;
            if i == 2 || i == 3 {
                assert!(posted.urgent, "{what} is urgent");
            }
            if i == 5 {
                assert!(
                    posted.broad && !posted.urgent,
                    "{what} is broad, not urgent"
                );
            }
            let want = match how {
                Cy::Free => alerts_free[i].then_some(false),
                Cy::Bypass => urgent_kind[i].then_some(true),
                Cy::Resting | Cy::BypassMuted | Cy::BypassNothing => None,
            };
            assert_eq!(
                alert_for(&w, &here, &posted, cy).await,
                want,
                "{what} with Cy {how:?}"
            );
        }
    }
    // Never its author; an admin's @everyone alerts Bo as a mention.
    put(&w, cy, Cy::Free).await;
    let drill = say(&w, ada, &general, "<!channel> again").await;
    let got = w.broad_alerts(&drill, &here).await;
    let mut who: Vec<Uuid> = got.iter().map(|(p, _)| *p).collect();
    who.sort_unstable();
    let mut want = vec![bo, cy];
    want.sort_unstable();
    assert_eq!(who, want);
    assert!(got.iter().all(|(_, a)| {
        a.kind() == readstate::AlertKind::Mention && !a.urgent && a.notification_id.is_empty()
    }));
    world.finish().await;
}
