//! The search indexer's watch (follow-up of 12.2; docs/03 §9.2 and §9.5):
//! every few minutes, whether `EVT_MESSAGING` has let go of events the
//! indexer never applied, and if so a catch-up from Postgres.
//!
//! Events after the indexer's watermark (or after what the last catch-up
//! covered) are safe while the stream still holds them all: the consumer
//! gets them. Once the stream's oldest event is newer than that (it
//! discarded by age or size, or everything is gone), some may be lost, and
//! a catch-up runs from the watermark less a margin to now. An indexer
//! that never applied anything catches up the event log's whole week (and
//! says that older messages need `kizuna search reindex`).

use std::time::Duration;

use kizuna_contract_events as events;
use kizuna_kernel::{LongLived, Pace};
use kizuna_module_infra::{Backfills, Watermarks};
use kizuna_module_messaging::Messaging;
use kizuna_module_messaging::events::KEEP_DAYS;
use sqlx::PgPool;

use crate::events::JetStream;
use crate::workspaces::{CATCH_UP, INDEXER, MARGIN_MS, begin_catch_up};

/// How often the watch looks.
const EVERY: Duration = Duration::from_secs(5 * 60);
const DAY_MS: i64 = 86_400_000;

/// What the stream holds, as the watch needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    /// Messages in it now.
    pub messages: u64,
    /// The last sequence it ever gave (0: nothing was ever published).
    pub last_seq: u64,
    /// The time of its oldest message (ms).
    pub first_ms: i64,
    /// The time of its newest message (ms), kept when it is empty.
    pub last_ms: i64,
}

/// Where a catch-up should start (ms), if one is needed: `covered` is the
/// later of the watermark and what the last catch-up reached; `now_ms`
/// bounds it to the event log's week.
#[must_use]
pub fn catch_up_from(covered: Option<i64>, held: Held, now_ms: i64) -> Option<i64> {
    if held.last_seq == 0 {
        return None;
    }
    // Everything before this left the stream.
    let lost_before = if held.messages == 0 {
        held.last_ms
    } else {
        held.first_ms
    };
    let floor = now_ms - i64::from(KEEP_DAYS) * DAY_MS;
    match covered {
        Some(c) if c >= lost_before => None,
        Some(c) => Some((c - MARGIN_MS).max(floor)),
        None => Some(floor),
    }
}

/// The watch, as a supervised task.
pub struct Watch {
    pub pool: PgPool,
    pub js: JetStream,
}

fn ms(t: async_nats::jetstream::stream::State) -> Held {
    let to_ms = |nanos: i128| i64::try_from(nanos / 1_000_000).unwrap_or(0);
    Held {
        messages: t.messages,
        last_seq: t.last_sequence,
        first_ms: to_ms(t.first_timestamp.unix_timestamp_nanos()),
        last_ms: to_ms(t.last_timestamp.unix_timestamp_nanos()),
    }
}

impl Watch {
    /// Looks once; the catch-up started, if any.
    ///
    /// # Errors
    /// Postgres or JetStream failed.
    pub async fn once(&self, now_ms: i64) -> Result<Option<uuid::Uuid>, String> {
        let mut stream = self.js.stream(events::messaging_stream()).await?;
        let held = ms(stream
            .info()
            .await
            .map_err(|e| e.to_string())?
            .state
            .clone());
        let watermark = Watermarks::new(self.pool.clone())
            .get(INDEXER)
            .await
            .map_err(|e| e.to_string())?;
        let last = Backfills::new(self.pool.clone())
            .get(CATCH_UP)
            .await
            .map_err(|e| e.to_string())?;
        if last.as_ref().is_some_and(|b| b.finished_at_ms.is_none()) {
            return Ok(None);
        }
        let reached = last
            .and_then(|b| serde_json::from_str::<serde_json::Value>(&b.state).ok())
            .and_then(|s| s["upto_us"].as_i64())
            .map(|us| us / 1000);
        let covered = watermark.max(reached);
        let Some(since) = catch_up_from(covered, held, now_ms) else {
            return Ok(None);
        };
        if covered.is_none()
            && Messaging::new(self.pool.clone())
                .any_before(since)
                .await
                .map_err(|e| e.to_string())?
        {
            tracing::warn!(
                "search: messages older than the event log's week were never indexed; run `kizuna search reindex`"
            );
        }
        let started = begin_catch_up(&self.pool, (since, now_ms)).await?;
        if let Some(pass) = started {
            tracing::warn!(%pass, since_ms = since, "search: events the indexer never applied may have left the stream; catching up from Postgres");
        }
        Ok(started)
    }
}

/// Milliseconds since the epoch, now.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl LongLived for Watch {
    async fn step(&mut self) -> Pace {
        if let Err(e) = self.once(now_ms()).await {
            tracing::warn!(error = %e, "search watch: will look again");
        }
        Pace::After(EVERY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * DAY_MS;

    fn held(messages: u64, first_ms: i64, last_ms: i64) -> Held {
        Held {
            messages,
            last_seq: 10,
            first_ms,
            last_ms,
        }
    }

    #[test]
    fn a_catch_up_runs_only_when_the_stream_let_go_of_what_wasnt_applied() {
        let floor = NOW - 7 * DAY_MS;
        // Nothing ever published: nothing to catch up.
        let never = Held {
            last_seq: 0,
            ..held(0, 0, 0)
        };
        assert_eq!(catch_up_from(None, never, NOW), None);
        // The stream still holds everything after the watermark.
        assert_eq!(
            catch_up_from(Some(NOW - 50), held(5, NOW - 60, NOW), NOW),
            None
        );
        // It let go of some: from the watermark, less the margin.
        let w = NOW - DAY_MS;
        assert_eq!(
            catch_up_from(Some(w), held(5, NOW - 60, NOW), NOW),
            Some(w - MARGIN_MS)
        );
        // Empty now, its last event newer than the watermark: all gone.
        assert_eq!(
            catch_up_from(Some(w), held(0, 0, w + 1), NOW),
            Some(w - MARGIN_MS)
        );
        assert_eq!(catch_up_from(Some(w), held(0, 0, w), NOW), None);
        // Never applied anything: the event log's week; never further back.
        assert_eq!(
            catch_up_from(None, held(5, NOW - 60, NOW), NOW),
            Some(floor)
        );
        assert_eq!(
            catch_up_from(Some(NOW - 30 * DAY_MS), held(5, NOW - 60, NOW), NOW),
            Some(floor)
        );
    }
}
