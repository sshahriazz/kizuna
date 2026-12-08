//! Filling the message index from Postgres (follow-up of 12.2; docs/03
//! §5.8 and §9.5): what came before the indexer, and what the stream
//! dropped.
//!
//! - **The catch-up** (`search.catch_up`): the messages the event log
//!   (`messaging.channel_events`, kept 7 days) says changed in a time range
//!   are indexed again as they are now, each at the seq of its latest
//!   change seen. Started by the watch (`crate::search::watch`) when
//!   events the indexer never applied may have left the stream, from its
//!   watermark less [`MARGIN_MS`].
//! - **The reindex** (`search.reindex`, `kizuna search reindex`): every
//!   message, in `(channel_id, seq)` keyset pages, each at its channel's
//!   `last_seq` read in the same snapshot, so it never overwrites a newer
//!   change (the index keeps the higher version) and a newer change always
//!   overwrites it.
//! - **Resumable and one at a time:** each is a backfill (`infra.backfills`)
//!   run as a chain of durable jobs on the `maintenance` queue (one at a
//!   time per node): a step works for [`STEP`], saving its place after each
//!   page, then hands over to the next step's job in the transaction that
//!   enqueues it. A step that fails is retried from the saved place; a
//!   stale one (another pass, or handed over already) does nothing.
//! - **Gentle on the box** (1 vCPU): at most `rate` messages a second, and
//!   after each page a rest at least as long as the page took, so a
//!   backfill uses at most half of a core and live traffic comes first.

use std::time::{Duration, Instant};

use kizuna_module_infra::Backfills;
use kizuna_module_jobs::{Kind, New, enqueue_in};
use kizuna_module_messaging::scan::LogCursor;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use super::Workspaces;
use crate::search::MessageIndex;

/// The reindex's backfill and job kind.
pub const REINDEX: &str = "search.reindex";
/// The catch-up's backfill and job kind.
pub const CATCH_UP: &str = "search.catch_up";

/// One step of the reindex: args `{"pass": id, "step": n}`.
pub const SEARCH_REINDEX: Kind = Kind {
    name: REINDEX,
    queue: "maintenance",
    max_attempts: 10,
    timeout: Duration::from_secs(120),
    priority: 5,
};

/// One step of the catch-up: args `{"pass": id, "step": n}`.
pub const SEARCH_CATCH_UP: Kind = Kind {
    name: CATCH_UP,
    queue: "maintenance",
    max_attempts: 10,
    timeout: Duration::from_secs(120),
    priority: 4,
};

/// How long one step works before it hands over.
pub const STEP: Duration = Duration::from_secs(20);
/// Messages (or event log rows) read per page.
pub const PAGE: i64 = 200;
/// Messages a second at most, unless asked otherwise.
pub const PER_SECOND: u32 = 100;
/// How far before the watermark a catch-up starts: events are applied
/// about in order, not exactly, and the relay may lag.
pub const MARGIN_MS: i64 = 10 * 60 * 1000;

/// A UUID as its text in a backfill's state (`uuid` here has no serde).
mod as_text {
    use serde::{Deserialize as _, Deserializer, Serializer};
    use uuid::Uuid;

    pub fn serialize<S: Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(id)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Where the reindex is: after `(channel, seq)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReindexState {
    pub rate: u32,
    #[serde(with = "as_text")]
    pub channel: Uuid,
    pub seq: i64,
}

/// Where the catch-up is: after `(at_us, channel, seq)` in the event log,
/// until `upto_us`; it began at `since_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatchUpState {
    pub rate: u32,
    pub since_us: i64,
    pub upto_us: i64,
    pub at_us: i64,
    #[serde(with = "as_text")]
    pub channel: Uuid,
    pub seq: i64,
}

impl CatchUpState {
    fn cursor(&self) -> LogCursor {
        LogCursor {
            at_us: self.at_us,
            channel: self.channel,
            seq: self.seq,
        }
    }
}

/// The step a job runs: `{"pass": id, "step": n}`.
#[must_use]
pub fn step_of(args: &str) -> Option<(Uuid, i32)> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    let pass = v.get("pass")?.as_str()?.parse().ok()?;
    let step = i32::try_from(v.get("step")?.as_i64()?).ok()?;
    Some((pass, step))
}

