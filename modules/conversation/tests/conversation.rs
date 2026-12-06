//! Conversation against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).

use kizuna_contract_authz::tuple;
use kizuna_contract_conversation::{ChannelKind, Posters};
use kizuna_contract_directory::Kind;
use kizuna_module_conversation::{
    Channel, ChannelFacts, Conversation, Defaults, Error, GENERAL, NewChannel, migrate,
    pending_migrations,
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

async fn defaults(db: &TestDb, ws: Uuid, kind: Kind, by: Uuid) -> Defaults {
    let mut tx = db.pool.begin().await.expect("begin");
    let made = Conversation::create_defaults(&mut tx, ws, kind, by)
        .await
        .expect("the template");
    tx.commit().await.expect("commit");
    made
}

fn names(channels: &[Channel]) -> Vec<&str> {
    channels.iter().map(|c| c.name.as_str()).collect()
}

/// A team starts with #general and #random, no categories (Slack); a
/// community with Information (#rules, #announcements) and Text channels
/// (#general) (Discord), in order.
#[tokio::test]
async fn templates_follow_the_kind() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let conversation = Conversation::new(db.pool.clone());
    let (team, club, ada) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    let t = defaults(&db, team, Kind::Team, ada).await;
    assert!(conversation.categories(team).await.unwrap().is_empty());
    let listed = conversation.channels(team).await.unwrap();
    assert_eq!(names(&listed), ["general", "random"]);
    assert_eq!(
        listed.iter().map(|c| c.position).collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(listed.iter().all(|c| c.category_id.is_none()
        && c.kind == ChannelKind::Text
        && c.workspace_id == team
        && c.created_by == ada
        && c.topic.is_empty()));
    assert_eq!(t.general, listed[0].id);
    assert_eq!(
        t.channels,
        vec![
            (listed[0].id, Posters::Everyone),
            (listed[1].id, Posters::Everyone)
        ]
    );
    assert_eq!(
        t.tuples,
        listed
            .iter()
            .map(|c| tuple::channel_workspace(&c.id.to_string(), &team.to_string()))
            .collect::<Vec<_>>()
    );

    let c = defaults(&db, club, Kind::Community, ada).await;
    let cats = conversation.categories(club).await.unwrap();
    assert_eq!(
        cats.iter()
            .map(|c| (c.name.as_str(), c.position))
            .collect::<Vec<_>>(),
        [("Information", 0), ("Text channels", 1)]
    );
    let listed = conversation.channels(club).await.unwrap();
    assert_eq!(
        names(&listed),
        ["rules", "announcements", "general", "moderators"]
    );
    assert_eq!(
        listed
            .iter()
            .map(|c| (c.category_id, c.position))
            .collect::<Vec<_>>(),
        [
            (Some(cats[0].id), 0),
            (Some(cats[0].id), 1),
            (Some(cats[1].id), 0),
            (Some(cats[1].id), 1)
        ]
    );
    assert_eq!(c.general, listed[2].id);
    assert_eq!(
        c.channels,
        vec![
            (listed[0].id, Posters::Admins),
            (listed[1].id, Posters::Moderators),
            (listed[2].id, Posters::Everyone),
            (listed[3].id, Posters::ModeratorsOnly)
        ]
    );

    // The reconcile sees each workspace's own channels.
    let facts = conversation.facts(club).await.unwrap();
    assert_eq!(facts.channels.len(), 4);
    assert_eq!(facts.tuples.len(), 4);
    assert_eq!(
        conversation.facts(Uuid::now_v7()).await.unwrap(),
        ChannelFacts::default()
    );
    let named = conversation
        .names(&[c.general, Uuid::now_v7()])
        .await
        .unwrap();
    assert_eq!(named.len(), 1, "unknown ids are left out");
    assert_eq!(named[&c.general], GENERAL);
    assert!(conversation.names(&[]).await.unwrap().is_empty());

    // Rolled back: nothing made.
    let other = Uuid::now_v7();
    let mut tx = db.pool.begin().await.unwrap();
    Conversation::create_defaults(&mut tx, other, Kind::Community, ada)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(
        conversation.facts(other).await.unwrap(),
        ChannelFacts::default()
    );
    assert!(conversation.categories(other).await.unwrap().is_empty());
    db.drop().await;
}

async fn create(db: &TestDb, new: &NewChannel<'_>) -> Result<Channel, Error> {
    let mut tx = db.pool.begin().await.expect("begin");
    let made = Conversation::create_channel(&mut tx, new).await;
    match made {
        Ok((channel, fact)) => {
            tx.commit().await.expect("commit");
            assert_eq!(
                fact,
                tuple::channel_workspace(&channel.id.to_string(), &new.workspace.to_string())
            );
            Ok(channel)
        }
        Err(e) => {
            tx.rollback().await.expect("roll back");
            Err(e)
        }
    }
}

/// New channels go at the end of their category; names are unique per
/// workspace; categories are unique whatever their case and must be the
/// workspace's own.
#[tokio::test]
async fn channels_and_categories_are_made_in_order_with_unique_names() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let conversation = Conversation::new(db.pool.clone());
    let (club, team, ada) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    defaults(&db, club, Kind::Community, ada).await;
    defaults(&db, team, Kind::Team, ada).await;
    let cats = conversation.categories(club).await.unwrap();
    let text = cats[1].id;
    let new = |name: &'static str, category: Option<Uuid>| NewChannel {
        workspace: club,
        name,
        kind: ChannelKind::Text,
        category,
        topic: "",
        by: ada,
    };

    let design = create(
        &db,
        &NewChannel {
            topic: "Pixels",
            ..new("design", Some(text))
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (design.position, design.category_id, design.topic.as_str()),
        (2, Some(text), "Pixels"),
        "after #general and #moderators"
    );
    assert!(design.created_at_ms > 0);
    let loose = create(&db, &new("lobby", None)).await.unwrap();
    assert_eq!((loose.position, loose.category_id), (0, None));

    // Uncategorised first, then by category.
    let listed = conversation.channels(club).await.unwrap();
    assert_eq!(
        names(&listed),
        [
            "lobby",
            "rules",
            "announcements",
            "general",
            "moderators",
            "design"
        ]
    );
    assert_eq!(listed[5], design);

    // Taken in this workspace (a template's name too), free in another.
    assert_eq!(
        create(&db, &new("design", None)).await,
        Err(Error::NameTaken)
    );
    assert_eq!(
        create(&db, &new("rules", Some(text))).await,
        Err(Error::NameTaken)
    );
    let elsewhere = create(
        &db,
        &NewChannel {
            workspace: team,
            ..new("design", None)
        },
    )
    .await
    .unwrap();
    assert_eq!(elsewhere.position, 2, "after #general and #random");
    // Another workspace's category, or none at all.
    assert_eq!(
        create(
            &db,
            &NewChannel {
                workspace: team,
                ..new("art", Some(text))
            }
        )
        .await,
        Err(Error::NoSuchCategory)
    );
    assert_eq!(
        create(&db, &new("art", Some(Uuid::now_v7()))).await,
        Err(Error::NoSuchCategory)
    );
    // An archived channel's name is free again.
    sqlx::query("UPDATE conversation.channels SET archived_at = now() WHERE id = $1")
        .bind(design.id)
        .execute(&db.pool)
        .await
        .unwrap();
    create(&db, &new("design", None)).await.unwrap();
    assert!(
        conversation
            .facts(club)
            .await
            .unwrap()
            .channels
            .contains(&design.id),
        "archived channels keep their relationships"
    );

    // Categories: at the end, unique whatever the case.
    let projects = conversation
        .create_category(club, "Projects")
        .await
        .unwrap();
    assert_eq!((projects.position, projects.workspace_id), (2, club));
    assert_eq!(
        conversation.create_category(club, "PROJECTS").await,
        Err(Error::NameTaken)
    );
    assert_eq!(
        conversation.create_category(club, "information").await,
        Err(Error::NameTaken)
    );
    let first = conversation
        .create_category(team, "Projects")
        .await
        .unwrap();
    assert_eq!(first.position, 0, "a team starts with none");
    assert_eq!(
        conversation.categories(club).await.unwrap().last(),
        Some(&projects)
    );

    // Deleting a category leaves its channels uncategorised.
    sqlx::query("DELETE FROM conversation.categories WHERE id = $1")
        .bind(text)
        .execute(&db.pool)
        .await
        .unwrap();
    let general = conversation
        .channels(club)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "general")
        .unwrap();
    assert_eq!(general.category_id, None);
    db.drop().await;
}

