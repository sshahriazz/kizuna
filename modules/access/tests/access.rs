//! Access against a real PostgreSQL (18+) and a real SpiceDB: the slice 2.9
//! done-checks. Each test makes its own database from
//! `KIZUNA_TEST_DATABASE_URL` and its own SpiceDB datastore
//! (`spicedb serve-testing`, one per key); without either they pass
//! without running (CI has both and requires them).
//!
//! - a relay stopped part-way (before or after SpiceDB has a change)
//!   converges once it runs again;
//! - a revocation is denied here before SpiceDB has it;
//! - SpiceDB down: cached decisions serve, anything uncached is denied;
//! - the reconcile repairs drift; the rebuild refills an empty SpiceDB;
//! - another node's change reaches this node's cache through Watch;
//! - deleting a role, a ban, timeouts and mutes clean up as §5.3 says.

#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kizuna_contract_authz::spicedb::RelationshipUpdate;
use kizuna_contract_authz::testing::TestSpiceDb;
use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_authz::{Capability, ChannelPermission, Rule};
use kizuna_kernel::{BreakerConfig, Kernel, LongLived as _};
use kizuna_module_access::{
    Access, CacheConfig, Change, Checker as _, FactSource, Facts, NewRole, NoFacts, Resource, Sink,
    Source, SpiceDb, Who, migrate,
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
            .max_connections(16)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.expect("migrations");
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

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// A SpiceDB that fails on cue: the next `ok` writes go through, then each
/// fails; with `after_write`, the last allowed one is applied and still
/// reported failed (a relay stopped between SpiceDB's answer and the mark).
struct Flaky {
    inner: SpiceDb,
    ok: AtomicUsize,
    after_write: bool,
}

impl Sink for Flaky {
    fn write(&self, updates: Vec<RelationshipUpdate>) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let left = self.ok.load(Ordering::SeqCst);
            if left == 0 {
                return Err("stopped".into());
            }
            self.ok.store(left - 1, Ordering::SeqCst);
            let written = self.inner.write(updates).await;
            if self.after_write && left == 1 {
                return Err("stopped after SpiceDB had it".into());
            }
            written
        })
    }
}

/// Directory's and conversation's facts, as tests set them.
#[derive(Default)]
struct TestFacts(Vec<Tuple>);

impl FactSource for TestFacts {
    fn relations(&self) -> &[(&'static str, &'static str)] {
        &kizuna_module_access::EXTERNAL
    }
    fn facts(&self, aggregate: Uuid) -> BoxFuture<'_, Result<Facts, String>> {
        let ws = aggregate.to_string();
        let tuples: Vec<Tuple> = self
            .0
            .iter()
            .filter(|t| t.resource_id == ws || t.subject_id == ws)
            .cloned()
            .collect();
        let channels = tuples
            .iter()
            .filter(|t| t.resource_type == tuple::CHANNEL)
            .filter_map(|t| t.resource_id.parse().ok())
            .collect();
        Box::pin(async move {
            Ok(Facts {
                tuples,
                channels,
                ..Facts::default()
            })
        })
    }
}

struct World {
    db: TestDb,
    kernel: Kernel,
    endpoint: tonic::transport::Channel,
    spicedb_db: Option<TestSpiceDb>,
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let Some(spicedb) = TestSpiceDb::start().await else {
            db.drop().await;
            return None;
        };
        Some(Self {
            endpoint: spicedb.channel(),
            db,
            kernel: Kernel::start(),
            spicedb_db: Some(spicedb),
        })
    }

    /// The preshared key of SpiceDB's datastore `key`, unique to this run.
    fn bearer(&self, key: &str) -> kizuna_contract_authz::Bearer {
        self.spicedb_db.as_ref().expect("running").bearer(key)
    }

    /// SpiceDB's datastore `key`, with the schema loaded.
    async fn spicedb(&self, key: &str) -> SpiceDb {
        let clients = kizuna_contract_authz::Clients::new(self.endpoint.clone(), self.bearer(key));
        let breaker = self.kernel.breaker(
            "spicedb",
            BreakerConfig {
                failures_to_open: 1_000,
                ..BreakerConfig::default()
            },
        );
        let s = SpiceDb::new(clients, breaker);
        s.write_schema().await.expect("schema");
        s
    }

    async fn access(&self, key: &str, cache: CacheConfig) -> Access {
        let access = Access::new(self.db.pool.clone(), self.spicedb(key).await, cache);
        access.seed().await.unwrap();
        access
    }

    async fn finish(self) {
        drop(self.spicedb_db);
        self.db.drop().await;
    }
}

