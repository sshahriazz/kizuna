//! Levels, the do not disturb schedule and the alert decision (slice 13.3)
//! against a real PostgreSQL 18 (`KIZUNA_TEST_DATABASE_URL`; skipped
//! without it). Each test makes its own database and drops it.

use kizuna_module_readstate::{Hush, Level, Muted, ReadStates, Schedule, Scope};
use uuid::Uuid;

mod common;
use common::TestDb;

/// Monday 2026-12-07 00:00 UTC, in Unix days.
const MONDAY: i64 = 20_794;
const WEEKDAYS: i32 = 0b1_1111;

/// Unix ms of `day` days after that Monday at `hour:minute` UTC.
fn at(day: i64, hour: i64, minute: i64) -> i64 {
    ((MONDAY + day) * 86_400 + hour * 3_600 + minute * 60) * 1_000
}

fn schedule(from: i32, to: i32, days: i32, timezone: &str) -> Schedule {
    Schedule {
        enabled: true,
        from: from * 60,
        to: to * 60,
        days,
        urgent: false,
        timezone: timezone.into(),
    }
}

/// A day window, an overnight one across days (belonging to the day it
/// starts), all day, the days of the week, a time zone, and off.
#[tokio::test]
async fn the_schedule_follows_the_clock_in_its_time_zone() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let evenings = schedule(18, 9, WEEKDAYS, "UTC");
    for (when, on) in [
        (at(0, 19, 0), true),  // Monday evening
        (at(0, 8, 0), false),  // Monday morning: Sunday's night isn't on
        (at(1, 8, 59), true),  // Tuesday morning: Monday's night
        (at(1, 9, 0), false),  // over
        (at(0, 12, 0), false), // midday
        (at(5, 8, 0), true),   // Saturday morning: Friday's night
        (at(5, 19, 0), false), // Saturday evening
    ] {
        assert_eq!(r.dnd_at(&evenings, when).await.unwrap(), on, "{when}");
    }
    let mondays = schedule(9, 17, 0b1, "UTC");
    assert!(r.dnd_at(&mondays, at(0, 10, 0)).await.unwrap());
    assert!(!r.dnd_at(&mondays, at(0, 17, 0)).await.unwrap());
    assert!(!r.dnd_at(&mondays, at(1, 10, 0)).await.unwrap());
    let sundays = schedule(0, 0, 0b100_0000, "UTC");
    assert!(r.dnd_at(&sundays, at(6, 3, 0)).await.unwrap());
    assert!(!r.dnd_at(&sundays, at(7, 3, 0)).await.unwrap());
    // Tokyo is UTC+9: 01:00 UTC is 10:00 there, 10:00 UTC is 19:00.
    let tokyo = schedule(9, 17, 0b111_1111, "Asia/Tokyo");
    assert!(r.dnd_at(&tokyo, at(0, 1, 0)).await.unwrap());
    assert!(!r.dnd_at(&tokyo, at(0, 10, 0)).await.unwrap());
    let off = Schedule {
        enabled: false,
        ..evenings
    };
    assert!(!r.dnd_at(&off, at(0, 19, 0)).await.unwrap());
    db.drop().await;
}

/// Levels are kept per scope and cleared back to the default; a schedule
/// is kept only in a time zone the database knows.
#[tokio::test]
async fn levels_and_the_schedule_are_kept() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, ws, ch) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    r.set_level(ada, Scope::Global, Some(Level::All))
        .await
        .unwrap();
    r.set_level(ada, Scope::Workspace(ws), Some(Level::Nothing))
        .await
        .unwrap();
    r.set_level(ada, Scope::Channel(ch), Some(Level::Mentions))
        .await
        .unwrap();
    assert_eq!(
        r.levels(ada).await.unwrap(),
        [
            (Scope::Global, Level::All),
            (Scope::Workspace(ws), Level::Nothing),
            (Scope::Channel(ch), Level::Mentions),
        ]
    );
    r.set_level(ada, Scope::Workspace(ws), None).await.unwrap();
    assert_eq!(r.levels(ada).await.unwrap().len(), 2);

    assert_eq!(r.schedule(ada).await.unwrap(), None);
    let s = schedule(22, 7, WEEKDAYS, "Europe/Berlin");
    assert!(r.set_schedule(ada, &s).await.unwrap());
    assert_eq!(r.schedule(ada).await.unwrap(), Some(s.clone()));
    let nowhere = Schedule {
        timezone: "Mars/Olympus_Mons".into(),
        ..s.clone()
    };
    assert!(!r.set_schedule(ada, &nowhere).await.unwrap());
    assert_eq!(r.schedule(ada).await.unwrap(), Some(s));
    // Keeping a level kept the schedule, and the other way round.
    assert_eq!(r.levels(ada).await.unwrap().len(), 2);
    db.drop().await;
}