fn step_job(kind: Kind, (pass, step): (Uuid, i32)) -> New {
    New::of(kind)
        .args(serde_json::json!({ "pass": pass.to_string(), "step": step }).to_string())
        .unique(format!("{pass}:{step}"))
}

fn json<T: Serialize>(state: &T) -> String {
    serde_json::to_string(state).unwrap_or_else(|_| "{}".to_owned())
}

/// Starts `name`'s pass at `state` with its first step's job, in one
/// transaction; the pass's id, or `None` while one is under way (unless
/// `force`).
async fn begin(
    pool: &PgPool,
    kind: Kind,
    state: &str,
    force: bool,
) -> Result<Option<Uuid>, String> {
    let pass = Uuid::now_v7();
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let began = Backfills::begin_in(&mut tx, kind.name, pass, state, force)
        .await
        .map_err(|e| e.to_string())?;
    if began {
        enqueue_in(&mut tx, &step_job(kind, (pass, 0)))
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(began.then_some(pass))
}

/// Starts a reindex of every message at `rate` a second (`kizuna search
/// reindex`); `None` while one is under way (unless `force`).
///
/// # Errors
/// The database failed.
pub async fn begin_reindex(pool: &PgPool, rate: u32, force: bool) -> Result<Option<Uuid>, String> {
    let state = ReindexState {
        rate: rate.max(1),
        channel: Uuid::nil(),
        seq: -1,
    };
    begin(pool, SEARCH_REINDEX, &json(&state), force).await
}

/// Starts a catch-up of `[since_ms, upto_ms)`; `None` while one is under
/// way.
///
/// # Errors
/// The database failed.
pub async fn begin_catch_up(
    pool: &PgPool,
    (since_ms, upto_ms): (i64, i64),
) -> Result<Option<Uuid>, String> {
    let since_us = since_ms.saturating_mul(1000);
    let state = CatchUpState {
        rate: PER_SECOND,
        since_us,
        upto_us: upto_ms.saturating_mul(1000),
        at_us: since_us,
        channel: Uuid::nil(),
        seq: -1,
    };
    begin(pool, SEARCH_CATCH_UP, &json(&state), false).await
}

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stepped {
    /// The pass is done.
    Finished,
    /// The next step's job is queued.
    HandedOver,
    /// Another pass or step has it: nothing done.
    Stale,
}

/// Rests after a page of `n` items that took `took`: at least as long
/// again, and long enough to keep under `rate` a second.
#[must_use]
pub fn rest(n: usize, took: Duration, rate: u32) -> Duration {
    let floor = Duration::from_secs_f64(n as f64 / f64::from(rate.max(1)));
    took.max(floor.saturating_sub(took))
}

impl Workspaces {
    /// Runs step `args` of backfill `kind` (`search.reindex` or
    /// `search.catch_up`).
    ///
    /// # Errors
    /// Postgres, the keys or the index failed (the step is retried from
    /// its saved place); malformed arguments.
    pub async fn backfill_step(&self, kind: Kind, args: &str) -> Result<Stepped, String> {
        let at = step_of(args).ok_or("arguments aren't a backfill step's")?;
        let index = self
            .search
            .clone()
            .ok_or("no [opensearch]: search is off")?;
        let backfills = Backfills::new(self.pool.clone());
        let Some(row) = backfills
            .get(kind.name)
            .await
            .map_err(|e| e.to_string())?
            .filter(|b| (b.pass, b.step) == at && b.finished_at_ms.is_none())
        else {
            return Ok(Stepped::Stale);
        };
        let began = Instant::now();
        let mut state = row.state;
        loop {
            let page_began = Instant::now();
            let (next, n, rate, done) = if kind.name == REINDEX {
                self.reindex_page(index.as_ref(), &state).await?
            } else {
                self.catch_up_page(index.as_ref(), &state).await?
            };
            state = next;
            let handled = i64::try_from(n).unwrap_or(i64::MAX);
            if !backfills
                .save(kind.name, at, &state, handled)
                .await
                .map_err(|e| e.to_string())?
            {
                return Ok(Stepped::Stale);
            }
            if done {
                backfills
                    .finish(kind.name, at)
                    .await
                    .map_err(|e| e.to_string())?;
                tracing::info!(backfill = kind.name, "search backfill finished");
                return Ok(Stepped::Finished);
            }
            tokio::time::sleep(rest(n, page_began.elapsed(), rate)).await;
            if began.elapsed() >= STEP {
                break;
            }
        }
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        if Backfills::next_step_in(&mut tx, kind.name, at)
            .await
            .map_err(|e| e.to_string())?
        {
            enqueue_in(&mut tx, &step_job(kind, (at.0, at.1 + 1)))
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(Stepped::HandedOver)
    }

    /// One reindex page after `state`: the state after it, how many
    /// messages, the rate, and whether it was the last.
    async fn reindex_page(
        &self,
        index: &dyn MessageIndex,
        state: &str,
    ) -> Result<(String, usize, u32, bool), String> {
        let mut s: ReindexState = serde_json::from_str(state).map_err(|e| e.to_string())?;
        let rows = self
            .messaging
            .scan((s.channel, s.seq), PAGE)
            .await
            .map_err(|e| e.to_string())?;
        let n = rows.len();
        if let Some((last, _)) = rows.last() {
            (s.channel, s.seq) = (last.channel_id, last.seq);
        }
        let changes = self.changes_of(rows).await.map_err(|e| format!("{e:?}"))?;
        index.write_all(&changes).await.map_err(|e| e.to_string())?;
        let last = i64::try_from(n).unwrap_or(i64::MAX) < PAGE;
        Ok((json(&s), n, s.rate, last))
    }

    /// One catch-up page after `state`, as [`Workspaces::reindex_page`].
    async fn catch_up_page(
        &self,
        index: &dyn MessageIndex,
        state: &str,
    ) -> Result<(String, usize, u32, bool), String> {
        let mut s: CatchUpState = serde_json::from_str(state).map_err(|e| e.to_string())?;
        let (touched, next) = self
            .messaging
            .touched(s.cursor(), s.upto_us, PAGE)
            .await
            .map_err(|e| e.to_string())?;
        self.index_messages(index, &touched)
            .await
            .map_err(|e| format!("{e:?}"))?;
        if let Some(next) = next {
            (s.at_us, s.channel, s.seq) = (next.at_us, next.channel, next.seq);
        }
        Ok((json(&s), touched.len(), s.rate, next.is_none()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_job_names_its_pass_and_step_and_is_unique_per_step() {
        let pass = Uuid::now_v7();
        let job = step_job(SEARCH_REINDEX, (pass, 3));
        assert_eq!(job, {
            New::of(SEARCH_REINDEX)
                .args(format!(r#"{{"pass":"{pass}","step":3}}"#))
                .unique(format!("{pass}:3"))
        });
        assert_eq!(
            step_of(&format!(r#"{{"pass":"{pass}","step":3}}"#)),
            Some((pass, 3))
        );
        assert_eq!(step_of("{}"), None);
    }

    #[test]
    fn a_backfill_rests_as_long_as_it_worked_and_keeps_under_its_rate() {
        let ms = Duration::from_millis;
        assert_eq!(rest(0, ms(30), 100), ms(30));
        // 200 messages at 100 a second: 2 s a page at least.
        assert_eq!(rest(200, ms(500), 100), ms(1500));
        assert_eq!(rest(10, ms(500), 100), ms(500));
    }
}
