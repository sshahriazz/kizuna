//! Recurring jobs: fixed intervals aligned to the clock. Every node's
//! upkeep tries each due entry; moving its row's `next_at` on decides which
//! one enqueues it, in the same transaction, so a tick is enqueued once.
//! The job is unique by the entry's name, so ticks don't pile up while no
//! worker runs them.

use std::time::Duration;

use crate::kind::{Kind, New};
use crate::{Error, Jobs, enqueue_in};

/// A recurring job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cron {
    /// Its row in `jobs.cron`, and its jobs' unique key.
    pub name: &'static str,
    /// How often; due at each whole multiple of it since the epoch (every
    /// minute: on the minute).
    pub every: Duration,
    /// The job it enqueues (no arguments).
    pub kind: Kind,
}

/// Enqueues each entry of `cron` that is due and moves it on, then says
/// how long until the next one is due (at most a minute).
///
/// # Errors
/// [`Error::Database`].
pub async fn tick(jobs: &Jobs, cron: &[Cron]) -> Result<Duration, Error> {
    if cron.is_empty() {
        return Ok(Duration::from_secs(60));
    }
    for entry in cron {
        let every = entry.every.as_secs_f64().max(1.0);
        let mut tx = jobs.pool().begin().await?;
        // A new entry is first due at its next aligned time.
        sqlx::query!(
            "INSERT INTO jobs.cron (name, next_at)
             VALUES ($1, to_timestamp((floor(extract(epoch FROM now())::float8 / $2::float8) + 1) * $2::float8))
             ON CONFLICT (name) DO NOTHING",
            entry.name,
            every
        )
        .execute(&mut *tx)
        .await?;
        let due = sqlx::query_scalar!(
            "UPDATE jobs.cron
             SET next_at = to_timestamp((floor(extract(epoch FROM now())::float8 / $2::float8) + 1) * $2::float8)
             WHERE name = $1 AND next_at <= now()
             RETURNING name",
            entry.name,
            every
        )
        .fetch_optional(&mut *tx)
        .await?;
        let enqueued = if due.is_some() {
            enqueue_in(&mut tx, &New::of(entry.kind).unique(entry.name)).await?
        } else {
            None
        };
        tx.commit().await?;
        if let Some(job) = &enqueued {
            jobs.committed(job);
        }
    }
    let names: Vec<String> = cron.iter().map(|c| c.name.to_owned()).collect();
    let next_ms = sqlx::query_scalar!(
        r#"SELECT (extract(epoch FROM min(next_at) - now()) * 1000)::int8 AS "ms"
           FROM jobs.cron WHERE name = ANY($1)"#,
        &names
    )
    .fetch_one(jobs.pool())
    .await?;
    let next = u64::try_from(next_ms.unwrap_or(0).max(0)).unwrap_or(0);
    Ok(Duration::from_millis(next).min(Duration::from_secs(60)))
}
