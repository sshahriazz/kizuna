//! Directory against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).

use kizuna_contract_authz::tuple;
use kizuna_contract_directory::invites::Problem;
use kizuna_contract_directory::{Kind, Visibility};
use kizuna_module_directory::{
    AcceptError, Accepted, Directory, NewInvite, NewWorkspace, migrate, pending_migrations,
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

/// Slice 5.1: visibility and channel_list are stored with the workspace
/// and read back; a workspace made before 5.1 (no such settings) reads as
/// its kind's defaults. Members are listed for fan-out; membership is only
/// for active members.
#[tokio::test]
async fn settings_round_trip_and_missing_ones_read_as_the_kinds_defaults() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let directory = Directory::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());

    let club = create(&db.pool, "Book club", Kind::Community, ada).await;
    assert_eq!(
        (club.visibility, club.channel_list.as_deref()),
        (Visibility::Public, Some("all"))
    );
    let team = create(&db.pool, "Studio", Kind::Team, ada).await;
    let read = directory.membership(team.id, ada).await.unwrap().unwrap();
    assert_eq!(
        (read.visibility, read.channel_list.as_deref()),
        (Visibility::Private, Some("joined"))
    );
    assert_eq!(read, team);
    assert_eq!(directory.membership(team.id, bo).await.unwrap(), None);

    // Made before 5.1: only default_channel_id.
    sqlx::query(
        "UPDATE directory.workspaces
         SET settings = jsonb_build_object('default_channel_id', settings -> 'default_channel_id')",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    let mine = directory.my_workspaces(ada).await.unwrap();
    assert_eq!(
        mine.iter()
            .map(|w| (w.visibility, w.channel_list.clone()))
            .collect::<Vec<_>>(),
        [(Visibility::Public, None), (Visibility::Private, None)]
    );
    assert_eq!(mine[0].default_channel_id, club.default_channel_id);

    // A community made private stays private.
    sqlx::query(
        "UPDATE directory.workspaces SET settings = settings || '{\"visibility\":\"private\"}'
         WHERE id = $1",
    )
    .bind(club.id)
    .execute(&db.pool)
    .await
    .unwrap();
    let club_now = directory.membership(club.id, ada).await.unwrap().unwrap();
    assert_eq!(club_now.visibility, Visibility::Private);

    assert_eq!(directory.members(club.id).await.unwrap(), vec![ada]);
    assert!(directory.members(Uuid::now_v7()).await.unwrap().is_empty());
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

fn invite(
    code: &str,
    workspace: Uuid,
    by: Uuid,
    expires: Option<u32>,
    max: Option<u32>,
) -> NewInvite<'_> {
    NewInvite {
        code,
        workspace,
        by,
        expires_in_s: expires,
        max_uses: max,
    }
}

async fn accept(pool: &PgPool, code: &str, who: Uuid) -> Result<Accepted, AcceptError> {
    let mut tx = pool.begin().await.expect("begin");
    let got = Directory::accept(&mut tx, code, who).await;
    if got.is_ok() {
        tx.commit().await.expect("commit");
    }
    got
}