/// The decision over every combination: a channel's level over its
/// workspace's over the global one, mutes at any scope, the schedule; and
/// nobody with nothing set in the map.
#[tokio::test]
async fn the_decision_takes_the_nearest_level_mutes_and_the_schedule() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ws, ch, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let levels = [
        None,
        Some(Level::All),
        Some(Level::Mentions),
        Some(Level::Nothing),
    ];
    let mut expected = Vec::new();
    for global in levels {
        for workspace in levels {
            for channel in levels {
                let who = Uuid::now_v7();
                for (scope, level) in [
                    (Scope::Global, global),
                    (Scope::Workspace(ws), workspace),
                    (Scope::Channel(ch), channel),
                ] {
                    if level.is_some() {
                        r.set_level(who, scope, level).await.unwrap();
                    }
                }
                let level = channel.or(workspace).or(global).unwrap_or(Level::DEFAULT);
                expected.push((who, level, global.or(workspace).or(channel).is_some()));
            }
        }
    }
    // Mutes at each scope, one for another channel, and the schedule.
    let muted: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
    let scopes = [
        Scope::Global,
        Scope::Workspace(ws),
        Scope::Channel(ch),
        Scope::Channel(other),
    ];
    for (who, scope) in muted.iter().zip(scopes) {
        r.set_muted(*who, scope, Muted::Forever).await.unwrap();
    }
    let (resting, awake) = (Uuid::now_v7(), Uuid::now_v7());
    let always = schedule(0, 0, 0b111_1111, "UTC");
    r.set_schedule(resting, &always).await.unwrap();
    let never = Schedule {
        enabled: false,
        ..always.clone()
    };
    r.set_schedule(awake, &never).await.unwrap();
    let nobody = Uuid::now_v7();
    // Resting too, letting urgent mentions through.
    let bypass = Uuid::now_v7();
    let urgent = Schedule {
        urgent: true,
        ..always.clone()
    };
    r.set_schedule(bypass, &urgent).await.unwrap();

    let mut people: Vec<Uuid> = expected.iter().map(|(p, _, _)| *p).collect();
    people.extend(&muted);
    people.extend([resting, awake, nobody, bypass]);
    let hush = r.hush_among(&people, ch, Some(ws)).await.unwrap();
    for (who, level, any) in expected {
        match hush.get(&who) {
            Some(h) => assert_eq!(
                *h,
                Hush {
                    level,
                    muted: false,
                    dnd: false,
                    urgent: false,
                }
            ),
            None => assert!(!any, "{level:?}"),
        }
    }
    for (who, is_muted) in muted.iter().zip([true, true, true, false]) {
        assert_eq!(hush.get(who).is_some_and(|h| h.muted), is_muted);
    }
    assert!(hush[&resting].dnd && !hush[&awake].dnd);
    assert!(!hush[&resting].lets(Level::Mentions) && hush[&awake].lets(Level::Mentions));
    assert!(!hush.contains_key(&nobody));
    let (resting, bypass) = (hush[&resting], hush[&bypass]);
    assert!(!resting.urgent && !resting.lets_urgent(Level::Mentions));
    assert!(bypass.dnd && bypass.urgent && bypass.breaks_through());
    assert!(!bypass.lets(Level::Mentions) && bypass.lets_urgent(Level::Mentions));
    // A DM (no workspace): only global and the channel count.
    let dm = r.hush_among(&muted, ch, None).await.unwrap();
    let muted_in_dm = |i: usize| dm.get(&muted[i]).is_some_and(|h| h.muted);
    assert!(muted_in_dm(0) && !muted_in_dm(1) && muted_in_dm(2));
    db.drop().await;
}
