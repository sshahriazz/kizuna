//! Durable jobs (slice 2.7, docs/02 §7): our own small Postgres queue, the
//! Oban model (owner decision 2026-12-07: it replaced the Apalis plan,
//! which can't enqueue in the caller's transaction).
//!
//! - **Enqueued in the caller's transaction** ([`enqueue_in`]): the job
//!   exists only if the change that wants it commits. After the commit the
//!   caller calls [`Jobs::committed`], which wakes this node's worker for
//!   the queue at once (the access outbox's pattern); other nodes find
//!   work by polling each second. No LISTEN/NOTIFY connection is held.
//! - **Claimed with `FOR UPDATE SKIP LOCKED`**, by priority, then due
//!   time, then age ([`Worker`]): the job becomes `running` with a 30 s
//!   **lease** its worker extends every 10 s. A job whose lease runs out
//!   (its node died mid-job) is **rescued** back to `available` by any
//!   node's upkeep ([`Upkeep`]) and retried.
//! - **Each attempt** runs inside the kernel's panic isolation
//!   (`kizuna_kernel::handler::run`) and its kind's timeout; a panic or a
//!   timeout is a failed attempt. A failure is retried with exponential
//!   backoff and jitter (2 s doubling, at most 1 h; [`backoff`]) until its
//!   kind's `max_attempts`, then `discarded`. Each failure's error is kept
//!   (`jobs.errors`). Handlers must be **idempotent**: a job may run more
//!   than once.
//! - **Unique jobs**: at most one pending (`available` or `running`) job per
//!   (kind, unique key); enqueuing another returns `None`.
//! - **Cron** ([`Cron`]): fixed intervals aligned to the clock (every
//!   minute on the minute), cluster-safe through one row per entry. No
//!   cron-expression parser: intervals cover every use so far.
//! - **Pruned**: completed and cancelled jobs after 7 days, discarded ones
//!   after 30 ([`prune`]).
//! - **Ops** ([`ops`]): list, show (attempts and errors), retry, cancel,
//!   discard, for `kizuna jobs`.
//!
//! Pause/resume and cluster-wide concurrency limits per queue wait for
//! clustering (15.5); concurrency and rate limits are per node.
//!
//! Queries are checked against the schema at compile time (`sqlx::query!`,
//! metadata in `.sqlx/`).

mod cron;
mod kind;
mod metrics;
pub mod ops;
mod store;
mod upkeep;
mod worker;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use sqlx::PgPool;
use tokio::sync::Notify;

pub use cron::{Cron, tick};
pub use kind::{Enqueued, Kind, New, Queue};
pub use metrics::METRICS;
pub use store::{
    Claimed, LEASE, LOST, Rescued, backoff, cancel_in, claim, complete, enqueue_in, extend, fail,
    pending, prune, reschedule_in, rescue,
};
pub use upkeep::Upkeep;
pub use worker::{Failure, Handler, Handlers, Job, Worker};

/// Completed and cancelled jobs are kept this long (for `kizuna jobs ls`).
pub const KEEP_FINISHED_DAYS: i32 = 7;
/// Discarded jobs are kept this long (to look into, and retry).
pub const KEEP_DISCARDED_DAYS: i32 = 30;

/// The heartbeat: does nothing but log, every minute, so the Jobs
/// dashboard and `kizuna jobs ls` show the queue ticking.
pub const HEARTBEAT: Kind = Kind {
    name: "jobs.heartbeat",
    queue: "default",
    max_attempts: 1,
    timeout: std::time::Duration::from_secs(10),
    priority: 0,
};

/// The heartbeat's cron entry.
pub const HEARTBEAT_CRON: Cron = Cron {
    name: "jobs.heartbeat",
    every: std::time::Duration::from_secs(60),
    kind: HEARTBEAT,
};

/// The heartbeat's handler.
///
/// # Errors
/// Never.
#[allow(clippy::unused_async)] // a handler is a future
pub async fn heartbeat(job: Job) -> Result<(), Failure> {
    tracing::debug!(job = %job.id, "jobs heartbeat");
    Ok(())
}

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Another job of the same kind and key is pending (a retry).
    Duplicate,
    /// Arguments that aren't a JSON object.
    Invalid(&'static str),
    /// Postgres failed; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate => write!(f, "another job of this kind and key is pending"),
            Self::Invalid(why) => write!(f, "invalid job: {why}"),
            Self::Database(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            // 23505 unique_violation: the pending job of the same key.
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => Self::Duplicate,
            _ => Self::Database(e.to_string()),
        }
    }
}

/// The jobs of this node: enqueue outside a transaction, wake-ups, and the
/// workers and upkeep to supervise. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Jobs {
    pool: PgPool,
    node: Arc<str>,
    wakes: Arc<Mutex<HashMap<&'static str, Arc<Notify>>>>,
}

impl Jobs {
    /// `node`: this node's name, kept on the jobs it runs (`locked_by`).
    #[must_use]
    pub fn new(pool: PgPool, node: &str) -> Self {
        Self {
            pool,
            node: node.into(),
            wakes: Arc::default(),
        }
    }

    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    #[must_use]
    pub fn node(&self) -> &str {
        &self.node
    }

    /// The wake-up of `queue`'s worker on this node.
    pub(crate) fn waker(&self, queue: &'static str) -> Arc<Notify> {
        self.wakes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(queue)
            .or_default()
            .clone()
    }

    /// After the transaction that enqueued `job` committed: this node's
    /// worker for its queue looks at once (other nodes within a second).
    pub fn committed(&self, job: &Enqueued) {
        self.waker(job.queue).notify_one();
    }

    /// Enqueues `new` in a transaction of its own and wakes its worker;
    /// `None` when a job of its kind and unique key is pending.
    ///
    /// # Errors
    /// [`Error::Invalid`], [`Error::Database`].
    pub async fn enqueue(&self, new: &New) -> Result<Option<Enqueued>, Error> {
        let mut tx = self.pool.begin().await?;
        let job = enqueue_in(&mut tx, new).await?;
        tx.commit().await?;
        if let Some(job) = &job {
            self.committed(job);
        }
        Ok(job)
    }

    /// The worker for `queue`, running `handlers` (supervise it as
    /// `jobs.<queue>`).
    #[must_use]
    pub fn worker(&self, queue: Queue, handlers: Arc<Handlers>) -> Worker {
        Worker::new(self.clone(), queue, handlers)
    }

    /// The upkeep (supervise it as `jobs.upkeep`): cron, the rescue of
    /// jobs whose node stopped, the prune, the counts.
    #[must_use]
    pub fn upkeep(&self, handlers: Arc<Handlers>, cron: Vec<Cron>) -> Upkeep {
        Upkeep::new(self.clone(), handlers, cron)
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "jobs._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("jobs");
    migrator
}

/// Creates or updates the `jobs` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM jobs._sqlx_migrations WHERE success")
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
