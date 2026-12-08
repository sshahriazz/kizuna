//! Alerts held through the do not disturb schedule (follow-up of 13.3):
//! the schedule's windows, when each person's summary is due, and where
//! they take no alerts; against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

use kizuna_module_readstate::{Level, Muted, ReadStates, Schedule, Scope, Window};
use uuid::Uuid;

mod common;
use common::TestDb;

/// Monday 2025-12-01 00:00 UTC, in Unix days: in the past, so planning
/// by the real clock (when a schedule is kept) never undoes a window these
/// tests hold.
const MONDAY: i64 = 20_423;
const WEEKDAYS: i32 = 0b1_1111;
const EVERY_DAY: i32 = 0b111_1111;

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

fn window(starts_ms: i64, ends_ms: i64) -> Option<Window> {
    Some(Window { starts_ms, ends_ms })
}

/// The window a time is in, else the next: overnight across days, the
/// weekend, all day on touching days as one, a time zone, always, off.
#[tokio::test]
async fn windows_follow_the_schedule_in_its_time_zone() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let evenings = schedule(18, 9, WEEKDAYS, "UTC");
    let monday_night = window(at(0, 18, 0), at(1, 9, 0));
    for (when, want) in [
        (at(0, 12, 0), monday_night), // before it: the next
        (at(0, 19, 0), monday_night), // in it
        (at(1, 8, 59), monday_night),
        (at(1, 9, 0), window(at(1, 18, 0), at(2, 9, 0))), // its end: the next
        (at(4, 20, 0), window(at(4, 18, 0), at(5, 9, 0))), // Friday night
        (at(5, 12, 0), window(at(7, 18, 0), at(8, 9, 0))), // the weekend: Monday's
    ] {
        assert_eq!(r.dnd_window(&evenings, when).await.unwrap(), want, "{when}");
    }
    // All day Saturday and Sunday: one window, Saturday to Monday.
    let weekend = schedule(0, 0, 0b110_0000, "UTC");
    assert_eq!(
        r.dnd_window(&weekend, at(2, 12, 0)).await.unwrap(),
        window(at(5, 0, 0), at(7, 0, 0))
    );
    assert_eq!(
        r.dnd_window(&weekend, at(6, 23, 0)).await.unwrap(),
        window(at(5, 0, 0), at(7, 0, 0))
    );
    // Tokyo (UTC+9): 19:00 there on Monday is 10:00 UTC; the next 09:00
    // there is Tuesday 00:00 UTC.
    let tokyo = schedule(9, 17, EVERY_DAY, "Asia/Tokyo");
    assert_eq!(
        r.dnd_window(&tokyo, at(0, 10, 0)).await.unwrap(),
        window(at(1, 0, 0), at(1, 8, 0))
    );
    // Always on; off; no days.
    let always = schedule(0, 0, EVERY_DAY, "UTC");
    assert_eq!(
        r.dnd_window(&always, at(0, 1, 0)).await.unwrap(),
        window(i64::MIN, i64::MAX)
    );
    let off = Schedule {
        enabled: false,
        ..evenings.clone()
    };
    assert_eq!(r.dnd_window(&off, at(0, 1, 0)).await.unwrap(), None);
    let no_days = schedule(18, 9, 0, "UTC");
    assert_eq!(r.dnd_window(&no_days, at(0, 1, 0)).await.unwrap(), None);
    db.drop().await;
}

