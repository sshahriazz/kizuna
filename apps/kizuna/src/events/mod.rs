//! The event bus (slice 2.5; docs/02 §9.47, docs/03 §5.12 and §9, ADRs
//! 032, 033): domain events written to the Postgres outbox in the
//! transaction of their change, relayed to JetStream streams, read by
//! durable consumers.
//!
//! - **Writing:** `kizuna_module_infra::Outbox::record_in` in the change's
//!   transaction, then [`EventBus::wake`] after the commit.
//! - **Relaying:** [`relay::Relay`], one at a time across nodes.
//! - **Reading:** a [`Handler`] run as a [`Consumer`].
//! - **Watching:** [`Monitor`] puts the outbox's lag, each consumer's
//!   pending events and the dead letters into metrics every 15 s, and
//!   prunes the inbox. `kizuna ops events` and `kizuna dlq …` ([`cli`]).

pub mod cli;
// Until the search indexer (12.2) reads the streams, only tests consume.
#[allow(dead_code)]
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

#[allow(unused_imports)]
pub use consumer::{Consumer, Delivered, Handler};
#[allow(unused_imports)]
pub use jetstream::{JetStream, Namespace};
#[allow(unused_imports)]
pub use relay::{RELAY, Relay};

/// The bus as the rest of the server holds it.
#[derive(Clone)]
pub struct EventBus {
    pool: PgPool,
    js: JetStream,
    wake: Arc<Notify>,
}

impl EventBus {
    pub fn new(pool: PgPool, js: JetStream) -> Self {
        Self {
            pool,
            js,
            wake: Arc::new(Notify::new()),
        }
    }

    /// After a commit that wrote events: the relay sends them now rather
    /// than at its next poll.
    #[allow(dead_code)]
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    #[allow(dead_code)]
    pub fn jetstream(&self) -> &JetStream {
        &self.js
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