/// Runs the relay until nothing is pending.
async fn relay_all(access: &Access) {
    let mut relay = access.relay();
    for _ in 0..200 {
        relay.run_once().await.unwrap();
        if access.status().await.unwrap().pending == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the relay didn't finish");
}

/// A workspace: owner Olu; members Lina, Omar, Ana; the base role; a
/// public channel and a private one; Moderator (Lina) can ban.
struct Ws {
    id: Uuid,
    olu: Uuid,
    lina: Uuid,
    omar: Uuid,
    ana: Uuid,
    base: Uuid,
    moderator: Uuid,
    general: Uuid,
    private: Uuid,
    facts: TestFacts,
}

async fn workspace(access: &Access) -> Ws {
    let (id, olu, lina, omar, ana) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let (general, private) = (Uuid::now_v7(), Uuid::now_v7());
    let ws = id.to_string();
    let mut facts = vec![tuple::owner(&ws, &olu.to_string())];
    for p in [olu, lina, omar, ana] {
        facts.push(tuple::member(&ws, &p.to_string()));
    }
    for c in [general, private] {
        facts.push(tuple::channel_workspace(&c.to_string(), &ws));
    }
    let store = access.store();
    store
        .write_facts(
            id,
            &facts.iter().cloned().map(Change::touch).collect::<Vec<_>>(),
        )
        .await
        .unwrap();
    let base = store.base_role(id).await.unwrap();
    assert_eq!(store.base_role(id).await.unwrap(), base, "made once");
    let moderator = store
        .create_role(
            id,
            &NewRole {
                name: "Moderator".into(),
                color: Some(0x0000_aaff),
                position: 2,
                hoist: true,
                mentionable: true,
            },
        )
        .await
        .unwrap();
    store
        .assign_role(id, lina, moderator, None, Some(olu))
        .await
        .unwrap();
    store
        .grant(
            id,
            Capability::BanMembers,
            Who::Role(moderator),
            None,
            Some(olu),
        )
        .await
        .unwrap();
    for rule in [Rule::Viewer, Rule::Poster] {
        store
            .set_access(id, general, rule, Who::Role(base), None, Some(olu))
            .await
            .unwrap();
        store
            .set_access(id, private, rule, Who::Person(lina), None, Some(olu))
            .await
            .unwrap();
    }
    Ws {
        id,
        olu,
        lina,
        omar,
        ana,
        base,
        moderator,
        general,
        private,
        facts: TestFacts(facts),
    }
}

fn channel(ws: &Ws, c: Uuid) -> Resource {
    Resource::Channel {
        workspace: Some(ws.id),
        channel: c,
    }
}

#[tokio::test]
async fn the_rules_through_postgres_the_relay_and_spicedb() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("rules", CacheConfig::default()).await;
    let w = workspace(&access).await;
    relay_all(&access).await;
    let a = access.authorizer();

    let lina = a.decide(w.lina, Resource::Workspace(w.id)).await;
    assert_eq!(lina.source, Source::SpiceDb);
    assert_eq!(
        lina.capabilities(),
        vec![Capability::BanMembers],
        "Moderator"
    );
    let again = a.decide(w.lina, Resource::Workspace(w.id)).await;
    assert_eq!(
        (again.source, again.capabilities()),
        (Source::Cache, lina.capabilities())
    );
    assert_eq!(
        a.decide(w.olu, Resource::Workspace(w.id))
            .await
            .capabilities()
            .len(),
        Capability::ALL.len(),
        "the owner can do everything"
    );
    assert!(
        a.decide(w.omar, Resource::Workspace(w.id))
            .await
            .capabilities()
            .is_empty()
    );

    let general = a.decide(w.omar, channel(&w, w.general)).await;
    assert!(general.allows(ChannelPermission::View) && general.allows(ChannelPermission::Post));
    assert!(
        !a.decide(w.omar, channel(&w, w.private))
            .await
            .allows(ChannelPermission::View)
    );
    assert!(
        a.decide(w.lina, channel(&w, w.private))
            .await
            .allows(ChannelPermission::Post)
    );

    // Shared with one person on the fly, until a time.
    access
        .store()
        .set_access(
            w.id,
            w.private,
            Rule::Viewer,
            Who::Person(w.omar),
            Some(now_ms() + 60_000),
            Some(w.olu),
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let omar = a.decide(w.omar, channel(&w, w.private)).await;
    assert!(omar.allows(ChannelPermission::View) && !omar.allows(ChannelPermission::Post));

    // An end already passed is refused.
    let past = access
        .store()
        .grant(
            w.id,
            Capability::PinMessages,
            Who::Person(w.ana),
            Some(now_ms() - 1),
            None,
        )
        .await;
    assert!(matches!(past, Err(kizuna_module_access::Error::Invalid(_))));
    world.finish().await;
}

#[tokio::test]
async fn a_relay_stopped_part_way_converges() {
    let Some(world) = World::new().await else {
        return;
    };
    let spicedb = world.spicedb("relay").await;
    let pool = world.db.pool.clone();
    let cache = CacheConfig::default();
    let w = {
        let setup = Access::new(pool.clone(), spicedb.clone(), cache);
        let w = workspace(&setup).await;
        let s = setup.store();
        s.ban(w.id, w.ana, Some("spam"), w.olu).await.unwrap();
        s.time_out(w.id, w.omar, now_ms() + 600_000, None, w.lina)
            .await
            .unwrap();
        s.grant(
            w.id,
            Capability::PinMessages,
            Who::Person(w.omar),
            None,
            None,
        )
        .await
        .unwrap();
        s.revoke(w.id, Capability::PinMessages, Who::Person(w.omar))
            .await
            .unwrap();
        w
    };
    let committed: i64 =
        sqlx::query_scalar("SELECT last_seq FROM access.authz_heads WHERE aggregate_id = $1")
            .bind(w.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(committed >= 10, "{committed} changes");

    for (ok, after_write) in [(3, false), (2, true), (0, false), (1, true)] {
        let flaky = Arc::new(Flaky {
            inner: spicedb.clone(),
            ok: AtomicUsize::new(ok),
            after_write,
        });
        let stopped = Access::with(
            pool.clone(),
            spicedb.clone(),
            flaky,
            Arc::new(spicedb.clone()),
            cache,
        );
        assert!(
            stopped.relay().run_once().await.is_err(),
            "it stops part-way"
        );
    }
    let applied: i64 =
        sqlx::query_scalar("SELECT applied_seq FROM access.authz_heads WHERE aggregate_id = $1")
            .bind(w.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        applied > 0 && applied < committed,
        "part-way: {applied} of {committed}"
    );

    // A new process: the changes still on their way deny there at once.
    let access = Access::new(pool.clone(), spicedb.clone(), cache);
    assert_eq!(
        access
            .authorizer()
            .decide(w.olu, Resource::Workspace(w.id))
            .await
            .source,
        Source::Unavailable,
        "nothing is allowed before it knows what's on its way"
    );
    access.seed().await.unwrap();
    assert_eq!(
        access
            .authorizer()
            .decide(w.olu, Resource::Workspace(w.id))
            .await
            .source,
        Source::Revoked
    );
    relay_all(&access).await;
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM access.authz_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "applied changes leave the outbox");
    let report = access.reconcile(&w.facts).await.unwrap();
    assert_eq!(report.fixed(), 0, "SpiceDB matches Postgres: {report:?}");
    assert!(report.expected > 10);

    let a = access.authorizer();
    let ana = a.decide(w.ana, channel(&w, w.general)).await;
    assert!(ana.permissions().is_empty(), "banned");
    let omar = a.decide(w.omar, channel(&w, w.general)).await;
    assert!(
        omar.allows(ChannelPermission::View) && !omar.allows(ChannelPermission::Post),
        "timed out"
    );
    assert!(
        !a.decide(w.omar, Resource::Workspace(w.id))
            .await
            .can(Capability::PinMessages),
        "revoked"
    );
    world.finish().await;
}

#[tokio::test]
async fn a_revocation_is_denied_before_spicedb_has_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("revoke", CacheConfig::default()).await;
    let w = workspace(&access).await;
    access
        .store()
        .grant(
            w.id,
            Capability::KickMembers,
            Who::Person(w.omar),
            None,
            None,
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let a = access.authorizer();
    assert!(
        a.decide(w.omar, Resource::Workspace(w.id))
            .await
            .can(Capability::KickMembers)
    );
    assert!(
        a.decide(w.lina, Resource::Workspace(w.id))
            .await
            .can(Capability::BanMembers)
    );

    // Revoked; the relay hasn't run.
    access
        .store()
        .revoke(w.id, Capability::KickMembers, Who::Person(w.omar))
        .await
        .unwrap();
    let omar = a.decide(w.omar, Resource::Workspace(w.id)).await;
    assert_eq!(
        (omar.source, omar.can(Capability::KickMembers)),
        (Source::Revoked, false)
    );
    let spicedb_says = kizuna_module_access::Checker::permissions(
        access.spicedb(),
        w.omar,
        Resource::Workspace(w.id),
        None,
    )
    .await
    .unwrap();
    assert_ne!(spicedb_says, 0, "SpiceDB doesn't have the revocation yet");
    let lina = a.decide(w.lina, Resource::Workspace(w.id)).await;
    assert!(
        lina.can(Capability::BanMembers),
        "someone else is unaffected"
    );
    assert_ne!(lina.source, Source::Revoked);

    // A role losing a capability may affect anyone there.
    access
        .store()
        .revoke(w.id, Capability::BanMembers, Who::Role(w.moderator))
        .await
        .unwrap();
    assert_eq!(
        a.decide(w.lina, Resource::Workspace(w.id)).await.source,
        Source::Revoked
    );

    relay_all(&access).await;
    let omar = a.decide(w.omar, Resource::Workspace(w.id)).await;
    assert_eq!(
        (omar.source, omar.can(Capability::KickMembers)),
        (Source::SpiceDb, false)
    );
    assert!(
        !a.decide(w.lina, Resource::Workspace(w.id))
            .await
            .can(Capability::BanMembers)
    );
    world.finish().await;
}

#[tokio::test]
async fn spicedb_down_cached_decisions_serve_and_the_rest_is_denied() {
    let Some(mut world) = World::new().await else {
        return;
    };
    // Always ask SpiceDB; serve the cache only when it can't answer.
    let cache = CacheConfig {
        fresh: Duration::ZERO,
        settled: Duration::ZERO,
        max_age: Duration::from_secs(60),
        capacity: 1_000,
    };
    let access = world.access("down", cache).await;
    let w = workspace(&access).await;
    relay_all(&access).await;
    let a = access.authorizer();
    let lina = a.decide(w.lina, channel(&w, w.private)).await;
    assert_eq!(lina.source, Source::SpiceDb);
    assert!(lina.allows(ChannelPermission::Post));

    drop(world.spicedb_db.take()); // SpiceDB stops.
    let lina = a.decide(w.lina, channel(&w, w.private)).await;
    assert_eq!(lina.source, Source::Stale);
    assert!(
        lina.allows(ChannelPermission::Post),
        "served from the cache"
    );
    let omar = a.decide(w.omar, channel(&w, w.general)).await;
    assert_eq!(omar.source, Source::Unavailable);
    assert!(omar.permissions().is_empty(), "fails closed");
    world.finish().await;
}

#[tokio::test]
async fn the_reconcile_repairs_drift_and_the_rebuild_refills() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("drift", CacheConfig::default()).await;
    let w = workspace(&access).await;
    relay_all(&access).await;
    assert_eq!(access.reconcile(&w.facts).await.unwrap().fixed(), 0);

    // Lost: the Moderator grant. Stray: Omar as a manager of #private.
    let grant = tuple::grant(
        &w.id.to_string(),
        Capability::BanMembers,
        &Who::Role(w.moderator).subject(),
    );
    let stray = tuple::access(
        &w.private.to_string(),
        Rule::Manager,
        &Who::Person(w.omar).subject(),
    );
    access
        .spicedb()
        .write(vec![grant.delete(), stray.touch()])
        .await
        .unwrap();
    let a = access.authorizer();
    // (The cache doesn't know yet: drift happened outside kizuna.)
    let report = access.reconcile(&w.facts).await.unwrap();
    assert_eq!((report.touched, report.deleted), (1, 1), "{report:?}");
    assert_eq!(
        access.reconcile(&w.facts).await.unwrap().fixed(),
        0,
        "and it stays repaired"
    );
    assert!(
        a.decide(w.lina, Resource::Workspace(w.id))
            .await
            .can(Capability::BanMembers)
    );
    assert!(
        !a.decide(w.omar, channel(&w, w.private))
            .await
            .allows(ChannelPermission::View)
    );

    // A lost SpiceDB: a new, empty datastore, rebuilt from Postgres.
    let fresh = world.access("drift-rebuilt", CacheConfig::default()).await;
    let rebuilt = fresh
        .rebuild(&w.facts, Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(rebuilt.touched, rebuilt.expected, "{rebuilt:?}");
    let f = fresh.authorizer();
    assert!(
        f.decide(w.lina, Resource::Workspace(w.id))
            .await
            .can(Capability::BanMembers)
    );
    assert!(
        f.decide(w.omar, channel(&w, w.general))
            .await
            .allows(ChannelPermission::Post)
    );
    assert!(
        !f.decide(w.omar, channel(&w, w.private))
            .await
            .allows(ChannelPermission::View)
    );
    assert_eq!(fresh.reconcile(&w.facts).await.unwrap().fixed(), 0);
    // Without other modules' facts, theirs aren't touched.
    assert_eq!(fresh.reconcile(&NoFacts).await.unwrap().fixed(), 0);
    world.finish().await;
}

/// A grant that changes nothing (already granted, same end) still writes
/// its relationship: granting again mends SpiceDB if it drifted.
#[tokio::test]
async fn granting_again_mends_a_grant_spicedb_lost() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("grant-again", CacheConfig::default()).await;
    let w = workspace(&access).await;
    relay_all(&access).await;
    let grant = tuple::grant(
        &w.id.to_string(),
        Capability::BanMembers,
        &Who::Role(w.moderator).subject(),
    );
    access.spicedb().write(vec![grant.delete()]).await.unwrap();

    // The same grant again (the workspace's helper gave it): nothing new in
    // Postgres, the relationship written all the same.
    access
        .store()
        .grant(
            w.id,
            Capability::BanMembers,
            Who::Role(w.moderator),
            None,
            Some(w.olu),
        )
        .await
        .unwrap();
    relay_all(&access).await;
    assert_eq!(
        access.reconcile(&w.facts).await.unwrap().fixed(),
        0,
        "SpiceDB has it again"
    );
    world.finish().await;
}

