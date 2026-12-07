//! The email digest's schedule (slice 13.4) against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

use kizuna_module_readstate::{Digest, ReadStates};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::TestDb;

/// `readstate.digest_next(every, tz, after)` as text in UTC.
async fn next(pool: &PgPool, every: &str, tz: &str, after: &str) -> String {
    sqlx::query_scalar(
        "SELECT to_char(readstate.digest_next($1, $2, $3::timestamptz) AT TIME ZONE 'UTC',
                        'YYYY-MM-DD HH24:MI')",
    )
    .bind(every)
    .bind(tz)
    .bind(after)
    .fetch_one(pool)
    .await
    .expect("digest_next")
}

/// 08:00 where the person is: the same day if before it, else the next;
/// weekly, the next Monday.
#[tokio::test]
async fn digests_are_due_at_eight_in_the_morning_where_the_person_is() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let p = &db.pool;
    // Monday 2026-12-07.
    assert_eq!(
        next(p, "daily", "UTC", "2026-12-07 07:00Z").await,
        "2026-12-07 08:00"
    );
    assert_eq!(
        next(p, "daily", "UTC", "2026-12-07 08:00Z").await,
        "2026-12-08 08:00"
    );
    // Tokyo (UTC+9): 08:00 there is 23:00 UTC the day before.
    assert_eq!(
        next(p, "daily", "Asia/Tokyo", "2026-12-07 00:00Z").await,
        "2026-12-07 23:00"
    );
    assert_eq!(
        next(p, "weekly", "UTC", "2026-12-07 07:59Z").await,
        "2026-12-07 08:00"
    );
    assert_eq!(
        next(p, "weekly", "UTC", "2026-12-09 12:00Z").await,
        "2026-12-14 08:00"
    );
    // New York in winter (UTC-5).
    assert_eq!(
        next(p, "weekly", "America/New_York", "2026-12-09 12:00Z").await,
        "2026-12-14 13:00"
    );
    db.drop().await;
}

/// Set, read, due only when its time comes, done once; never removes it;
/// an unknown time zone is refused.
#[tokio::test]
async fn a_digest_is_kept_due_and_done_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let ada = Uuid::now_v7();
    assert_eq!(r.digest(ada).await.unwrap(), Digest::Never);
    assert!(
        !r.set_digest(ada, Digest::Daily, "Mars/Olympus_Mons")
            .await
            .unwrap()
    );
    assert_eq!(r.digest(ada).await.unwrap(), Digest::Never);
    assert!(
        r.set_digest(ada, Digest::Daily, "Europe/Berlin")
            .await
            .unwrap()
    );
    assert_eq!(r.digest(ada).await.unwrap(), Digest::Daily);
    assert!(r.due_digests(10).await.unwrap().is_empty());

    sqlx::query(
        "UPDATE readstate.digests SET due_at = date_trunc('second', now()) - interval '1 minute'",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    let due = r.due_digests(10).await.unwrap();
    assert_eq!(due.len(), 1);
    let (who, due_ms) = due[0];
    assert_eq!(who, ada);
    let d = r.digest_due(ada, due_ms).await.unwrap().unwrap();
    assert_eq!(d.every, Digest::Daily);
    // Never sent: what came in the day before.
    assert_eq!(d.since_ms, due_ms - 86_400_000);
    assert!(r.digest_due(ada, due_ms + 1).await.unwrap().is_none());
    assert!(r.digest_done(ada, due_ms).await.unwrap());
    assert!(!r.digest_done(ada, due_ms).await.unwrap());
    assert!(r.digest_due(ada, due_ms).await.unwrap().is_none());
    assert!(r.due_digests(10).await.unwrap().is_empty());

    assert!(r.set_digest(ada, Digest::Never, "UTC").await.unwrap());
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM readstate.digests")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!((rows, r.digest(ada).await.unwrap()), (0, Digest::Never));
    db.drop().await;
}
