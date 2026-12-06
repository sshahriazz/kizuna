//! What the directory tests share: a database of their own on the test
//! server, and a workspace made in it.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use kizuna_contract_authz::tuple;
use kizuna_contract_directory::{Kind, Visibility};
use kizuna_module_directory::{Directory, NewWorkspace};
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
            .max_connections(4)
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

pub async fn create(
    pool: &PgPool,
    name: &str,
    kind: Kind,
    owner: Uuid,
) -> kizuna_module_directory::Workspace {
    let mut tx = pool.begin().await.expect("begin");
    let (ws, facts) = Directory::create(
        &mut tx,
        &NewWorkspace {
            id: Uuid::now_v7(),
            name,
            kind,
            owner,
            default_channel: Uuid::now_v7(),
            data_region: "eu",
            visibility: Visibility::default_for(kind),
            channel_list: if kind == Kind::Community {
                "all"
            } else {
                "joined"
            },
        },
    )
    .await
    .expect("create");
    tx.commit().await.expect("commit");
    let (id, o) = (ws.id.to_string(), owner.to_string());
    assert_eq!(facts, vec![tuple::owner(&id, &o), tuple::member(&id, &o)]);
    ws
}