#[tokio::test]
async fn another_node_s_change_reaches_the_cache_through_watch() {
    let Some(world) = World::new().await else {
        return;
    };
    let cache = CacheConfig {
        fresh: Duration::from_secs(600),
        ..CacheConfig::default()
    };
    let here = world.access("watch", cache).await;
    let there = world.access("watch", cache).await;
    let w = workspace(&there).await;
    relay_all(&there).await;
    let mut watcher = here.watcher();
    let _ = tokio::time::timeout(Duration::from_secs(2), watcher.step()).await; // opens
    let a = here.authorizer();
    assert!(
        !a.decide(w.omar, Resource::Workspace(w.id))
            .await
            .can(Capability::ManageInvites)
    );
    assert_eq!(
        a.decide(w.omar, Resource::Workspace(w.id)).await.source,
        Source::Cache
    );

    there
        .store()
        .grant(
            w.id,
            Capability::ManageInvites,
            Who::Role(w.base),
            None,
            None,
        )
        .await
        .unwrap();
    relay_all(&there).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let _ = tokio::time::timeout(Duration::from_millis(500), watcher.step()).await;
        let omar = a.decide(w.omar, Resource::Workspace(w.id)).await;
        if omar.can(Capability::ManageInvites) {
            assert_eq!(omar.source, Source::SpiceDb);
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Watch never told this node"
        );
    }
    let saved: Option<String> =
        sqlx::query_scalar("SELECT watch_revision FROM access.authz_sync_state")
            .fetch_one(&world.db.pool)
            .await
            .unwrap();
    assert!(saved.is_some(), "where to resume is saved");
    world.finish().await;
}

