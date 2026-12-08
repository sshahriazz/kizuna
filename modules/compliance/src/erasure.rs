//! Account erasure requests (slice 14.2; docs/02 §9.53): asked for,
//! waiting out a grace period in which it can be undone, then carried out
//! by the app's job.
//!
//! - **One at a time per person** ([`Compliance::request_erasure_in`]): a
//!   partial unique index; asking again finds the open one.
//! - **Its life:** grace_period → cancelled ([`Compliance::cancel_erasure_in`],
//!   only before it runs) or → running ([`Compliance::start_erasure`], only
//!   once the grace period is over) → completed with the hash of its
//!   evidence ([`Compliance::erasure_done`]).
//! - The `_in` steps run in the caller's transaction, so the job that
//!   carries it out is queued or cancelled with it.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Artifact, Compliance, Error, Kind, Request, Status};

/// An erasure not done this many hours after its grace period ended is
/// overdue: its job (20 attempts, backed off up to an hour each) has given
/// up well before then.
pub const OVERDUE_AFTER_HOURS: i32 = 24;

impl Compliance {
    /// In the caller's transaction: `principal` asks to be erased once
    /// `grace_days` have passed (due within `due_days`): a new request
    /// (`true`), or the one already waiting or running (`false`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn request_erasure_in(
        conn: &mut PgConnection,
        principal: Uuid,
        grace_days: i32,
        due_days: i32,
    ) -> Result<(Request, bool), Error> {
        let made = sqlx::query_scalar!(
            "INSERT INTO compliance.dsr_requests
               (id, principal_id, kind, status, due_at, grace_ends_at)
             VALUES ($1, $2, 'erasure', 'grace_period',
                     now() + make_interval(days => $4), now() + make_interval(days => $3))
             ON CONFLICT (principal_id)
               WHERE kind = 'erasure' AND status IN ('grace_period', 'running')
               DO NOTHING
             RETURNING id",
            Uuid::now_v7(),
            principal,
            grace_days,
            due_days
        )
        .fetch_optional(&mut *conn)
        .await?;
        let open = sqlx::query!(
            r#"SELECT id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size FROM compliance.dsr_requests
               WHERE principal_id = $1 AND kind = 'erasure'
                 AND status IN ('grace_period', 'running')"#,
            principal
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| Error::Database("an erasure asked for isn't there".into()))?;
        let new = made == Some(open.id);
        Ok((request_of!(open), new))
    }

    /// In the caller's transaction: `principal`'s erasure waiting out its
    /// grace period is undone. `None` when none is waiting.
    ///
    /// # Errors
    /// The database failed.
    pub async fn cancel_erasure_in(
        conn: &mut PgConnection,
        principal: Uuid,
    ) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests SET status = 'cancelled', completed_at = now()
               WHERE principal_id = $1 AND kind = 'erasure' AND status = 'grace_period'
               RETURNING id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size"#,
            principal
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// `principal`'s newest erasure request, if any.
    ///
    /// # Errors
    /// The database failed.
    pub async fn latest_erasure(&self, principal: Uuid) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size FROM compliance.dsr_requests
               WHERE principal_id = $1 AND kind = 'erasure'
               ORDER BY id DESC LIMIT 1"#,
            principal
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// Erasure `id` starts (again, on a retry): whose it is, or `None`
    /// when it isn't due (still in its grace period), was undone, is done
    /// or isn't an erasure.
    ///
    /// # Errors
    /// The database failed.
    pub async fn start_erasure(&self, id: Uuid) -> Result<Option<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "UPDATE compliance.dsr_requests SET status = 'running'
             WHERE id = $1 AND kind = 'erasure'
               AND (status = 'running' OR (status = 'grace_period' AND grace_ends_at <= now()))
             RETURNING principal_id",
            id
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// How many erasures are overdue: waiting or running more than
    /// [`OVERDUE_AFTER_HOURS`] after their grace period ended (an operator
    /// retries the job, `kizuna jobs retry`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn overdue_erasures(&self) -> Result<u64, Error> {
        let n = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM compliance.dsr_requests
               WHERE kind = 'erasure' AND status IN ('grace_period', 'running')
                 AND grace_ends_at < now() - make_interval(hours => $1)"#,
            OVERDUE_AFTER_HOURS
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(u64::try_from(n).unwrap_or(0))
    }

    /// Erasure `id` is carried out; `evidence` is the SHA-256 of what was
    /// done (in the audit log). `None` when it wasn't running.
    ///
    /// # Errors
    /// The database failed.
    pub async fn erasure_done(&self, id: Uuid, evidence: &[u8]) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests
               SET status = 'completed', completed_at = now(), evidence_hash = $2
               WHERE id = $1 AND kind = 'erasure' AND status = 'running'
               RETURNING id, principal_id, kind, status,
                 (extract(epoch FROM requested_at) * 1000)::bigint AS "requested_at_ms!",
                 (extract(epoch FROM due_at) * 1000)::bigint AS "due_at_ms!",
                 (extract(epoch FROM grace_ends_at) * 1000)::bigint AS grace_ends_at_ms,
                 (extract(epoch FROM completed_at) * 1000)::bigint AS completed_at_ms,
                 (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms,
                 artifact_size"#,
            id,
            evidence
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| request_of!(r)))
    }

    /// Erasure `id` is stopped as it runs (its person owns a workspace
    /// others are in; follow-up of 14.2): failed, nothing done. `None`
    /// when it wasn't running.
    ///
    /// # Errors
    /// The database failed.
    pub async fn erasure_refused(&self, id: Uuid) -> Result<Option<Request>, Error> {
        let row = sqlx::query!(
            r#"UPDATE compliance.dsr_requests SET status = 'failed', completed_at = now()
               WHERE id = $1 AND kind = 'erasure' AND status = 'running'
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

    /// The stored export archives of `principal` (any status), with their
    /// requests' ids: to delete when they are erased, then
    /// [`Compliance::forget_artifact`].
    ///
    /// # Errors
    /// The database failed.
    pub async fn archives_of(&self, principal: Uuid) -> Result<Vec<(Uuid, Artifact)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, artifact_key AS "artifact_key!", artifact_key_id AS "artifact_key_id!",
                      COALESCE(artifact_size, 0) AS "artifact_size!"
               FROM compliance.dsr_requests
               WHERE principal_id = $1 AND artifact_key IS NOT NULL"#,
            principal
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
}
