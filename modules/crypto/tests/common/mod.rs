//! What the data-key tests share: a migrated database of their own from
//! `KIZUNA_TEST_DATABASE_URL` (without it they pass without running).
#![allow(dead_code, clippy::unwrap_used)] // not every test file uses every helper

use std::sync::Arc;

use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Error, Kek, KeyCacheConfig, Keys, Owner, migrate};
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
            .max_connections(8)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.expect("migrations");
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

    pub fn keys(&self, kek: &Arc<FakeKek>) -> Keys {
        Keys::new(
            self.pool.clone(),
            Arc::clone(kek) as Arc<dyn Kek>,
            KeyCacheConfig::default(),
        )
    }

    /// `owner`'s active key, prepared and then settled in a transaction
    /// of its own.
    pub async fn active(
        &self,
        keys: &Keys,
        owner: Owner,
    ) -> Result<kizuna_module_crypto::DataKey, Error> {
        let prepared = keys.prepare(owner).await?;
        let mut tx = self.pool.begin().await.unwrap();
        let key = keys.settle(&mut tx, prepared).await?;
        tx.commit().await.unwrap();
        Ok(key)
    }

    pub async fn rows(&self) -> Vec<(i16, Option<Uuid>, Option<Uuid>, bool, String, i32)> {
        sqlx::query_as(
            "SELECT scope, workspace_id, principal_id, active, kek_name, kek_version
             FROM crypto.data_keys ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}
