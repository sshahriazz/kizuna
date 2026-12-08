//! Watermarks and backfills against a real PostgreSQL (18+). Each test
//! makes its own database from `KIZUNA_TEST_DATABASE_URL`; without it they
//! pass without running (CI has one).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use kizuna_module_infra::{Backfills, Watermarks, migrate};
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
            .max_connections(4)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.unwrap();
        Some(Self { admin, name, pool })
    }

    async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .unwrap();
    }

    async fn begin(&self, pass: Uuid, force: bool) -> bool {
        let mut tx = self.pool.begin().await.unwrap();
        let began = Backfills::begin_in(&mut tx, "walk", pass, r#"{"at":0}"#, force)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        began
    }
}

/// A watermark is only ever raised.
#[tokio::test]
async fn a_watermark_only_rises() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let marks = Watermarks::new(db.pool.clone());
    assert_eq!(marks.get("search").await.unwrap(), None);
    marks.raise("search", 2_000).await.unwrap();
    marks.raise("search", 1_000).await.unwrap();
    assert_eq!(marks.get("search").await.unwrap(), Some(2_000));
    marks.raise("search", 3_000).await.unwrap();
    assert_eq!(marks.get("search").await.unwrap(), Some(3_000));
    assert_eq!(marks.get("other").await.unwrap(), None);
    db.drop().await;
}

/// One pass at a time (unless forced); a step saves only while it is the
/// current one, hands over once, and a finished pass can be started again.
#[tokio::test]
async fn a_backfill_runs_one_chain_of_steps() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let fills = Backfills::new(db.pool.clone());
    let (first, second, third) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    assert!(db.begin(first, false).await);
    assert!(!db.begin(second, false).await, "one under way");
    assert!(
        fills
            .save("walk", (first, 0), r#"{"at":5}"#, 5)
            .await
            .unwrap()
    );
    assert!(
        !fills
            .save("walk", (second, 0), r#"{"at":9}"#, 9)
            .await
            .unwrap(),
        "not its pass"
    );

    // Handed over once: a retry of step 0 finds it moved on.
    let mut tx = db.pool.begin().await.unwrap();
    assert!(
        Backfills::next_step_in(&mut tx, "walk", (first, 0))
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    assert!(
        !Backfills::next_step_in(&mut tx, "walk", (first, 0))
            .await
            .unwrap()
    );
    tx.rollback().await.unwrap();
    assert!(
        !fills
            .save("walk", (first, 0), r#"{"at":6}"#, 1)
            .await
            .unwrap()
    );
    assert!(
        fills
            .save("walk", (first, 1), r#"{"at":7}"#, 2)
            .await
            .unwrap()
    );
    let now = fills.get("walk").await.unwrap().unwrap();
    assert_eq!((now.pass, now.step, now.done), (first, 1, 7));
    assert_eq!(now.state, r#"{"at": 7}"#);
    assert!(now.finished_at_ms.is_none());

    // Forced over a pass under way; then finished, and started again.
    assert!(db.begin(second, true).await);
    assert!(
        !fills.finish("walk", (first, 1)).await.unwrap(),
        "the old pass"
    );
    assert!(fills.finish("walk", (second, 0)).await.unwrap());
    assert!(
        !fills.save("walk", (second, 0), "{}", 1).await.unwrap(),
        "finished"
    );
    assert!(db.begin(third, false).await);
    let now = fills.get("walk").await.unwrap().unwrap();
    assert_eq!((now.pass, now.step, now.done), (third, 0, 0));
    assert_eq!(fills.get("other").await.unwrap(), None);
    db.drop().await;
}
