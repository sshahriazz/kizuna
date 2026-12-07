//! A database of its own per test, from `KIZUNA_TEST_DATABASE_URL`;
//! without it the tests pass without running (CI has one).
#![allow(clippy::unwrap_used, dead_code)] // test helpers outside #[test] functions

use std::time::Duration;

use kizuna_module_jobs::{Kind, migrate, pending_migrations};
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
            .max_connections(10)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        assert_eq!(pending_migrations(&pool).await.unwrap(), [1]);
        migrate(&pool).await.unwrap();
        migrate(&pool).await.unwrap();
        assert!(pending_migrations(&pool).await.unwrap().is_empty());
        Some(Self { admin, name, pool })
    }

    pub async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .unwrap();
    }

    pub async fn count(&self, state: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs.jobs WHERE state = $1")
            .bind(state)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    pub async fn total(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs.jobs")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// (state, attempt, last_error) of job `id`.
    pub async fn job(&self, id: Uuid) -> (String, i32, Option<String>) {
        sqlx::query_as("SELECT state, attempt, last_error FROM jobs.jobs WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Makes every running job's lease run out now (as if its node had
    /// stopped 30 s ago).
    pub async fn expire_leases(&self) {
        sqlx::query(
            "UPDATE jobs.jobs SET locked_until = now() - interval '1 second' WHERE state = 'running'",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

/// A kind for tests.
pub const fn kind(name: &'static str, max_attempts: i32) -> Kind {
    Kind {
        name,
        queue: "default",
        max_attempts,
        timeout: Duration::from_secs(5),
        priority: 0,
    }
}
