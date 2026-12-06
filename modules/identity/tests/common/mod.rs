//! What the smaller identity test files share: a migrated database of
//! their own from `KIZUNA_TEST_DATABASE_URL` (without it they pass without
//! running), and the module on it with fake sign-in.

#![allow(dead_code, clippy::unwrap_used)]

use std::sync::Arc;

use kizuna_contract_identity::{DeviceInfo, Platform};
use kizuna_module_identity::{FakeVerifier, Identity, Settings, migrate};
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
            .max_connections(16)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.expect("migrations");
        Some(Self { admin, name, pool })
    }

    pub fn identity(&self) -> Identity {
        Identity::new(
            self.pool.clone(),
            Arc::new(FakeVerifier),
            Settings {
                issuer: FakeVerifier::ISSUER.into(),
                client_id: "kizuna-desktop".into(),
            },
        )
    }

    /// Signs `who` in from a new device: their principal.
    pub async fn person(&self, id: &Identity, who: &str) -> Uuid {
        let s = id
            .exchange(&format!("fake:{who}:{who}@example.com"), &device(None))
            .await
            .unwrap();
        Uuid::parse_str(&s.principal.id).unwrap()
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

pub fn device(id: Option<String>) -> DeviceInfo {
    DeviceInfo {
        name: "Test Mac".into(),
        platform: Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: id,
    }
}
