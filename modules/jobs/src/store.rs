//! The queue in Postgres: enqueue in the caller's transaction, claim,
//! finish, rescue, prune.

use std::time::Duration;

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::kind::{Enqueued, New, When};
use crate::{Error, KEEP_DISCARDED_DAYS, KEEP_FINISHED_DAYS};

/// How long a claimed job is held before it counts as lost; its worker
/// extends it every third of that while the job runs.
pub const LEASE: Duration = Duration::from_secs(30);

/// The first retry's wait, and the longest.
const BACKOFF_FIRST: Duration = Duration::from_secs(2);
const BACKOFF_MAX: Duration = Duration::from_secs(60 * 60);

/// An error kept with an attempt is cut to this many characters.
const ERROR_MAX_CHARS: usize = 2_000;

/// How long to wait before retrying after failed attempt number `attempt`
/// (1 is the first): 2 s, 4 s, 8 s … at most 1 h, with ±25 % jitter from
/// `unit` (0..1).
#[must_use]
pub fn backoff(attempt: i32, unit: f64) -> Duration {
    let doublings = u32::try_from(attempt.saturating_sub(1))
        .unwrap_or(0)
        .min(20);
    BACKOFF_FIRST
        .saturating_mul(1 << doublings)
        .min(BACKOFF_MAX)
        .mul_f64(0.75 + 0.5 * unit.clamp(0.0, 1.0))
        .min(BACKOFF_MAX)
}

fn cut(error: &str) -> String {
    error.chars().take(ERROR_MAX_CHARS).collect()
}

/// Enqueues `new` in the caller's transaction (`conn`): it exists only if
/// that commits (then call [`crate::Jobs::committed`]). `None` when a job
/// of its kind with its unique key is pending already.
///
/// # Errors
/// [`Error::Invalid`] for arguments that aren't a JSON object;
/// [`Error::Database`].
pub async fn enqueue_in(conn: &mut PgConnection, new: &New) -> Result<Option<Enqueued>, Error> {
    if !new.args.trim_start().starts_with('{') {
        return Err(Error::Invalid("job arguments must be a JSON object"));
    }
    let (at_ms, delay_secs) = match new.when {
        When::Now => (None, 0.0),
        When::After(delay) => (None, delay.as_secs_f64()),
        When::At(ms) => (Some(ms), 0.0),
    };
    let id = Uuid::now_v7();
    let run_at_ms = sqlx::query_scalar!(
        r#"INSERT INTO jobs.jobs (id, queue, kind, args, priority, run_at, max_attempts, unique_key)
           VALUES ($1, $2, $3, $4::text::jsonb, $5,
                   CASE WHEN $6::int8 IS NULL THEN now() + make_interval(secs => $7::float8)
                        ELSE to_timestamp($6 / 1000.0) END,
                   $8, $9)
           ON CONFLICT (kind, unique_key)
             WHERE unique_key IS NOT NULL AND state IN ('available', 'running')
             DO NOTHING
           RETURNING (extract(epoch FROM run_at) * 1000)::int8 AS "run_at_ms!""#,
        id,
        new.kind.queue,
        new.kind.name,
        new.args,
        new.priority,
        at_ms,
        delay_secs,
        new.kind.max_attempts,
        new.unique_key
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| Error::Database(e.to_string()))?;
    Ok(run_at_ms.map(|run_at_ms| Enqueued {
        id,
        queue: new.kind.queue,
        run_at_ms,
    }))
}