/// Presence's read: each person's window at a time, in one go; those
/// without a schedule on aren't there.
#[tokio::test]
async fn windows_among_people_at_a_time() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, bo, cy, dee) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    r.set_schedule(ada, &schedule(18, 9, WEEKDAYS, "UTC"))
        .await
        .unwrap();
    r.set_schedule(bo, &schedule(9, 17, EVERY_DAY, "Asia/Tokyo"))
        .await
        .unwrap();
    let off = Schedule {
        enabled: false,
        ..schedule(18, 9, WEEKDAYS, "UTC")
    };
    r.set_schedule(cy, &off).await.unwrap();
    let got = r
        .windows_among(&[ada, bo, cy, dee], at(0, 19, 0))
        .await
        .unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got.get(&ada).copied(), window(at(0, 18, 0), at(1, 9, 0)));
    // 19:00 UTC Monday is 04:00 Tuesday in Tokyo: the next is 09:00 there.
    assert_eq!(got.get(&bo).copied(), window(at(1, 0, 0), at(1, 8, 0)));
    assert!(r.windows_among(&[], 0).await.unwrap().is_empty());
    db.drop().await;
}

/// `readstate.dnd_plan(person, at)` as kept, `(from, due)` in ms.
async fn plan(db: &TestDb, who: Uuid, at_ms: i64) -> Option<(i64, i64)> {
    sqlx::query("SELECT readstate.dnd_plan($1, to_timestamp($2::int8 / 1000.0))")
        .bind(who)
        .bind(at_ms)
        .execute(&db.pool)
        .await
        .expect("dnd_plan");
    ReadStates::new(db.pool.clone())
        .dnd_planned(who)
        .await
        .expect("dnd_planned")
}

/// Planning by the clock: the next window, or from now inside one; a
/// window under way keeps its start through a change, goes on while the
/// schedule still covers now and ends now when it doesn't; nothing when
/// off; never due when always on.
#[tokio::test]
async fn summaries_are_planned_at_the_windows_ends() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let ada = Uuid::now_v7();
    let evenings = schedule(18, 9, WEEKDAYS, "UTC");
    assert!(r.set_schedule(ada, &evenings).await.unwrap());
    // Before Monday's evening: that window.
    assert_eq!(
        plan(&db, ada, at(0, 12, 0)).await,
        Some((at(0, 18, 0), at(1, 9, 0)))
    );
    // Planned again inside it: holding since then, still.
    assert_eq!(
        plan(&db, ada, at(0, 20, 0)).await,
        Some((at(0, 18, 0), at(1, 9, 0)))
    );
    // Changed inside it to one that still covers now: the same start,
    // the new end.
    let later = schedule(18, 11, WEEKDAYS, "UTC");
    assert!(r.set_schedule(ada, &later).await.unwrap());
    assert_eq!(
        plan(&db, ada, at(0, 21, 0)).await,
        Some((at(0, 18, 0), at(1, 11, 0)))
    );
    // Changed to one that doesn't cover now: summarised now.
    let mornings = schedule(6, 8, WEEKDAYS, "UTC");
    assert!(r.set_schedule(ada, &mornings).await.unwrap());
    assert_eq!(
        plan(&db, ada, at(0, 22, 0)).await,
        Some((at(0, 18, 0), at(0, 22, 0)))
    );
    // Its summary done (planned at its end): the next morning's.
    sqlx::query("DELETE FROM readstate.dnd_summaries WHERE principal_id = $1")
        .bind(ada)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        plan(&db, ada, at(0, 22, 0)).await,
        Some((at(1, 6, 0), at(1, 8, 0)))
    );
    // Set inside a window: from then.
    assert_eq!(
        plan(&db, Uuid::now_v7(), at(0, 22, 0)).await,
        None,
        "no schedule, no plan"
    );
    let bo = Uuid::now_v7();
    r.set_schedule(bo, &mornings).await.unwrap();
    sqlx::query("DELETE FROM readstate.dnd_summaries WHERE principal_id = $1")
        .bind(bo)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        plan(&db, bo, at(1, 7, 0)).await,
        Some((at(1, 7, 0), at(1, 8, 0)))
    );
    // Off: a window under way ends now; none under way: no row.
    let off = Schedule {
        enabled: false,
        ..mornings.clone()
    };
    r.set_schedule(bo, &off).await.unwrap();
    assert_eq!(
        plan(&db, bo, at(1, 7, 30)).await,
        Some((at(1, 7, 0), at(1, 7, 30)))
    );
    sqlx::query("DELETE FROM readstate.dnd_summaries WHERE principal_id = $1")
        .bind(bo)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(plan(&db, bo, at(1, 7, 30)).await, None);
    // Always on: holding from now, never due.
    let cy = Uuid::now_v7();
    r.set_schedule(cy, &schedule(0, 0, EVERY_DAY, "UTC"))
        .await
        .unwrap();
    let (_, due) = r.dnd_planned(cy).await.unwrap().unwrap();
    assert_eq!(due, i64::MAX);
    let due = r.dnd_ends_due(10).await.unwrap();
    assert!(!due.iter().any(|d| d.principal == cy));
    db.drop().await;
}

