//! What the messaging tests share: a database of their own from
//! `KIZUNA_TEST_DATABASE_URL` (without it they pass without running), and
//! posting a message.
#![allow(clippy::unwrap_used, dead_code)] // test helpers; each test binary uses some

use kizuna_module_messaging::{Kind, Mentions, Messaging, NewMessage};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use uuid::Uuid;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";

pub struct TestDb {
    admin: PgConnectOptions,
    name: String,
    pub pool: PgPool,
}

impl TestDb {
    pub async fn new() -> Option<Self> {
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

    pub async fn drop(self) {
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

pub fn message(channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, Vec<u8>, Uuid, Uuid) {
    (Uuid::now_v7(), body.to_vec(), channel, workspace)
}

/// Posts one message in a transaction of its own; its seq.
pub async fn post(pool: &PgPool, channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, i64) {
    let (id, body, channel, workspace) = message(channel, workspace, body);
    let mut tx = pool.begin().await.unwrap();
    let head = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: Some(workspace),
            id,
            author: Uuid::now_v7(),
            kind: Kind::Default,
            reply_to: None,
            mentions: Mentions::default(),
            attachments: &[],
            sent_from_thread: None,
            key_id: Uuid::now_v7(),
            body_ct: &body,
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    (id, head.head.last_seq)
}