/// Cancels the pending job of `kind` with `unique_key`, in the caller's
/// transaction; whether there was one. A running one finishes its attempt
/// but is not retried.
///
/// # Errors
/// [`Error::Database`].
pub async fn cancel_in(
    conn: &mut PgConnection,
    kind: &str,
    unique_key: &str,
) -> Result<bool, Error> {
    let n = sqlx::query!(
        "UPDATE jobs.jobs
         SET state = 'cancelled', finished_at = now(), locked_until = NULL, locked_by = NULL
         WHERE kind = $1 AND unique_key = $2 AND state IN ('available', 'running')",
        kind,
        unique_key
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    Ok(n > 0)
}

/// Moves the waiting job of `kind` with `unique_key` to `epoch_ms`, in the
/// caller's transaction; whether one was waiting (a running one isn't
/// moved).
///
/// # Errors
/// [`Error::Database`].
pub async fn reschedule_in(
    conn: &mut PgConnection,
    kind: &str,
    unique_key: &str,
    epoch_ms: i64,
) -> Result<bool, Error> {
    let n = sqlx::query!(
        "UPDATE jobs.jobs SET run_at = to_timestamp($3::int8 / 1000.0)
         WHERE kind = $1 AND unique_key = $2 AND state = 'available'",
        kind,
        unique_key,
        epoch_ms
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    Ok(n > 0)
}

/// Which of `ids` are still pending (`available` or `running`): the rest
/// finished, were cancelled or discarded, or are gone. For a caller that
/// keeps a job's id with its own row, to find rows whose job gave up.
///
/// # Errors
/// [`Error::Database`].
pub async fn pending(pool: &PgPool, ids: &[Uuid]) -> Result<Vec<Uuid>, Error> {
    let rows = sqlx::query_scalar!(
        "SELECT id FROM jobs.jobs WHERE id = ANY($1) AND state IN ('available', 'running')",
        ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// A job a worker claimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub id: Uuid,
    pub kind: String,
    /// Its arguments (a JSON object).
    pub args: String,
    /// This attempt's number (1 is the first).
    pub attempt: i32,
    pub max_attempts: i32,
    /// How long it waited past its due time (ms).
    pub lag_ms: i64,
}

/// Claims up to `limit` of `queue`'s due jobs for `node`: by priority, then
/// due time, then age, skipping rows another worker holds. Each is running
/// under a [`LEASE`].
///
/// # Errors
/// [`Error::Database`].
pub async fn claim(
    pool: &PgPool,
    queue: &str,
    limit: i64,
    node: &str,
) -> Result<Vec<Claimed>, Error> {
    let mut claimed = sqlx::query_as!(
        Claimed,
        r#"WITH next AS (
             SELECT id FROM jobs.jobs
             WHERE state = 'available' AND queue = $1 AND run_at <= now()
             ORDER BY priority, run_at, id
             LIMIT $2
             FOR UPDATE SKIP LOCKED)
           UPDATE jobs.jobs j
           SET state = 'running', attempt = j.attempt + 1, attempted_at = now(),
               locked_until = now() + make_interval(secs => $3::float8), locked_by = $4
           FROM next WHERE j.id = next.id
           RETURNING j.id, j.kind, j.args::text AS "args!", j.attempt, j.max_attempts,
                     (extract(epoch FROM now() - j.run_at) * 1000)::int8 AS "lag_ms!""#,
        queue,
        limit,
        LEASE.as_secs_f64(),
        node
    )
    .fetch_all(pool)
    .await?;
    // UUIDv7: in the order they were enqueued.
    claimed.sort_by_key(|c| c.id);
    Ok(claimed)
}

/// Extends the leases of `node`'s running jobs `ids`; how many it holds.
///
/// # Errors
/// [`Error::Database`].
pub async fn extend(pool: &PgPool, ids: &[Uuid], node: &str) -> Result<u64, Error> {
    Ok(sqlx::query!(
        "UPDATE jobs.jobs SET locked_until = now() + make_interval(secs => $3::float8)
         WHERE id = ANY($1) AND state = 'running' AND locked_by = $2",
        ids,
        node,
        LEASE.as_secs_f64()
    )
    .execute(pool)
    .await?
    .rows_affected())
}

/// Attempt `attempt` of job `id` succeeded; false if the job was no longer
/// running it (cancelled, or rescued and claimed again).
///
/// # Errors
/// [`Error::Database`].
pub async fn complete(pool: &PgPool, id: Uuid, attempt: i32) -> Result<bool, Error> {
    let n = sqlx::query!(
        "UPDATE jobs.jobs
         SET state = 'completed', finished_at = now(), locked_until = NULL, locked_by = NULL
         WHERE id = $1 AND attempt = $2 AND state = 'running'",
        id,
        attempt
    )
    .execute(pool)
    .await?
    .rows_affected();
    Ok(n > 0)
}

/// Attempt `attempt` of job `id` failed with `error`: it is retried after
/// `retry_in`, or discarded when it was its last attempt or `discard` says
/// so. Its state after (`available` or `discarded`); `None` if the job was
/// no longer running it.
///
/// # Errors
/// [`Error::Database`].
pub async fn fail(
    pool: &PgPool,
    id: Uuid,
    attempt: i32,
    error: &str,
    retry_in: Duration,
    discard: bool,
) -> Result<Option<String>, Error> {
    let error = cut(error);
    Ok(sqlx::query_scalar!(
        r#"WITH failed AS (
             UPDATE jobs.jobs SET
               state = CASE WHEN $5 OR attempt >= max_attempts THEN 'discarded' ELSE 'available' END,
               run_at = CASE WHEN $5 OR attempt >= max_attempts THEN run_at
                             ELSE now() + make_interval(secs => $4::float8) END,
               finished_at = CASE WHEN $5 OR attempt >= max_attempts THEN now() END,
               last_error = $3, locked_until = NULL, locked_by = NULL
             WHERE id = $1 AND attempt = $2 AND state = 'running'
             RETURNING id, attempt, state),
           logged AS (
             INSERT INTO jobs.errors (job_id, attempt, error)
             SELECT id, attempt, $3 FROM failed
             ON CONFLICT DO NOTHING)
           SELECT state AS "state!" FROM failed"#,
        id,
        attempt,
        error,
        retry_in.as_secs_f64(),
        discard
    )
    .fetch_optional(pool)
    .await?)
}

/// A running job whose lease ran out, put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rescued {
    pub queue: String,
    pub kind: String,
    /// It had no attempts left.
    pub discarded: bool,
}