#[tokio::test]
async fn deleting_a_role_and_banning_clean_up() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("cleanup", CacheConfig::default()).await;
    let w = workspace(&access).await;
    let s = access.store();
    s.set_access(
        w.id,
        w.private,
        Rule::Manager,
        Who::Role(w.moderator),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(s.highest_position(w.id, w.lina).await.unwrap(), 2);
    assert_eq!(s.highest_position(w.id, w.omar).await.unwrap(), 0);
    assert!(matches!(
        s.delete_role(w.id, w.base).await,
        Err(kizuna_module_access::Error::Invalid(_))
    ));
    assert!(matches!(
        s.assign_role(w.id, w.omar, w.base, None, None).await,
        Err(kizuna_module_access::Error::Invalid(_))
    ));
    assert!(matches!(
        s.assign_role(Uuid::now_v7(), w.omar, w.moderator, None, None)
            .await,
        Err(kizuna_module_access::Error::NotFound("role"))
    ));

    s.delete_role(w.id, w.moderator).await.unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM access.member_roles WHERE role_id = $1)
              + (SELECT count(*) FROM access.workspace_grants WHERE subject_id = $1)
              + (SELECT count(*) FROM access.channel_access WHERE subject_id = $1)",
    )
    .bind(w.moderator)
    .fetch_one(&world.db.pool)
    .await
    .unwrap();
    assert_eq!(left, 0, "nothing names the deleted role");

    // Lina (viewer and poster of #private by name) is banned, then let back.
    s.ban(w.id, w.lina, None, w.olu).await.unwrap();
    s.ban(w.id, w.lina, None, w.olu).await.unwrap(); // again: nothing new
    s.lift_ban(w.id, w.lina, w.olu).await.unwrap();
    s.time_out(w.id, w.omar, now_ms() + 60_000, Some("cool off"), w.olu)
        .await
        .unwrap();
    s.time_out(w.id, w.omar, now_ms() + 120_000, None, w.olu)
        .await
        .unwrap(); // replaces it
    s.mute(w.id, w.general, w.ana, now_ms() + 60_000, None, w.olu)
        .await
        .unwrap();
    relay_all(&access).await;
    let history: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM access.bans) * 100
              + (SELECT count(*) FROM access.timeouts) * 10
              + (SELECT count(*) FROM access.timeouts WHERE during @> now())",
    )
    .fetch_one(&world.db.pool)
    .await
    .unwrap();
    assert_eq!(
        history, 121,
        "one ban kept as history, two timeouts, one in force"
    );

    let a = access.authorizer();
    let lina = a.decide(w.lina, channel(&w, w.private)).await;
    assert!(
        lina.permissions().is_empty(),
        "the ban took her access to #private"
    );
    assert!(
        a.decide(w.lina, channel(&w, w.general))
            .await
            .allows(ChannelPermission::Post),
        "unbanned"
    );
    let ana = a.decide(w.ana, channel(&w, w.general)).await;
    assert!(
        ana.allows(ChannelPermission::View)
            && !ana.allows(ChannelPermission::Post)
            && !ana.allows(ChannelPermission::React),
        "muted"
    );
    s.unmute(w.id, w.general, w.ana).await.unwrap();
    s.end_time_out(w.id, w.omar).await.unwrap();
    relay_all(&access).await;
    assert!(
        a.decide(w.ana, channel(&w, w.general))
            .await
            .allows(ChannelPermission::React)
    );
    assert!(
        a.decide(w.omar, channel(&w, w.general))
            .await
            .allows(ChannelPermission::Post)
    );
    assert_eq!(access.reconcile(&w.facts).await.unwrap().fixed(), 0);
    world.finish().await;
}