/// Joined and hidden channels (slice 5.2): joining twice counts once,
/// counts are per channel, leaving and hiding say whether they changed
/// anything, and a workspace's are forgotten together (its DMs and other
/// workspaces' channels stay).
#[tokio::test]
async fn joined_and_hidden_channels_are_kept_per_person() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let c = Conversation::new(db.pool.clone());
    let (ws, other, ada, bo) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let team = defaults(&db, ws, Kind::Team, ada).await;
    let elsewhere = defaults(&db, other, Kind::Community, ada).await;
    let random = team.channels[1].0;
    let mut tx = db.pool.begin().await.unwrap();
    let n = Conversation::join_all_in(&mut tx, &[team.general, random], &[ada, bo])
        .await
        .unwrap();
    assert_eq!(n, 4);
    assert_eq!(
        Conversation::join_all_in(&mut tx, &[random], &[ada])
            .await
            .unwrap(),
        0,
        "once"
    );
    Conversation::join_all_in(&mut tx, &[elsewhere.general], &[bo])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(c.joined(bo, ws).await.unwrap().len(), 2);
    assert_eq!(c.joined_counts(&[random]).await.unwrap()[&random], 2);
    assert_eq!(
        c.channel(random).await.unwrap().map(|ch| ch.workspace_id),
        Some(ws)
    );
    assert!(c.leave(random, ada).await.unwrap());
    assert!(!c.leave(random, ada).await.unwrap());
    assert_eq!(c.joined_counts(&[random]).await.unwrap()[&random], 1);

    assert!(c.hide(bo, random, true).await.unwrap());
    assert!(!c.hide(bo, random, true).await.unwrap());
    assert_eq!(c.hidden(bo, ws).await.unwrap().len(), 1);
    assert!(c.hidden(bo, other).await.unwrap().is_empty());

    let mut tx = db.pool.begin().await.unwrap();
    Conversation::forget_member_in(&mut tx, ws, bo)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(c.joined(bo, ws).await.unwrap().is_empty());
    assert!(c.hidden(bo, ws).await.unwrap().is_empty());
    assert_eq!(
        c.joined(bo, other).await.unwrap().len(),
        1,
        "another workspace's stay"
    );
    assert!(
        !Conversation::joining_began(&db.pool)
            .await
            .unwrap()
            .is_empty()
    );
    db.drop().await;
}