/// What a rescued attempt's error says.
pub const LOST: &str = "lost: its lease ran out (the node stopped mid-job?)";

/// Puts up to `limit` running jobs whose lease ran out (their node stopped
/// or hung) back to `available`, or `discarded` when out of attempts, with
/// a [`LOST`] error on the attempt.
///
/// # Errors
/// [`Error::Database`].
pub async fn rescue(pool: &PgPool, limit: i64) -> Result<Vec<Rescued>, Error> {
    Ok(sqlx::query_as!(
        Rescued,
        r#"WITH lost AS (
             SELECT id FROM jobs.jobs
             WHERE state = 'running' AND locked_until < now()
             ORDER BY locked_until
             LIMIT $1
             FOR UPDATE SKIP LOCKED),
           moved AS (
             UPDATE jobs.jobs j SET
               state = CASE WHEN j.attempt >= j.max_attempts THEN 'discarded' ELSE 'available' END,
               run_at = now(),
               finished_at = CASE WHEN j.attempt >= j.max_attempts THEN now() END,
               last_error = $2, locked_until = NULL, locked_by = NULL
             FROM lost WHERE j.id = lost.id
             RETURNING j.id, j.attempt, j.queue, j.kind, j.state),
           logged AS (
             INSERT INTO jobs.errors (job_id, attempt, error)
             SELECT id, attempt, $2 FROM moved
             ON CONFLICT DO NOTHING)
           SELECT queue AS "queue!", kind AS "kind!", state = 'discarded' AS "discarded!"
           FROM moved"#,
        limit,
        LOST
    )
    .fetch_all(pool)
    .await?)
}

/// Deletes up to `batch` finished jobs past their keep (completed and
/// cancelled after [`KEEP_FINISHED_DAYS`], discarded after
/// [`KEEP_DISCARDED_DAYS`]), oldest first, with their errors; how many.
///
/// # Errors
/// [`Error::Database`].
pub async fn prune(pool: &PgPool, batch: i64) -> Result<u64, Error> {
    Ok(sqlx::query!(
        "DELETE FROM jobs.jobs j
         USING (SELECT id FROM jobs.jobs
                WHERE state IN ('completed', 'discarded', 'cancelled')
                  AND finished_at < now() - make_interval(days => $1)
                  AND (state <> 'discarded' OR finished_at < now() - make_interval(days => $2))
                ORDER BY finished_at
                LIMIT $3
                FOR UPDATE SKIP LOCKED) old
         WHERE j.id = old.id",
        KEEP_FINISHED_DAYS,
        KEEP_DISCARDED_DAYS,
        batch
    )
    .execute(pool)
    .await?
    .rows_affected())
}

/// Jobs by queue and state, for the gauge.
///
/// # Errors
/// [`Error::Database`].
pub(crate) async fn counts(pool: &PgPool) -> Result<Vec<(String, String, i64)>, Error> {
    Ok(sqlx::query!(
        r#"SELECT queue, state, count(*) AS "n!" FROM jobs.jobs GROUP BY queue, state"#
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| (r.queue, r.state, r.n))
    .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_from_two_seconds_to_an_hour_with_jitter() {
        assert_eq!(backoff(1, 0.5), Duration::from_secs(2));
        assert_eq!(backoff(2, 0.5), Duration::from_secs(4));
        assert_eq!(backoff(5, 0.5), Duration::from_secs(32));
        assert_eq!(backoff(1, 0.0), Duration::from_millis(1_500));
        assert_eq!(backoff(1, 1.0), Duration::from_millis(2_500));
        assert_eq!(backoff(12, 0.5), BACKOFF_MAX);
        assert_eq!(backoff(12, 1.0), BACKOFF_MAX);
        assert_eq!(backoff(i32::MAX, 0.5), BACKOFF_MAX);
        assert_eq!(backoff(0, 0.5), Duration::from_secs(2));
    }

    #[test]
    fn a_long_error_is_cut_on_a_character_boundary() {
        let long = "é".repeat(ERROR_MAX_CHARS + 10);
        assert_eq!(cut(&long).chars().count(), ERROR_MAX_CHARS);
        assert_eq!(cut("short"), "short");
    }
}
