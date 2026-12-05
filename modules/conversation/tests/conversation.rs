//! Conversation against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).

use kizuna_contract_authz::tuple;
use kizuna_module_conversation::{
    ChannelFacts, Conversation, GENERAL, migrate, pending_migrations,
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
            .max_connections(4)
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

#[tokio::test]
async fn migrations_apply_once_and_report_pending() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    assert!(
        !pending_migrations(&db.pool).await.unwrap().is_empty(),
        "nothing applied yet"
    );
    migrate(&db.pool).await.unwrap();
    migrate(&db.pool).await.expect("safe to run again");
    assert!(pending_migrations(&db.pool).await.unwrap().is_empty());
    db.drop().await;
}

#[tokio::test]
async fn general_is_made_named_and_reconciled() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let conversation = Conversation::new(db.pool.clone());
    let (ws, other, ada) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    let mut tx = db.pool.begin().await.unwrap();
    let (general, fact) = Conversation::create_general(&mut tx, ws, ada)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        fact,
        tuple::channel_workspace(&general.to_string(), &ws.to_string())
    );

    let names = conversation
        .names(&[general, Uuid::now_v7()])
        .await
        .unwrap();
    assert_eq!(names.len(), 1, "unknown ids are left out");
    assert_eq!(names[&general], GENERAL);
    assert!(conversation.names(&[]).await.unwrap().is_empty());

    assert_eq!(
        conversation.facts(ws).await.unwrap(),
        ChannelFacts {
            tuples: vec![fact],
            channels: vec![general],
        }
    );
    assert_eq!(
        conversation.facts(other).await.unwrap(),
        ChannelFacts::default()
    );

    // Rolled back: nothing made.
    let mut tx = db.pool.begin().await.unwrap();
    Conversation::create_general(&mut tx, other, ada)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(
        conversation.facts(other).await.unwrap(),
        ChannelFacts::default()
    );
    db.drop().await;
}
