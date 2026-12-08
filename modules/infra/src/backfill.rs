//! What JetStream consumers have applied, and resumable backfills (follow-up
//! of 12.2; docs/03 §5.12 and §9.5).
//!
//! - **Watermarks** ([`Watermarks`]): the time of the newest event a
//!   JetStream consumer has applied, only ever raised. A catch-up from
//!   Postgres starts there (less a margin).
//! - **Backfills** ([`Backfills`]): one row per named walk, run as a chain
//!   of durable jobs. A **pass** is one run from the start; each job of it
//!   is a **step**. Starting a pass replaces a finished one (or, forced, a
//!   running one); a step saves where it is after each page
//!   ([`Backfills::save`]) and hands over to the next step in the
//!   transaction that enqueues its job ([`Backfills::next_step_in`]), so a
//!   step retried after it handed over finds the row moved on and does
//!   nothing: one chain, however steps fail and repeat. The state is the
//!   walker's own JSON (cursors and bounds; ids and times, never content).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::Error;

/// The JetStream consumers' watermarks.
#[derive(Clone)]
pub struct Watermarks {
    pool: PgPool,
}

impl Watermarks {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// `consumer`'s watermark (ms since the epoch); `None`: it has applied
    /// nothing yet.
    ///
    /// # Errors
    /// The database failed.
    pub async fn get(&self, consumer: &str) -> Result<Option<i64>, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT (extract(epoch FROM watermark_at) * 1000)::int8 AS "ms!"
               FROM infra.watermarks WHERE consumer = $1"#,
            consumer
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Raises `consumer`'s watermark to `at_ms` (never lowers it).
    ///
    /// # Errors
    /// The database failed.
    pub async fn raise(&self, consumer: &str, at_ms: i64) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO infra.watermarks AS w (consumer, watermark_at)
             VALUES ($1, to_timestamp($2::int8 / 1000.0))
             ON CONFLICT (consumer) DO UPDATE
               SET watermark_at = EXCLUDED.watermark_at, updated_at = now()
               WHERE w.watermark_at < EXCLUDED.watermark_at",
            consumer,
            at_ms
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// A backfill as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backfill {
    pub name: String,
    pub pass: Uuid,
    /// The step whose job may run now.
    pub step: i32,
    /// The walker's state (JSON text).
    pub state: String,
    /// Items handled so far in this pass.
    pub done: i64,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
    pub finished_at_ms: Option<i64>,
}

/// The backfills' rows.
#[derive(Clone)]
pub struct Backfills {
    pool: PgPool,
}

impl Backfills {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// In the caller's transaction (`conn`, which enqueues step 0's job):
    /// starts pass `pass` of `name` at `state`, unless a pass is under way
    /// and `force` isn't set. Whether it started.
    ///
    /// # Errors
    /// The database failed (or `state` isn't a JSON object).
    pub async fn begin_in(
        conn: &mut PgConnection,
        name: &str,
        pass: Uuid,
        state: &str,
        force: bool,
    ) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"INSERT INTO infra.backfills AS b (name, pass, state)
               VALUES ($1, $2, $3::text::jsonb)
               ON CONFLICT (name) DO UPDATE
                 SET pass = EXCLUDED.pass, step = 0, state = EXCLUDED.state, done = 0,
                     started_at = now(), updated_at = now(), finished_at = NULL
                 WHERE b.finished_at IS NOT NULL OR $4
               RETURNING true AS "began!""#,
            name,
            pass,
            state,
            force
        )
        .fetch_optional(conn)
        .await?
        .is_some())
    }

    /// `name`'s backfill, if it ever ran.
    ///
    /// # Errors
    /// The database failed.
    pub async fn get(&self, name: &str) -> Result<Option<Backfill>, Error> {
        let row = sqlx::query!(
            r#"SELECT name, pass, step, state::text AS "state!", done,
                      (extract(epoch FROM started_at) * 1000)::int8 AS "started_ms!",
                      (extract(epoch FROM updated_at) * 1000)::int8 AS "updated_ms!",
                      (extract(epoch FROM finished_at) * 1000)::int8 AS finished_ms
               FROM infra.backfills WHERE name = $1"#,
            name
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Backfill {
            name: r.name,
            pass: r.pass,
            step: r.step,
            state: r.state,
            done: r.done,
            started_at_ms: r.started_ms,
            updated_at_ms: r.updated_ms,
            finished_at_ms: r.finished_ms,
        }))
    }

    /// Saves `state` for step `step` of pass `pass` (and counts `handled`
    /// more items); `false`: the backfill moved on (another pass or step),
    /// stop.
    ///
    /// # Errors
    /// The database failed.
    pub async fn save(
        &self,
        name: &str,
        (pass, step): (Uuid, i32),
        state: &str,
        handled: i64,
    ) -> Result<bool, Error> {
        Ok(sqlx::query!(
            "UPDATE infra.backfills
             SET state = $4::text::jsonb, done = done + $5, updated_at = now()
             WHERE name = $1 AND pass = $2 AND step = $3 AND finished_at IS NULL",
            name,
            pass,
            step,
            state,
            handled
        )
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// In the transaction that enqueues the next step's job (`conn`): hands
    /// pass `pass` over from `step` to `step + 1`; `false`: it had moved on
    /// already (don't enqueue).
    ///
    /// # Errors
    /// The database failed.
    pub async fn next_step_in(
        conn: &mut PgConnection,
        name: &str,
        (pass, step): (Uuid, i32),
    ) -> Result<bool, Error> {
        Ok(sqlx::query!(
            "UPDATE infra.backfills SET step = step + 1, updated_at = now()
             WHERE name = $1 AND pass = $2 AND step = $3 AND finished_at IS NULL",
            name,
            pass,
            step
        )
        .execute(conn)
        .await?
        .rows_affected()
            == 1)
    }

    /// Marks pass `pass` finished at step `step`; `false`: it had moved on.
    ///
    /// # Errors
    /// The database failed.
    pub async fn finish(&self, name: &str, (pass, step): (Uuid, i32)) -> Result<bool, Error> {
        Ok(sqlx::query!(
            "UPDATE infra.backfills SET finished_at = now(), updated_at = now()
             WHERE name = $1 AND pass = $2 AND step = $3 AND finished_at IS NULL",
            name,
            pass,
            step
        )
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }
}
