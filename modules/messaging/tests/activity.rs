//! Daily activity (slice 4.6) against a real PostgreSQL: the counting step
//! adds settled messages to each workspace's day, once; system messages
//! and DMs aren't counted; one node counts at a time; old days go.

#![allow(clippy::unwrap_used)]

use kizuna_module_messaging::activity::{KEEP_DAYS, count_step, messages_in};
use kizuna_module_messaging::{Kind, Mentions, Messaging, NewMessage, migrate};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{TestDb, post};

/// Posts a message of `kind`, or a DM (no workspace).
async fn post_as(pool: &PgPool, channel: Uuid, workspace: Option<Uuid>, kind: Kind) {
    let mut tx = pool.begin().await.unwrap();
    Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace,
            id: Uuid::now_v7(),
            author: Uuid::now_v7(),
            kind,
            reply_to: None,
            mentions: Mentions::default(),
            attachments: &[],
            sent_from_thread: None,
            key_id: Uuid::now_v7(),
            body_ct: b"x",
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

/// Moves everything written so far `minutes` into the past, and the count
/// to `from` minutes ago, as if time had passed.
async fn age(pool: &PgPool, minutes: i32, from: i32) {
    sqlx::query(
        "UPDATE messaging.channel_events SET created_at = created_at - make_interval(mins => $1)",
    )
    .bind(minutes)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE messaging.activity_counted SET counted_to = now() - make_interval(mins => $1)",
    )
    .bind(from)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn settled_messages_are_counted_once_per_workspace_and_day() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let pool = &db.pool;
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    let (general, random, theirs, dm) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    post(pool, general, a, b"one").await;
    post(pool, general, a, b"two").await;
    post(pool, random, a, b"three").await;
    post(pool, theirs, b, b"elsewhere").await;
    post_as(pool, general, Some(a), Kind::System).await;
    post_as(pool, dm, None, Kind::Default).await;

    // Not settled yet: nothing counted.
    age(pool, 0, 10).await;
    let first = count_step(pool).await.unwrap();
    assert_eq!(
        (first.messages, first.behind, first.skipped),
        (0, false, false)
    );
    assert_eq!(messages_in(pool, a, 7).await.unwrap().0, 0);

    // Five minutes on: counted, once.
    age(pool, 5, 10).await;
    let step = count_step(pool).await.unwrap();
    assert_eq!((step.messages, step.behind), (4, false));
    let (in_a, as_of) = messages_in(pool, a, 7).await.unwrap();
    assert_eq!((in_a, messages_in(pool, b, 7).await.unwrap().0), (3, 1));
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    assert!(
        (now_ms - 70_000..=now_ms - 50_000).contains(&as_of),
        "counted to a minute ago"
    );
    assert_eq!(count_step(pool).await.unwrap().messages, 0, "not twice");

    // Far behind: one step takes a stretch and says there is more.
    age(pool, 0, 60).await;
    assert!(count_step(pool).await.unwrap().behind);

    // Another node counting: this one skips.
    let mut holding = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM messaging.activity_counted FOR UPDATE")
        .execute(&mut *holding)
        .await
        .unwrap();
    assert!(count_step(pool).await.unwrap().skipped);
    holding.rollback().await.unwrap();

    // Old days go.
    sqlx::query(
        "INSERT INTO messaging.workspace_activity_daily (workspace_id, day, messages)
         VALUES ($1, (now() AT TIME ZONE 'UTC')::date - $2::int, 9)",
    )
    .bind(a)
    .bind(KEEP_DAYS + 1)
    .execute(pool)
    .await
    .unwrap();
    count_step(pool).await.unwrap();
    let old: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM messaging.workspace_activity_daily WHERE workspace_id = $1",
    )
    .bind(a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(old, 1, "today's only");
    db.drop().await;
}
