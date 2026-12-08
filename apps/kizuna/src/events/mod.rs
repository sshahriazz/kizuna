//! The event bus (slice 2.5; docs/02 §9.47, docs/03 §5.12 and §9, ADRs
//! 032, 033): domain events written to the Postgres outbox in the
//! transaction of their change, relayed to JetStream streams, read by
//! durable consumers.
//!
//! - **Writing:** `kizuna_module_infra::Outbox::record_in` in the change's
//!   transaction, then [`Wake::committed`] after the commit (as the authz
//!   relay is woken); the relay also polls every second.
//! - **Relaying:** [`relay::Relay`], one at a time across nodes.
//! - **Reading:** a [`Handler`] run as a [`Consumer`].
//! - **Watching:** [`Monitor`] puts the outbox's lag, each consumer's
//!   pending events and the dead letters into metrics every 15 s, and
//!   prunes the inbox. `kizuna ops events` and `kizuna dlq …` ([`cli`]).

pub mod cli;
mod consumer;
mod jetstream;
pub mod metrics;
mod relay;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use futures_util::TryStreamExt as _;
use kizuna_contract_events as events;
use kizuna_kernel::{Kernel, LongLived, Pace, TaskSpec};
use kizuna_module_infra::{Inbox, Outbox};
use sqlx::PgPool;
use tokio::sync::Notify;

pub use consumer::{Consumer, Delivered, Failure, Handler};
pub use jetstream::JetStream;
pub use relay::Relay;

/// Wakes this node's relay after a commit that wrote events, so they go
/// out at once rather than at its next poll (follow-up of 12.2). Held by
/// whoever writes events; cheap to clone.
///
/// In process, as the authz relay is woken (docs/03 §5.3), not by a
/// `NOTIFY` trigger: a transaction that notifies takes Postgres's one
/// notify lock through its commit, so every send would commit in single
/// file, and a listener would hold a background connection. Waking only
/// this node is enough: the relay holds its turn just for a batch, so the
/// woken one takes it (or retries shortly while another node's batch
/// runs). A writer that doesn't wake is still relayed by the poll.
#[derive(Clone, Default)]
pub struct Wake(Arc<Notify>);

impl Wake {
    /// Events were committed: relay them now. A wake while the relay is
    /// busy is kept for its next wait, so none is lost.
    pub fn committed(&self) {
        self.0.notify_one();
    }

    async fn woken(&self) {
        self.0.notified().await;
    }

    /// Whether a wake is waiting (and takes it).
    #[cfg(test)]
    pub async fn was_woken(&self) -> bool {
        tokio::time::timeout(Duration::from_millis(50), self.woken())
            .await
            .is_ok()
    }
}

/// The bus as the rest of the server holds it.
#[derive(Clone)]
pub struct EventBus {
    pool: PgPool,
    js: JetStream,
    wake: Wake,
}

impl EventBus {
    pub fn new(pool: PgPool, js: JetStream) -> Self {
        Self {
            pool,
            js,
            wake: Wake::default(),
        }
    }

    /// The same, its relay woken by `wake` (given to the event writers).
    #[must_use]
    pub fn with_wake(self, wake: Wake) -> Self {
        Self { wake, ..self }
    }

    pub fn relay(&self) -> Relay {
        Relay::new(self.pool.clone(), self.js.clone(), self.wake.clone())
    }

    pub fn monitor(&self) -> Monitor {
        Monitor {
            outbox: Outbox::new(self.pool.clone()),
            inbox: Inbox::new(self.pool.clone()),
            js: self.js.clone(),
        }
    }

    /// Starts the relay and the monitor, supervised.
    pub async fn start(&self, kernel: &Kernel) {
        let relaying = self.clone();
        kernel
            .supervise(TaskSpec::new("events.relay"), move || relaying.relay())
            .await;
        let watching = self.clone();
        kernel
            .supervise(TaskSpec::new("events.monitor"), move || watching.monitor())
            .await;
    }
}

const WATCH_EVERY: Duration = Duration::from_secs(15);

/// The bus's numbers, every [`WATCH_EVERY`].
pub struct Monitor {
    outbox: Outbox,
    inbox: Inbox,
    js: JetStream,
}

impl Monitor {
    /// Records the metrics once.
    ///
    /// # Errors
    /// Postgres or JetStream failed (what was read is recorded).
    pub async fn once(&self) -> Result<(), String> {
        for lag in self.outbox.lag().await.map_err(|e| e.to_string())? {
            let age_ms = u32::try_from(lag.oldest_age_ms.unwrap_or(0).max(0)).unwrap_or(u32::MAX);
            let age = f64::from(age_ms) / 1_000.0;
            metrics::outbox(&lag.consumer, u64::try_from(lag.behind).unwrap_or(0), age);
        }
        if let Err(e) = self.inbox.prune(1_000).await {
            tracing::warn!(error = %e, "inbox prune failed");
        }
        let mut dlq = self.js.stream(&events::DLQ).await?;
        let kept = dlq.info().await.map_err(|e| e.to_string())?.state.messages;
        metrics::dead_letters(kept);
        for spec in &events::STREAMS {
            let stream = self.js.stream(spec).await?;
            let mut consumers = stream.consumers();
            while let Some(info) = consumers.try_next().await.map_err(|e| e.to_string())? {
                let pending = info.num_pending + info.num_ack_pending as u64;
                metrics::pending(&info.name, pending);
            }
        }
        Ok(())
    }
}

impl LongLived for Monitor {
    async fn step(&mut self) -> Pace {
        if let Err(e) = self.once().await {
            tracing::warn!(error = %e, "event bus numbers not read");
        }
        Pace::After(WATCH_EVERY)
    }
}
