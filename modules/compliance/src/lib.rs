//! Compliance (docs/03 §5.9), slice 14.1: data-subject requests, a
//! person's own requests about their data, starting with "export my
//! data".
//!
//! - **One export at a time per person** ([`Compliance::request_export`]):
//!   while one is queued or running, asking again finds it (a partial
//!   unique index decides, so two nodes asking at once still make one).
//! - **Its life:** received → running ([`Compliance::start_export`]) →
//!   completed with its archive ([`Compliance::export_ready`]) → expired
//!   once its download time is over and the archive is deleted
//!   ([`Compliance::expired_exports`], [`Compliance::forget_artifact`]);
//!   or failed ([`Compliance::export_failed`]). Each step only from the one
//!   before, so a repeated job changes nothing twice.
//! - **The archive** is the app's: this module keeps where it is (an
//!   object key), the person's key that sealed it, and its size; never
//!   what it holds. [`Compliance::download`] finds it for its owner only,
//!   while it hasn't expired.
//!
//! Slice 14.2 adds account erasure ([`erasure`]: asked for, a grace period
//! in which it can be undone, then carried out by the app) and the erasure
//! ledger ([`ledger`]). An erasure still not done a day after its grace
//! period (its job gave up) is counted for an alert ([`metrics`]).
//!
//! Who may ask is the app's to check; modules never call each other.
//! Queries are checked against the schema at compile time
//! (`sqlx::query!`, metadata in `.sqlx/`).

use sqlx::PgPool;
use uuid::Uuid;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Postgres failed; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Export my data (14.1): `access_export`.
    Export,
    /// Delete my account (14.2).
    Erasure,
    /// A kind this build doesn't handle (rectification, restriction).
    Other,
}

impl Kind {
    fn from_db(s: &str) -> Self {
        match s {
            "access_export" => Self::Export,
            "erasure" => Self::Erasure,
            _ => Self::Other,
        }
    }
}

/// Where a request is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Queued.
    Received,
    /// Being carried out.
    Running,
    /// Done (an export: ready to download).
    Completed,
    /// It couldn't be done.
    Failed,
    /// An export whose download time is over (its archive deleted).
    Expired,
    /// An erasure waiting out its grace period (14.2).
    GracePeriod,
    /// Undone (14.2).
    Cancelled,
    /// Another status (verifying, blocked by a hold, rejected).
    Other,
}

impl Status {
    fn from_db(s: &str) -> Self {
        match s {
            "received" => Self::Received,
            "running" => Self::Running,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "expired" => Self::Expired,
            "grace_period" => Self::GracePeriod,
            "cancelled" => Self::Cancelled,
            _ => Self::Other,
        }
    }
}

/// A stored export archive: its object, the key that sealed it, its
/// bytes (the archive's, before sealing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub object_key: String,
    pub key_id: Uuid,
    pub size: i64,
}

/// A request as stored. Times are Unix ms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: Uuid,
    pub principal: Uuid,
    pub kind: Kind,
    pub status: Status,
    pub requested_at_ms: i64,
    pub due_at_ms: i64,
    pub grace_ends_at_ms: Option<i64>,
    pub completed_at_ms: Option<i64>,
    /// An export: downloadable until then.
    pub expires_at_ms: Option<i64>,
    /// An export: its archive's bytes, once ready.
    pub size: Option<i64>,
}

/// A row read with the request columns as a [`Request`].
macro_rules! request_of {
    ($r:expr) => {{
        let r = $r;
        Request {
            id: r.id,
            principal: r.principal_id,
            kind: Kind::from_db(&r.kind),
            status: Status::from_db(&r.status),
            requested_at_ms: r.requested_at_ms,
            due_at_ms: r.due_at_ms,
            grace_ends_at_ms: r.grace_ends_at_ms,
            completed_at_ms: r.completed_at_ms,
            expires_at_ms: r.expires_at_ms,
            size: r.artifact_size,
        }
    }};
}

mod erasure;
pub mod ledger;
pub mod metrics;

pub use erasure::OVERDUE_AFTER_HOURS;
pub use ledger::{LedgerEntry, SUBJECT_HMAC_SHA256, SUBJECT_SHA256, USER_ERASURE};
pub use metrics::METRICS;

/// The compliance module. Cheap to clone.
#[derive(Clone)]
pub struct Compliance {
    pool: PgPool,
}

impl std::fmt::Debug for Compliance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compliance").finish_non_exhaustive()
    }
}

