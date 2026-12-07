//! What `kizuna jobs` reads and does: the jobs and their counts, one job
//! with its attempts' errors, and retry, cancel, discard. Times are UTC,
//! as Postgres formats them (`YYYY-MM-DD HH:MM:SS`).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::Error;

/// One job, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub id: Uuid,
    pub queue: String,
    pub kind: String,
    pub state: String,
    pub attempt: i32,
    pub max_attempts: i32,
    /// When it is (or was) due.
    pub run_at: String,
    /// When it last changed: finished, else last attempted, else enqueued.
    pub at: String,
    pub last_error: Option<String>,
}

/// One job in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub summary: Summary,
    pub args: String,
    pub priority: i16,
    pub unique_key: Option<String>,
    pub locked_by: Option<String>,
    pub locked_until: Option<String>,
    pub inserted_at: String,
    /// Each failed attempt: (attempt, when, error).
    pub errors: Vec<(i32, String, String)>,
}

/// Which jobs to list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub state: Option<String>,
    pub queue: Option<String>,
    pub kind: Option<String>,
}

/// The newest `limit` jobs matching `filter`, newest first.
///
/// # Errors
/// [`Error::Database`].
pub async fn list(pool: &PgPool, filter: &Filter, limit: i64) -> Result<Vec<Summary>, Error> {
    Ok(sqlx::query_as!(
        Summary,
        r#"SELECT id, queue, kind, state, attempt, max_attempts,
                  to_char(run_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS "run_at!",
                  to_char(COALESCE(finished_at, attempted_at, inserted_at) AT TIME ZONE 'UTC',
                          'YYYY-MM-DD HH24:MI:SS') AS "at!",
                  last_error
           FROM jobs.jobs
           WHERE ($1::text IS NULL OR state = $1)
             AND ($2::text IS NULL OR queue = $2)
             AND ($3::text IS NULL OR kind = $3)
           ORDER BY id DESC
           LIMIT $4"#,
        filter.state,
        filter.queue,
        filter.kind,
        limit
    )
    .fetch_all(pool)
    .await?)
}

/// How many jobs each queue has in each state: (queue, state, count).
///
/// # Errors
/// [`Error::Database`].
pub async fn counts(pool: &PgPool) -> Result<Vec<(String, String, i64)>, Error> {
    let mut rows = crate::store::counts(pool).await?;
    rows.sort();
    Ok(rows)
}

/// Job `id` with its attempts' errors; `None` if there is no such job.
///
/// # Errors
/// [`Error::Database`].
pub async fn show(pool: &PgPool, id: Uuid) -> Result<Option<Detail>, Error> {
    let Some(row) = sqlx::query!(
        r#"SELECT id, queue, kind, state, attempt, max_attempts, args::text AS "args!",
                  priority, unique_key, locked_by, last_error,
                  to_char(run_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS "run_at!",
                  to_char(COALESCE(finished_at, attempted_at, inserted_at) AT TIME ZONE 'UTC',
                          'YYYY-MM-DD HH24:MI:SS') AS "at!",
                  to_char(locked_until AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS locked_until,
                  to_char(inserted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS "inserted_at!"
           FROM jobs.jobs WHERE id = $1"#,
        id
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let errors = sqlx::query!(
        r#"SELECT attempt, to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS "at!", error
           FROM jobs.errors WHERE job_id = $1 ORDER BY attempt"#,
        id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|e| (e.attempt, e.at, e.error))
    .collect();
    Ok(Some(Detail {
        summary: Summary {
            id: row.id,
            queue: row.queue,
            kind: row.kind,
            state: row.state,
            attempt: row.attempt,
            max_attempts: row.max_attempts,
            run_at: row.run_at,
            at: row.at,
            last_error: row.last_error,
        },
        args: row.args,
        priority: row.priority,
        unique_key: row.unique_key,
        locked_by: row.locked_by,
        locked_until: row.locked_until,
        inserted_at: row.inserted_at,
        errors,
    }))
}

/// In the caller's transaction (`conn`, with its audit entry): runs job
/// `id` again now (any state but running), with at least one more
/// attempt; its kind, or `None` if there is no such job or it is running.
///
/// # Errors
/// [`Error::Duplicate`] when another job of its kind and key is pending;
/// [`Error::Database`].
pub async fn retry(conn: &mut PgConnection, id: Uuid) -> Result<Option<String>, Error> {
    Ok(sqlx::query_scalar!(
        "UPDATE jobs.jobs
         SET state = 'available', run_at = now(), finished_at = NULL,
             max_attempts = GREATEST(max_attempts, attempt + 1)
         WHERE id = $1 AND state <> 'running'
         RETURNING kind",
        id
    )
    .fetch_optional(&mut *conn)
    .await?)
}

/// In the caller's transaction (`conn`, with its audit entry): ends job
/// `id` as `cancelled` (someone decided it shouldn't run) or
/// `discarded` (given up), if it is waiting or running; a running attempt
/// finishes but isn't retried. Its kind, or `None` if there is no such
/// job or it had finished.
///
/// # Errors
/// [`Error::Database`].
pub async fn end(
    conn: &mut PgConnection,
    id: Uuid,
    discard: bool,
) -> Result<Option<String>, Error> {
    let state = if discard { "discarded" } else { "cancelled" };
    Ok(sqlx::query_scalar!(
        "UPDATE jobs.jobs
         SET state = $2, finished_at = now(), locked_until = NULL, locked_by = NULL
         WHERE id = $1 AND state IN ('available', 'running')
         RETURNING kind",
        id,
        state
    )
    .fetch_optional(&mut *conn)
    .await?)
}