#[tokio::test]
async fn only_other_modules_facts_go_through_write_facts() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access("facts", CacheConfig::default()).await;
    let ws = Uuid::now_v7();
    let own = tuple::banned(&ws.to_string(), &Uuid::now_v7().to_string());
    assert!(matches!(
        access.store().write_facts(ws, &[Change::touch(own)]).await,
        Err(kizuna_module_access::Error::Invalid(_))
    ));
    world.finish().await;
}

/// Steps `watcher` until `done`, up to 10 s.
async fn watch_until(
    watcher: &mut kizuna_module_access::Watcher,
    what: &str,
    mut done: impl AsyncFnMut() -> bool,
) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let _ = tokio::time::timeout(Duration::from_millis(300), watcher.step()).await;
        if done().await {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "never: {what}");
    }
}

#[tokio::test]
async fn a_change_drops_the_decisions_of_its_workspace_only() {
    let Some(world) = World::new().await else {
        return;
    };
    let cache = CacheConfig {
        fresh: Duration::from_secs(600),
        ..CacheConfig::default()
    };
    let here = world.access("places", cache).await;
    let there = world.access("places", cache).await;
    let (w1, w2) = (workspace(&there).await, workspace(&there).await);
    relay_all(&there).await;
    let mut watcher = here.watcher();
    let _ = tokio::time::timeout(Duration::from_secs(2), watcher.step()).await; // opens
    let a = here.authorizer();
    let elsewhere = [Resource::Workspace(w2.id), channel(&w2, w2.general)];
    for r in elsewhere {
        a.decide(w2.omar, r).await;
        assert_eq!(a.decide(w2.omar, r).await.source, Source::Cache);
    }
    assert!(
        !a.decide(w1.omar, Resource::Workspace(w1.id))
            .await
            .can(Capability::BanMembers)
    );

    // A role's change (Omar becomes a moderator in w1): only w1's decisions go.
    there
        .store()
        .assign_role(w1.id, w1.omar, w1.moderator, None, Some(w1.olu))
        .await
        .unwrap();
    relay_all(&there).await;
    watch_until(
        &mut watcher,
        "the role change reached this node",
        async || {
            a.decide(w1.omar, Resource::Workspace(w1.id))
                .await
                .can(Capability::BanMembers)
        },
    )
    .await;
    for r in elsewhere {
        assert_eq!(
            a.decide(w2.omar, r).await.source,
            Source::Cache,
            "w2 untouched"
        );
    }

    // A channel's change (Omar may see w1's private channel): the same.
    assert!(
        !a.decide(w1.omar, channel(&w1, w1.private))
            .await
            .allows(ChannelPermission::View)
    );
    there
        .store()
        .set_access(
            w1.id,
            w1.private,
            Rule::Viewer,
            Who::Person(w1.omar),
            None,
            Some(w1.olu),
        )
        .await
        .unwrap();
    relay_all(&there).await;
    watch_until(
        &mut watcher,
        "the channel change reached this node",
        async || {
            a.decide(w1.omar, channel(&w1, w1.private))
                .await
                .allows(ChannelPermission::View)
        },
    )
    .await;
    for r in elsewhere {
        assert_eq!(
            a.decide(w2.omar, r).await.source,
            Source::Cache,
            "w2 untouched"
        );
    }
    world.finish().await;
}