impl Compliance {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// `principal` asks for an export, due within `due_days`: a new one
    /// (`true`), or the one already queued or running (`false`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn request_export(
        &self,
        principal: Uuid,
        due_days: i32,
    ) -> Result<(Request, bool), Error> {
        let made = sqlx::query!(
            "INSERT INTO compliance.dsr_requests (id, principal_id, kind, status, due_at)
             VALUES ($1, $2, 'access_export', 'received', now() + make_interval(days => $3))
             ON CONFLICT (principal_id)
               WHERE kind = 'access_export' AND status IN ('received', 'running')
               DO NOTHING
             RETURNING id",
            Uuid::now_v7(),
            principal,
            due_days
        )
        .fetch_optional(&self.pool)
        .await?;
        let open = sqlx::query!(
            r#"SELECT id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size FROM compliance.dsr_requests
               WHERE principal_id = $1 AND kind = 'access_export'
                 AND status IN ('received', 'running')"#,
            principal
        )
        .fetch_optional(&self.pool)
        .await?;
        match (open, made) {
            (Some(r), made) => {
                let new = made.is_some_and(|m| m.id == r.id);
                Ok((request_of!(r), new))
            }
            // Finished between the two statements (a very fast job): it
            // is the newest.
            (None, _) => {
                let newest = self.requests(principal, 1).await?;
                newest
                    .into_iter()
                    .next()
                    .map(|r| (r, false))
                    .ok_or_else(|| Error::Database("an export asked for isn't there".into()))
            }
        }
    }

    /// Request `id`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn request(&self, id: Uuid) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size FROM compliance.dsr_requests WHERE id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// `principal`'s requests, newest first, at most `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn requests(&self, principal: Uuid, limit: i64) -> Result<Vec<Request>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size FROM compliance.dsr_requests
               WHERE principal_id = $1 ORDER BY id DESC LIMIT $2"#,
            principal,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| request_of!(r)).collect())
    }

    /// Export `id` starts (again, on a retry): whose it is, or `None` when
    /// it isn't an export waiting or running (done, failed, gone).
    ///
    /// # Errors
    /// The database failed.
    pub async fn start_export(&self, id: Uuid) -> Result<Option<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "UPDATE compliance.dsr_requests SET status = 'running'
             WHERE id = $1 AND kind = 'access_export' AND status IN ('received', 'running')
             RETURNING principal_id",
            id
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Export `id` is ready: `artifact`, downloadable for `days`. `None`
    /// when it wasn't running (the caller deletes the archive it made).
    ///
    /// # Errors
    /// The database failed.
    pub async fn export_ready(
        &self,
        id: Uuid,
        artifact: &Artifact,
        days: i32,
    ) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests
               SET status = 'completed', completed_at = now(),
                   artifact_key = $2, artifact_key_id = $3, artifact_size = $4,
                   expires_at = now() + make_interval(days => $5)
               WHERE id = $1 AND kind = 'access_export' AND status = 'running'
               RETURNING id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size"#,
            id,
            artifact.object_key,
            artifact.key_id,
            artifact.size,
            days
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// Export `id` couldn't be made. `None` when it wasn't waiting or
    /// running.
    ///
    /// # Errors
    /// The database failed.
    pub async fn export_failed(&self, id: Uuid) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests SET status = 'failed', completed_at = now()
               WHERE id = $1 AND kind = 'access_export' AND status IN ('received', 'running')
               RETURNING id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// Export `id`'s archive for `principal`, while it is theirs, ready
    /// and not expired.
    ///
    /// # Errors
    /// The database failed.
    pub async fn download(&self, id: Uuid, principal: Uuid) -> Result<Option<Artifact>, Error> {
        let row = sqlx::query!(
            r#"SELECT artifact_key AS "artifact_key!", artifact_key_id AS "artifact_key_id!",
                      artifact_size AS "artifact_size!"
               FROM compliance.dsr_requests
               WHERE id = $1 AND principal_id = $2 AND status = 'completed'
                 AND artifact_key IS NOT NULL AND artifact_size IS NOT NULL
                 AND expires_at > now()"#,
            id,
            principal
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Artifact {
            object_key: r.artifact_key,
            key_id: r.artifact_key_id,
            size: r.artifact_size,
        }))
    }

    /// Up to `limit` archives whose download time is over, with their
    /// requests' ids: to delete, then [`Compliance::forget_artifact`].
    ///
    /// # Errors
    /// The database failed.
    pub async fn expired_exports(&self, limit: i64) -> Result<Vec<(Uuid, Artifact)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, artifact_key AS "artifact_key!", artifact_key_id AS "artifact_key_id!",
                      COALESCE(artifact_size, 0) AS "artifact_size!"
               FROM compliance.dsr_requests
               WHERE artifact_key IS NOT NULL AND expires_at <= now()
               ORDER BY expires_at LIMIT $1"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.id,
                    Artifact {
                        object_key: r.artifact_key,
                        key_id: r.artifact_key_id,
                        size: r.artifact_size,
                    },
                )
            })
            .collect())
    }

    /// Request `id`'s archive is deleted: a completed export becomes
    /// expired. `None` when it had none.
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_artifact(&self, id: Uuid) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests
               SET artifact_key = NULL, artifact_key_id = NULL,
                   status = CASE WHEN status = 'completed' THEN 'expired' ELSE status END
               WHERE id = $1 AND artifact_key IS NOT NULL
               RETURNING id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "compliance._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("compliance");
    migrator
}

/// Creates or updates the `compliance` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM compliance._sqlx_migrations WHERE success")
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
