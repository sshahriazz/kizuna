//! Access (slice 2.9; ADR 028; docs/03 §5.3): who can do what, Zanzibar
//! style. Roles are groups of people; each capability lists the roles and
//! people who may use it; each channel lists who can see it, post in it and
//! manage it; anything can be shared with one person, for good or until a
//! time. Taking away is a ban, a timeout or a mute. The rules are
//! `contracts/authz/schema.zed`.
//!
//! - **Postgres is the truth** (the schema `access`, created by [`migrate`]
//!   as the schema owner). [`Store`] changes it, writing each relationship
//!   change to the outbox in the same transaction ([`outbox`]).
//! - **SpiceDB answers**: the [`relay`] keeps it in step;
//!   [`Authorizer`] asks it, caching each decision per (person, workspace or
//!   channel). Revocations deny here at commit, before SpiceDB has them;
//!   if SpiceDB can't answer, uncached questions are denied.
//! - [`watch`] drops cached decisions when SpiceDB changes; the
//!   [`reconcile`] repairs drift, and the rebuild refills a lost SpiceDB.
//!
//! Make it with [`Access::new`] (it never waits for Postgres or SpiceDB),
//! then supervise [`Access::relay`] and [`Access::watcher`]. Nothing is
//! allowed until the relay's first run has read the changes still on their
//! way ([`Access::seed`] does it at once).

pub mod authorizer;
mod live;
mod metrics;
pub mod outbox;
pub mod reconcile;
pub mod relay;
pub mod spicedb;
pub mod store;
mod viewable;
pub mod watch;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use kizuna_contract_authz::tuple::{self, Subject};
use kizuna_contract_authz::{Capability, ChannelPermission};
use sqlx::PgPool;
use uuid::Uuid;

pub use authorizer::{Authorizer, CacheConfig, Decision, Source};
pub use live::{END_MARGIN, Pending, SETTLE, Scope};
pub use metrics::METRICS;
pub use outbox::{Change, Op};
pub use reconcile::{FactSource, Facts, NoFacts, Reconciler, Report};
pub use relay::Relay;
pub use spicedb::{Checker, Sink, SpiceDb};
pub use store::{
    AccessEntry, Agreement, AutomodRow, BanRow, EXTERNAL, GrantRow, Held, HeldRow, Holders, Level,
    MentionRole, MuteRow, NewRole, Posters, RoleEdit, RoleRow, RolesSet, ScreeningRow, Store,
    Template, TimeoutRow,
};
pub use viewable::VIEWABLE_FOR;
pub use watch::Watcher;

use live::Live;

/// Who a grant or an access entry is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Who {
    /// Whoever holds the role.
    Role(Uuid),
    /// One person.
    Person(Uuid),
}

impl Who {
    /// As stored (`subject_kind`): 0 role, 1 person.
    #[must_use]
    pub const fn kind(self) -> i16 {
        match self {
            Self::Role(_) => 0,
            Self::Person(_) => 1,
        }
    }

    #[must_use]
    pub const fn id(self) -> Uuid {
        match self {
            Self::Role(id) | Self::Person(id) => id,
        }
    }

    #[must_use]
    pub fn subject(self) -> Subject {
        match self {
            Self::Role(id) => Subject::Role(id.to_string()),
            Self::Person(id) => Subject::User(id.to_string()),
        }
    }
}

/// What a decision is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resource {
    Workspace(Uuid),
    /// A channel or thread in a workspace (`workspace` set), or a DM or
    /// group DM (and its threads: `workspace` `None`).
    Channel {
        workspace: Option<Uuid>,
        channel: Uuid,
    },
}

impl Resource {
    /// Whose changes it follows: the workspace, or the DM itself.
    #[must_use]
    pub const fn aggregate(self) -> Uuid {
        match self {
            Self::Workspace(ws)
            | Self::Channel {
                workspace: Some(ws),
                ..
            } => ws,
            Self::Channel {
                workspace: None,
                channel,
            } => channel,
        }
    }

    /// `kind:id`, as SpiceDB names it.
    #[must_use]
    pub fn object(self) -> String {
        match self {
            Self::Workspace(ws) => format!("{}:{ws}", tuple::WORKSPACE),
            Self::Channel { channel, .. } => format!("{}:{channel}", tuple::CHANNEL),
        }
    }
}

/// One question: may someone do this there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Question {
    Workspace {
        workspace: Uuid,
        capability: Capability,
    },
    Channel {
        workspace: Option<Uuid>,
        channel: Uuid,
        permission: ChannelPermission,
    },
}