/// SpiceDB stops counting a relationship at its end without telling Watch:
/// the decisions there are asked again then, whether the end was stored
/// before Watch opened (loaded) or arrived through it.
#[tokio::test]
async fn an_end_drops_the_decisions_there_without_any_watch_event() {
    let Some(world) = World::new().await else {
        return;
    };
    let cache = CacheConfig {
        fresh: Duration::from_secs(600),
        ..CacheConfig::default()
    };
    // Changes are made on one node; this one hears of them only through Watch.
    let there = world.access("ends", cache).await;
    let here = world.access("ends", cache).await;
    let w = workspace(&there).await;
    let store = there.store();
    let a = here.authorizer();
    let ws = Resource::Workspace(w.id);
    // Omar moderates until shortly, stored before Watch opens.
    let omar_until = now_ms() + 4_000;
    store
        .assign_role(w.id, w.omar, w.moderator, Some(omar_until), Some(w.olu))
        .await
        .unwrap();
    relay_all(&there).await;
    let mut watcher = here.watcher();
    let _ = tokio::time::timeout(Duration::from_secs(2), watcher.step()).await; // saves where to start

    // Waits until Watch has passed on a change in `w`: Olu's cached decision
    // there is dropped (so Watch is open, and the stored ends are loaded).
    let olu_dropped = async |watcher: &mut kizuna_module_access::Watcher, what: &str| {
        assert_eq!(a.decide(w.olu, ws).await.source, Source::Cache);
        watch_until(watcher, what, async || {
            a.decide(w.olu, ws).await.source == Source::SpiceDb
        })
        .await;
    };
    a.decide(w.olu, ws).await;
    // In-memory SpiceDB answers a Watch only with a change: make one in `w`.
    store
        .set_access(
            w.id,
            w.private,
            Rule::Viewer,
            Who::Person(w.ana),
            None,
            Some(w.olu),
        )
        .await
        .unwrap();
    relay_all(&there).await;
    olu_dropped(&mut watcher, "Watch passed on the first change").await;

    // Ana moderates until shortly, through Watch.
    let ana_until = now_ms() + 2_000;
    store
        .assign_role(w.id, w.ana, w.moderator, Some(ana_until), Some(w.olu))
        .await
        .unwrap();
    relay_all(&there).await;
    olu_dropped(&mut watcher, "Watch passed on Ana's role").await;

    // Both are moderators, cached; nothing changes from here on.
    for who in [w.ana, w.omar] {
        assert!(a.decide(who, ws).await.can(Capability::BanMembers));
        assert_eq!(a.decide(who, ws).await.source, Source::Cache);
    }
    // Past both ends (and END_MARGIN) both are asked again, and they're
    // no longer moderators; without the ends they'd be cached for 10 min.
    let margin = i64::try_from(kizuna_module_access::END_MARGIN.as_millis()).unwrap();
    while now_ms() < omar_until.max(ana_until) + margin + 100 {
        let _ = tokio::time::timeout(Duration::from_millis(300), watcher.step()).await;
    }
    for who in [w.ana, w.omar] {
        let d = a.decide(who, ws).await;
        assert_eq!(d.source, Source::SpiceDb, "asked again at the end");
        assert!(!d.can(Capability::BanMembers), "no longer a moderator");
    }
    world.finish().await;
}

