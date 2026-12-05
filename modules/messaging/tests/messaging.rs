//! Messaging against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use kizuna_module_messaging::{
    BODY_FORMAT_PROTO, Kind, Messaging, NewMessage, migrate, pending_migrations,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use uuid::Uuid;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";

struct TestDb {
    admin: PgConnectOptions,
    name: String,
    pool: PgPool,
}

impl TestDb {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var(ENV) else {
            eprintln!("{ENV} not set: skipping");
            return None;
        };
        let admin: PgConnectOptions = url.parse().expect("KIZUNA_TEST_DATABASE_URL");
        let name = format!("kizuna_test_{}", Uuid::now_v7().simple());
        let mut conn = admin.connect().await.expect("connect to the test server");
        conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await
            .expect("create the test database");
        let pool = PgPoolOptions::new()
            .max_connections(20)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        Some(Self { admin, name, pool })
    }

    async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.expect("connect");
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .expect("drop the test database");
    }
}

fn message(channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, Vec<u8>, Uuid, Uuid) {
    (Uuid::now_v7(), body.to_vec(), channel, workspace)
}

/// Posts one message in a transaction of its own; its seq.
async fn post(pool: &PgPool, channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, i64) {
    let (id, body, channel, workspace) = message(channel, workspace, body);
    let mut tx = pool.begin().await.unwrap();
    let head = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace,
            id,
            author: Uuid::now_v7(),
            kind: Kind::Default,
            key_id: Uuid::now_v7(),
            body_ct: &body,
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    (id, head.last_seq)
}

#[tokio::test]
async fn migrations_apply_once_and_make_sixteen_partitions() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    assert!(!pending_migrations(&db.pool).await.unwrap().is_empty());
    migrate(&db.pool).await.unwrap();
    migrate(&db.pool).await.expect("safe to run again");
    assert!(pending_migrations(&db.pool).await.unwrap().is_empty());
    let parts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_inherits WHERE inhparent = 'messaging.messages'::regclass",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(parts, 16);
    db.drop().await;
}

/// The first message makes the head; 50 posts at once to one channel get
/// seqs 1..=50, no gaps or repeats, in commit order; another channel
/// counts on its own.
#[tokio::test]
async fn concurrent_posts_to_one_channel_get_dense_ordered_seqs() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, other, ws) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let m = Messaging::new(db.pool.clone());
    assert_eq!(m.head(channel).await.unwrap(), None);

    let posts: Vec<_> = (0..50)
        .map(|i| {
            let pool = db.pool.clone();
            tokio::spawn(async move { post(&pool, channel, ws, format!("m{i}").as_bytes()).await })
        })
        .collect();
    let mut seqs = Vec::new();
    for p in posts {
        seqs.push(p.await.unwrap().1);
    }
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=50).collect::<Vec<_>>());
    let (_, first_elsewhere) = post(&db.pool, other, ws, b"x").await;
    assert_eq!(first_elsewhere, 1);

    let head = m.head(channel).await.unwrap().unwrap();
    assert_eq!(
        (
            head.last_seq,
            head.last_message_seq,
            head.message_count,
            head.workspace_id
        ),
        (50, 50, 50, Some(ws))
    );
    let stored = m.since(channel, 0, 100).await.unwrap();
    assert_eq!(stored.len(), 50);
    assert!(stored.windows(2).all(|w| w[0].seq + 1 == w[1].seq));
    assert_eq!(head.last_message_id, Some(stored[49].id));
    assert!(
        stored
            .iter()
            .all(|s| s.body_format == BODY_FORMAT_PROTO && s.kind == Kind::Default)
    );
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    assert!(
        (now_ms - stored[0].created_at_ms).abs() < 60_000,
        "from the UUIDv7"
    );
    assert_eq!(m.since(channel, 48, 100).await.unwrap().len(), 2);
    assert_eq!(
        m.since(channel, 0, 0).await.unwrap().len(),
        1,
        "at least one"
    );
    assert_eq!(
        m.since(channel, 0, i64::MAX).await.unwrap().len(),
        50,
        "clamped, not refused"
    );
    db.drop().await;
}

/// A post that rolls back leaves no gap: the head moved with it.
#[tokio::test]
async fn a_rolled_back_post_leaves_no_gap() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    post(&db.pool, channel, ws, b"one").await;
    let mut tx = db.pool.begin().await.unwrap();
    let head = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: ws,
            id: Uuid::now_v7(),
            author: Uuid::now_v7(),
            kind: Kind::System,
            key_id: Uuid::now_v7(),
            body_ct: b"lost",
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    assert_eq!(head.last_seq, 2);
    tx.rollback().await.unwrap();
    let (_, seq) = post(&db.pool, channel, ws, b"two").await;
    assert_eq!(seq, 2);
    // A nonce must be 12 bytes.
    let mut tx = db.pool.begin().await.unwrap();
    let bad = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: ws,
            id: Uuid::now_v7(),
            author: Uuid::now_v7(),
            kind: Kind::Default,
            key_id: Uuid::now_v7(),
            body_ct: b"x",
            body_nonce: &[0; 8],
        },
    )
    .await;
    assert!(bad.is_err());
    // The pool closes only once every connection is back.
    drop(tx);
    db.drop().await;
}
