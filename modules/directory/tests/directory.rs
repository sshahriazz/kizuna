//! Directory against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).

use kizuna_contract_authz::tuple;
use kizuna_contract_directory::Kind;
use kizuna_module_directory::{Directory, NewWorkspace, migrate, pending_migrations};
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

async fn create(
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
        },
    )
    .await
    .expect("create");
    tx.commit().await.expect("commit");
    let (id, o) = (ws.id.to_string(), owner.to_string());
    assert_eq!(facts, vec![tuple::owner(&id, &o), tuple::member(&id, &o)]);
    ws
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
async fn a_workspace_is_made_with_its_owner_as_first_member() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let directory = Directory::new(db.pool.clone());
    let (ada, mei) = (Uuid::now_v7(), Uuid::now_v7());

    let ws = create(&db.pool, "Design guild", Kind::Community, ada).await;
    assert_eq!(ws.slug, "design-guild");
    assert_eq!(ws.kind, Kind::Community);
    assert_eq!(ws.member_count, 1);
    assert_eq!(ws.owner_id, ada);
    assert!(ws.created_at_ms > 0 && ws.joined_at_ms > 0);

    // Read back as the owner sees it; nobody else is a member.
    let mine = directory.my_workspaces(ada).await.unwrap();
    assert_eq!(mine, vec![ws.clone()]);
    assert!(directory.my_workspaces(mei).await.unwrap().is_empty());

    // The reconcile's view: owner and member.
    let (id, a) = (ws.id.to_string(), ada.to_string());
    assert_eq!(
        directory.facts(ws.id).await.unwrap(),
        vec![tuple::owner(&id, &a), tuple::member(&id, &a)]
    );
    assert!(
        directory.facts(Uuid::now_v7()).await.unwrap().is_empty(),
        "not a workspace"
    );

    // Oldest membership first.
    let second = create(&db.pool, "Book club", Kind::Team, ada).await;
    let names: Vec<_> = directory
        .my_workspaces(ada)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    assert_eq!(names, ["Design guild", second.name.as_str()]);
    db.drop().await;
}

#[tokio::test]
async fn taken_and_unusable_names_still_get_a_slug() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let ada = Uuid::now_v7();

    let first = create(&db.pool, "Kizuna", Kind::Team, ada).await;
    let second = create(&db.pool, "kizuna!", Kind::Team, ada).await;
    let third = create(&db.pool, "KIZUNA", Kind::Team, ada).await;
    assert_eq!(
        [first.slug, second.slug, third.slug],
        ["kizuna", "kizuna-2", "kizuna-3"]
    );

    // Too few letters or digits for a slug of its own.
    let emoji = create(&db.pool, "🎉", Kind::Team, ada).await;
    assert_eq!(emoji.slug, "workspace");
    assert_eq!(emoji.name, "🎉");

    // The longest base still fits the column with every ending.
    let long = "x".repeat(64);
    let mut slugs = Vec::new();
    for _ in 0..22 {
        slugs.push(create(&db.pool, &long, Kind::Team, ada).await.slug);
    }
    let last = slugs.last().unwrap();
    assert!(
        last.len() <= 48 && last.starts_with(&"x".repeat(40)),
        "{last}"
    );
    assert_eq!(
        slugs.iter().collect::<std::collections::HashSet<_>>().len(),
        slugs.len()
    );
    db.drop().await;
}