/// The 2026-12-06 restore drill: on a SpiceDB without its schema every
/// call is refused ("object definition not found"). Those refusals mustn't
/// open the breaker, or the rebuild's own schema load is refused too.
#[tokio::test]
async fn refusals_don_t_open_the_breaker_so_a_rebuild_can_load_the_schema() {
    let Some(world) = World::new().await else {
        return;
    };
    let clients =
        kizuna_contract_authz::Clients::new(world.endpoint.clone(), world.bearer("no-schema"));
    // As the server's (apps/kizuna/src/authz.rs).
    let breaker = world.kernel.breaker(
        "spicedb",
        BreakerConfig {
            failures_to_open: 3,
            open_for: Duration::from_secs(1),
            call_timeout: Duration::from_millis(500),
        },
    );
    let spicedb = SpiceDb::new(clients, breaker);
    for _ in 0..10 {
        let refused = spicedb.revision().await.expect_err("no schema yet");
        assert!(
            !refused.contains("breaker"),
            "refused by SpiceDB, not the breaker: {refused}"
        );
    }
    spicedb.write_schema().await.expect("the schema loads");
    spicedb.revision().await.expect("answers now");
    world.finish().await;
}

/// The server's breaker (apps/kizuna/src/authz.rs).
fn server_breaker(kernel: &Kernel) -> kizuna_kernel::Breaker {
    kernel.breaker(
        "spicedb",
        BreakerConfig {
            failures_to_open: 3,
            open_for: Duration::from_secs(1),
            call_timeout: Duration::from_millis(500),
        },
    )
}