impl Question {
    #[must_use]
    pub const fn resource(self) -> Resource {
        match self {
            Self::Workspace { workspace, .. } => Resource::Workspace(workspace),
            Self::Channel {
                workspace, channel, ..
            } => Resource::Channel { workspace, channel },
        }
    }
}

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The role (or other thing named) isn't there.
    NotFound(&'static str),
    /// Not allowed as asked; the message is safe to show.
    Invalid(String),
    /// Postgres failed; details for the log.
    Database(String),
    /// SpiceDB (or another module) failed; details for the log.
    Unavailable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(what) => write!(f, "no such {what}"),
            Self::Invalid(why) => f.write_str(why),
            Self::Database(e) => write!(f, "database: {e}"),
            Self::Unavailable(e) => write!(f, "unavailable: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

pub(crate) fn now_ms() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// Where access stands, for `/opsz` and the readiness detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Relationship changes committed, not yet in SpiceDB.
    pub pending: i64,
    /// Seconds since the oldest of those was committed.
    pub oldest_pending_secs: Option<i64>,
    pub last_reconcile_ms: Option<i64>,
    pub last_reconcile_fixed: Option<i32>,
}

/// The access module: the store, the authorizer, and what keeps SpiceDB in
/// step. Cheap to clone.
#[derive(Clone)]
pub struct Access {
    pool: PgPool,
    live: Arc<Live>,
    spicedb: SpiceDb,
    sink: Arc<dyn Sink>,
    store: Store,
    authorizer: Authorizer,
    /// Each person's viewable channels, for search (12.2).
    viewable: viewable::Viewable,
}

impl Access {
    /// Access against SpiceDB. Connects to nothing yet.
    #[must_use]
    pub fn new(pool: PgPool, spicedb: SpiceDb, cache: CacheConfig) -> Self {
        let both = Arc::new(spicedb.clone());
        Self::with(pool, spicedb, both.clone(), both, cache)
    }

    /// As [`Access::new`], with the relay writing to `sink` and the
    /// authorizer asking `checker` (tests make them fail on cue).
    #[must_use]
    pub fn with(
        pool: PgPool,
        spicedb: SpiceDb,
        sink: Arc<dyn Sink>,
        checker: Arc<dyn Checker>,
        cache: CacheConfig,
    ) -> Self {
        let live = Arc::new(Live::default());
        Self {
            store: Store::new(pool.clone(), live.clone()),
            authorizer: Authorizer::new(checker, live.clone(), cache),
            pool,
            live,
            spicedb,
            sink,
            viewable: viewable::Viewable::default(),
        }
    }

    /// Reads the changes committed before this process ran and not yet in
    /// SpiceDB (they may take something away: denied there until the relay
    /// has them). Until this or the relay's first run, nothing is allowed.
    ///
    /// # Errors
    /// Postgres can't be read.
    pub async fn seed(&self) -> Result<(), Error> {
        relay::seed(&self.pool, &self.live).await
    }

    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    #[must_use]
    pub fn authorizer(&self) -> &Authorizer {
        &self.authorizer
    }

    #[must_use]
    pub fn spicedb(&self) -> &SpiceDb {
        &self.spicedb
    }

    /// After a transaction with [`outbox::record`] commits (another
    /// module's): its revocations apply here, and the relay wakes.
    pub fn committed(&self, pending: &Pending) {
        self.live.committed(pending);
    }

    /// Waits (at most `within`) until the relay has written every change
    /// to `aggregate` committed here so far to SpiceDB, so what is checked
    /// next has them. Whether it has.
    pub async fn settled(&self, aggregate: Uuid, within: std::time::Duration) -> bool {
        let target = self.live.last_committed(aggregate);
        let deadline = tokio::time::Instant::now() + within;
        loop {
            let applied = self.live.settled.notified();
            tokio::pin!(applied);
            applied.as_mut().enable();
            if self.live.applied_up_to(aggregate, target) {
                return true;
            }
            if tokio::time::timeout_at(deadline, applied).await.is_err() {
                return self.live.applied_up_to(aggregate, target);
            }
        }
    }

    /// A relay, for the supervisor (`authz.relay`).
    #[must_use]
    pub fn relay(&self) -> Relay {
        Relay::new(self.pool.clone(), self.sink.clone(), self.live.clone())
    }

    /// A Watch loop, for the supervisor (`authz.watch`).
    #[must_use]
    pub fn watcher(&self) -> Watcher {
        Watcher::new(self.pool.clone(), self.spicedb.clone(), self.live.clone())
    }

    /// Where access stands.
    ///
    /// # Errors
    /// Postgres can't be read.
    pub async fn status(&self) -> Result<Status, Error> {
        let pending = sqlx::query!(
            r#"SELECT coalesce(sum(h.last_seq - h.applied_seq), 0)::bigint AS "pending!",
                      (SELECT extract(epoch FROM now() - min(created_at))::bigint
                       FROM access.authz_outbox) AS oldest_secs
               FROM access.authz_heads h WHERE h.applied_seq < h.last_seq"#
        )
        .fetch_one(&self.pool)
        .await?;
        let sync = sqlx::query!(
            r#"SELECT (extract(epoch FROM last_reconcile_at) * 1000)::bigint AS at_ms,
                      last_reconcile_fixed
               FROM access.authz_sync_state"#
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(Status {
            pending: pending.pending,
            oldest_pending_secs: pending.oldest_secs,
            last_reconcile_ms: sync.at_ms,
            last_reconcile_fixed: sync.last_reconcile_fixed,
        })
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "access._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("access");
    migrator
}

/// Creates or updates the `access` schema. Run as the schema's owner
/// (`kizuna_migrator`); safe to run again, and from two places at once.
///
/// # Errors
/// A migration failed, or an applied one was changed since.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}

/// This build's migrations the database hasn't applied (empty when up to
/// date), for readiness.
///
/// # Errors
/// The database can't be read (other than the table not existing yet).
pub async fn pending_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let applied: Vec<i64> =
        match sqlx::query_scalar!("SELECT version FROM access._sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
        {
            Ok(versions) => versions,
            // 42P01 undefined_table, 3F000 invalid_schema_name: nothing applied yet.
            Err(sqlx::Error::Database(e))
                if matches!(e.code().as_deref(), Some("42P01" | "3F000")) =>
            {
                Vec::new()
            }
            Err(e) => return Err(e),
        };
    Ok(migrator()
        .iter()
        .map(|m| m.version)
        .filter(|v| !applied.contains(v))
        .collect())
}