/// A window due is listed with the person's urgent bypass, summarised
/// once, then planned on from its end; erasure forgets it.
#[tokio::test]
async fn a_window_due_is_summarised_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let ada = Uuid::now_v7();
    let mut s = schedule(0, 0, EVERY_DAY, "UTC");
    s.urgent = true;
    r.set_schedule(ada, &s).await.unwrap();
    sqlx::query(
        "UPDATE readstate.dnd_summaries
         SET from_at = date_trunc('minute', now()) - interval '2 hours',
             due_at = date_trunc('minute', now()) - interval '1 minute'",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    let due = r.dnd_ends_due(10).await.unwrap();
    assert_eq!(due.len(), 1);
    let ended = due[0];
    assert_eq!(ended.principal, ada);
    assert!(ended.urgent);
    assert_eq!(ended.due_ms - ended.from_ms, 7_140_000);
    assert!(r.dnd_summarised(ada, ended.due_ms).await.unwrap());
    assert!(!r.dnd_summarised(ada, ended.due_ms).await.unwrap());
    let (from, due) = r.dnd_planned(ada).await.unwrap().unwrap();
    assert_eq!((from, due), (ended.due_ms, i64::MAX));
    assert!(r.dnd_ends_due(10).await.unwrap().is_empty());

    let mut tx = db.pool.begin().await.unwrap();
    ReadStates::forget_person_in(&mut tx, ada).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(r.dnd_planned(ada).await.unwrap(), None);
    db.drop().await;
}

/// Silenced where muted at any scope or where the nearest level is
/// nothing; a DM has no workspace.
#[tokio::test]
async fn silenced_where_muted_or_at_nothing() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, ws, quiet_ws) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (loud, muted, nothing, back, in_quiet, dm) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    r.set_muted(ada, Scope::Channel(muted), Muted::Forever)
        .await
        .unwrap();
    r.set_level(ada, Scope::Channel(nothing), Some(Level::Nothing))
        .await
        .unwrap();
    r.set_level(ada, Scope::Workspace(quiet_ws), Some(Level::Nothing))
        .await
        .unwrap();
    // A channel's level over its workspace's.
    r.set_level(ada, Scope::Channel(back), Some(Level::Mentions))
        .await
        .unwrap();
    let places = [
        (loud, Some(ws)),
        (muted, Some(ws)),
        (nothing, Some(ws)),
        (back, Some(quiet_ws)),
        (in_quiet, Some(quiet_ws)),
        (dm, None),
    ];
    let silenced = r.silenced_in(ada, &places).await.unwrap();
    let mut got: Vec<Uuid> = silenced.into_iter().collect();
    got.sort_unstable();
    let mut want = vec![muted, nothing, in_quiet];
    want.sort_unstable();
    assert_eq!(got, want);
    // Muted everywhere: all of them.
    r.set_muted(ada, Scope::Global, Muted::Forever)
        .await
        .unwrap();
    assert_eq!(r.silenced_in(ada, &places).await.unwrap().len(), 6);
    assert!(r.silenced_in(ada, &[]).await.unwrap().is_empty());
    db.drop().await;
}