#[tokio::test]
async fn a_burst_of_checks_takes_turns_and_every_one_is_answered() {
    let Some(world) = World::new().await else {
        return;
    };
    let clients =
        kizuna_contract_authz::Clients::new(world.endpoint.clone(), world.bearer("burst"));
    let spicedb =
        SpiceDb::new(clients, server_breaker(&world.kernel)).with_reads(2, Duration::from_secs(30));
    spicedb.write_schema().await.expect("schema");
    let ws = Uuid::now_v7();
    // As sessions connecting at once: 300 people, nothing cached.
    let answers = futures_util::future::join_all(
        (0..300).map(|_| spicedb.permissions(Uuid::now_v7(), Resource::Workspace(ws), None)),
    )
    .await;
    let failed: Vec<_> = answers.iter().filter_map(|a| a.as_ref().err()).collect();
    assert!(
        failed.is_empty(),
        "{} unanswered, e.g. {:?}",
        failed.len(),
        failed.first()
    );
    assert!(
        answers.iter().all(|a| a == &Ok(0)),
        "strangers may do nothing"
    );
    world.finish().await;
}

#[tokio::test]
async fn busy_isn_t_an_outage_so_the_breaker_stays_closed() {
    let Some(world) = World::new().await else {
        return;
    };
    let clients = kizuna_contract_authz::Clients::new(world.endpoint.clone(), world.bearer("busy"));
    // No places at all: every read waits 20 ms and is turned away.
    let spicedb = SpiceDb::new(clients, server_breaker(&world.kernel))
        .with_reads(0, Duration::from_millis(20));
    spicedb.write_schema().await.expect("schema");
    for _ in 0..10 {
        let busy = spicedb
            .permissions(Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()), None)
            .await
            .expect_err("no place in line");
        assert!(busy.starts_with("busy"), "{busy}");
    }
    // Ten turned away, three would open it: the breaker never saw them.
    spicedb.revision().await.expect("the breaker is closed");
    world.finish().await;
}