#[tokio::test]
async fn invites_let_people_in_until_they_are_used_up_or_revoked() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let directory = Directory::new(db.pool.clone());
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let ws = create(&db.pool, "Book club", Kind::Community, ada).await;

    let made = directory
        .create_invite(&invite("8XK2PQ7M4D9R", ws.id, ada, Some(3600), Some(1)))
        .await
        .unwrap()
        .expect("made");
    assert_eq!((made.uses, made.max_uses), (0, Some(1)));
    assert!(made.expires_at_ms.is_some_and(|e| e > made.created_at_ms));
    assert_eq!(
        directory
            .create_invite(&invite("8XK2PQ7M4D9R", ws.id, ada, None, None))
            .await
            .unwrap(),
        None,
        "a taken code is refused, not overwritten"
    );
    let preview = directory
        .preview("8XK2PQ7M4D9R")
        .await
        .unwrap()
        .expect("found");
    assert_eq!(
        (
            preview.workspace_name.as_str(),
            preview.member_count,
            preview.problem
        ),
        ("Book club", 1, None)
    );
    assert_eq!(directory.preview("000000000000").await.unwrap(), None);

    // Bo joins: a member, counted, with the member relationship.
    let joined = accept(&db.pool, "8XK2PQ7M4D9R", bo).await.expect("joined");
    assert!(joined.joined);
    assert_eq!(joined.workspace.member_count, 2);
    assert_eq!(
        joined.facts,
        vec![tuple::member(&ws.id.to_string(), &bo.to_string())]
    );
    // Again: already in; nothing counted.
    let again = accept(&db.pool, "8XK2PQ7M4D9R", bo)
        .await
        .expect("in already");
    assert!(!again.joined && again.facts.is_empty());
    assert_eq!(again.workspace.member_count, 2);

    // Its one use is gone: Cy can't, and the list no longer shows it.
    assert_eq!(
        accept(&db.pool, "8XK2PQ7M4D9R", cy).await,
        Err(AcceptError::Problem {
            problem: Problem::UsedUp,
            inviter: ada
        })
    );
    assert!(directory.live_invites(ws.id).await.unwrap().is_empty());
    assert_eq!(
        directory
            .preview("8XK2PQ7M4D9R")
            .await
            .unwrap()
            .and_then(|p| p.problem),
        Some(Problem::UsedUp)
    );

    // Revoked: stops at once; revoking again is fine; another workspace's
    // code isn't found.
    directory
        .create_invite(&invite("ABCDEFGHJKMN", ws.id, ada, None, None))
        .await
        .unwrap();
    assert_eq!(directory.live_invites(ws.id).await.unwrap().len(), 1);
    let revoked = directory
        .revoke_invite(ws.id, "ABCDEFGHJKMN")
        .await
        .unwrap()
        .expect("revoked");
    assert!(revoked.revoked_at_ms.is_some());
    assert!(
        directory
            .revoke_invite(ws.id, "ABCDEFGHJKMN")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        directory
            .revoke_invite(Uuid::now_v7(), "ABCDEFGHJKMN")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        accept(&db.pool, "ABCDEFGHJKMN", cy).await,
        Err(AcceptError::Problem {
            problem: Problem::Revoked,
            inviter: ada
        })
    );
    assert_eq!(
        accept(&db.pool, "ZZZZZZZZZZZZ", cy).await,
        Err(AcceptError::Unknown)
    );
    db.drop().await;
}

#[tokio::test]
async fn expired_invites_say_so_and_people_who_left_come_back() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let directory = Directory::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let ws = create(&db.pool, "Garden", Kind::Team, ada).await;
    directory
        .create_invite(&invite("EXP1REDC0DE1", ws.id, ada, Some(1800), None))
        .await
        .unwrap();
    sqlx::query("UPDATE directory.invites SET expires_at = now() - interval '1 minute'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        accept(&db.pool, "EXP1REDC0DE1", bo).await,
        Err(AcceptError::Problem {
            problem: Problem::Expired,
            inviter: ada
        })
    );

    // Bo was in, then left: a new invite brings them back, counted again.
    directory
        .create_invite(&invite("C0MEBACK2222", ws.id, ada, None, None))
        .await
        .unwrap();
    accept(&db.pool, "C0MEBACK2222", bo).await.expect("joined");
    sqlx::query("UPDATE directory.members SET status = 'left' WHERE principal_id = $1")
        .bind(bo)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE directory.workspaces SET member_count = 1")
        .execute(&db.pool)
        .await
        .unwrap();
    let back = accept(&db.pool, "C0MEBACK2222", bo).await.expect("back");
    assert!(back.joined);
    assert_eq!(back.workspace.member_count, 2);
    assert_eq!(directory.my_workspaces(bo).await.unwrap().len(), 1);
    db.drop().await;
}
