//! The jobs' upkeep, one kernel long-lived task per node: cron entries as
//! they fall due, the rescue of jobs whose node stopped (every 5 s), the
//! counts by queue and state for the gauge (every 30 s) and the prune
//! (hourly, a batch at a time). Every node runs it; rows are taken with
//! `SKIP LOCKED` or by a guarded update, so nothing is done twice.

use std::sync::Arc;
use std::time::Duration;

use kizuna_kernel::{LongLived, Pace};
use tokio::time::Instant;

use crate::cron::{Cron, tick};
use crate::metrics::{self, STATES};
use crate::store;
use crate::{Handlers, Jobs};

const RESCUE_EVERY: Duration = Duration::from_secs(5);
const RESCUE_BATCH: i64 = 100;
const COUNT_EVERY: Duration = Duration::from_secs(30);
const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);
const PRUNE_BATCH: i64 = 1_000;
/// After a failure, try again this soon.
const RETRY: Duration = Duration::from_secs(1);

/// The upkeep task.
pub struct Upkeep {
    jobs: Jobs,
    handlers: Arc<Handlers>,
    cron: Vec<Cron>,
    next_cron: Instant,
    next_rescue: Instant,
    next_count: Instant,
    next_prune: Instant,
}

impl Upkeep {
    pub(crate) fn new(jobs: Jobs, handlers: Arc<Handlers>, cron: Vec<Cron>) -> Self {
        let now = Instant::now();
        Self {
            jobs,
            handlers,
            cron,
            next_cron: now,
            next_rescue: now,
            next_count: now,
            // Not at once: a restart storm shouldn't prune each time.
            next_prune: now + Duration::from_secs(60),
        }
    }

    async fn rescue(&self) {
        match store::rescue(self.jobs.pool(), RESCUE_BATCH).await {
            Ok(rescued) => {
                let queues = self.handlers.queue_names();
                let kinds = self.handlers.kind_names();
                for r in &rescued {
                    let queue = metrics::known(&r.queue, &queues);
                    let kind = metrics::known(&r.kind, &kinds);
                    metrics::finished(queue, kind, "lost");
                    tracing::warn!(
                        queue,
                        kind,
                        discarded = r.discarded,
                        "jobs: a job's lease ran out (its node stopped mid-job?); put back"
                    );
                    // Its worker here looks at once (on other nodes, at their next poll).
                    if !r.discarded {
                        self.jobs.waker(queue).notify_one();
                    }
                }
            }
            Err(e) => tracing::warn!(error = %e, "jobs: rescue failed"),
        }
    }

    async fn count(&self) {
        match store::counts(self.jobs.pool()).await {
            Ok(rows) => {
                let mut queues = self.handlers.queue_names();
                queues.push("other");
                for queue in queues {
                    for state in STATES {
                        let n: i64 = rows
                            .iter()
                            .filter(|(q, s, _)| {
                                metrics::known(q, &self.handlers.queue_names()) == queue
                                    && s == state
                            })
                            .map(|(_, _, n)| *n)
                            .sum();
                        metrics::count(queue, state, u64::try_from(n).unwrap_or(0));
                    }
                }
            }
            Err(e) => tracing::warn!(error = %e, "jobs: counting failed"),
        }
    }

    /// One batch; whether it came back full (more to prune).
    async fn prune(&self) -> bool {
        match store::prune(self.jobs.pool(), PRUNE_BATCH).await {
            Ok(n) => {
                if n > 0 {
                    tracing::info!(pruned = n, "jobs: finished jobs pruned");
                }
                i64::try_from(n).unwrap_or(i64::MAX) >= PRUNE_BATCH
            }
            Err(e) => {
                tracing::warn!(error = %e, "jobs: prune failed");
                false
            }
        }
    }
}

impl LongLived for Upkeep {
    async fn step(&mut self) -> Pace {
        let now = Instant::now();
        if now >= self.next_cron {
            self.next_cron = match tick(&self.jobs, &self.cron).await {
                Ok(next) => now + next.max(Duration::from_millis(10)),
                Err(e) => {
                    tracing::warn!(error = %e, "jobs: cron tick failed");
                    now + RETRY
                }
            };
        }
        if now >= self.next_rescue {
            self.rescue().await;
            self.next_rescue = now + RESCUE_EVERY;
        }
        if now >= self.next_count {
            self.count().await;
            self.next_count = now + COUNT_EVERY;
        }
        if now >= self.next_prune {
            let more = self.prune().await;
            self.next_prune = now + if more { RETRY } else { PRUNE_EVERY };
        }
        let next = self
            .next_cron
            .min(self.next_rescue)
            .min(self.next_count)
            .min(self.next_prune);
        Pace::After(next.saturating_duration_since(Instant::now()))
    }
}
