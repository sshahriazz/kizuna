//! The relay from the outbox to JetStream (slice 2.5; docs/03 §5.12 and
//! §9.3): one more reader of the outbox, with its own cursor.
//!
//! - **One relay at a time** across nodes: each run holds the outbox's
//!   advisory lock for this reader (as the authz relay does).
//! - **Nothing lost, nothing twice:** a batch (up to [`BATCH`] events, read
//!   by commit visibility) is published in order and the cursor moves only
//!   past the events JetStream acked. Stopped anywhere, even between the
//!   acks and saving the cursor, the next run publishes those events again
//!   and JetStream drops them by `Nats-Msg-Id`.
//! - **NATS down** fails the run; it is retried every second, and the
//!   outbox keeps everything meanwhile. The streams are made (or brought up
//!   to date) at the first run and after any failure.
//! - **Pruned:** after each batch, the events every reader has passed.
//! - **Woken** by [`Wake::committed`] after a commit that wrote events,
//!   and polls every second besides (a writer that doesn't wake, an event
//!   held back by an older open transaction). Woken while another node's
//!   relay holds the turn, it tries again shortly rather than at the poll.

use std::time::Duration;

use kizuna_contract_events as events;
use kizuna_kernel::{LongLived, Pace};
use kizuna_module_infra::{Outbox, Stored};
use sqlx::PgPool;

use super::Wake;
use super::jetstream::JetStream;
use super::metrics;

/// The relay's cursor in `infra.consumer_cursors`.
pub const RELAY: &str = "jetstream";
/// Events read and published per run.
pub const BATCH: i64 = 500;
const POLL: Duration = Duration::from_secs(1);
/// After a run that found another relay holding the turn: its batch takes
/// milliseconds, so a wake isn't left waiting for the poll.
const TURN_TAKEN: Duration = Duration::from_millis(50);

pub struct Relay {
    pool: PgPool,
    outbox: Outbox,
    js: JetStream,
    wake: Wake,
    poll: Duration,
    streams_ready: bool,
    /// The last run found another relay holding the turn.
    turn_taken: bool,
}

impl Relay {
    pub fn new(pool: PgPool, js: JetStream, wake: Wake) -> Self {
        Self {
            outbox: Outbox::new(pool.clone()),
            pool,
            js,
            wake,
            poll: POLL,
            streams_ready: false,
            turn_taken: false,
        }
    }

    /// The same, polling every `poll` (a test waits for a wake only).
    #[cfg(test)]
    #[must_use]
    pub fn polling_every(self, poll: Duration) -> Self {
        Self { poll, ..self }
    }

    /// Relays one batch; how many events it moved past (0 too while
    /// another relay runs).
    ///
    /// # Errors
    /// Postgres or JetStream failed; what was acked stays relayed.
    pub async fn run_once(&mut self) -> Result<usize, String> {
        let mut turn = self.pool.begin().await.map_err(|e| e.to_string())?;
        self.turn_taken = !Outbox::take_turn(&mut turn, RELAY)
            .await
            .map_err(|e| e.to_string())?;
        if self.turn_taken {
            return Ok(0);
        }
        let done = self.relay_batch().await;
        // Released now, failed or not (see the authz relay).
        let let_go = turn.rollback().await;
        let moved = done?;
        let_go.map_err(|e| e.to_string())?;
        Ok(moved)
    }

    async fn relay_batch(&mut self) -> Result<usize, String> {
        if !self.streams_ready {
            self.js.ensure_streams().await?;
            self.streams_ready = true;
        }
        let cursor = self.outbox.cursor(RELAY).await.map_err(|e| e.to_string())?;
        let batch = self
            .outbox
            .after(cursor, BATCH)
            .await
            .map_err(|e| e.to_string())?;
        if batch.is_empty() {
            return Ok(0);
        }
        let (moved, failed) = self.publish(&batch).await;
        if moved > 0 {
            let last = &batch[moved - 1];
            self.outbox
                .advance(RELAY, last.position(), last.created_at_ms)
                .await
                .map_err(|e| e.to_string())?;
            metrics::relayed(moved as u64);
            if let Err(e) = self.outbox.prune(BATCH * 2).await {
                tracing::warn!(error = %e, "outbox prune failed; next batch tries again");
            }
        }
        match failed {
            Some(why) => {
                self.streams_ready = false;
                Err(why)
            }
            None => Ok(moved),
        }
    }

    /// Publishes `batch` in order: how many of its first events are done
    /// (acked, or skipped as no stream takes them), and why it stopped.
    async fn publish(&self, batch: &[Stored]) -> (usize, Option<String>) {
        let mut done = 0;
        while done < batch.len() {
            let rest = &batch[done..];
            let routable = rest
                .iter()
                .take_while(|e| events::stream_of(&e.subject).is_some())
                .count();
            if routable == 0 {
                // A writer's bug: no stream would ever take it. Kept out of
                // the way rather than blocking every event after it.
                tracing::error!(
                    event = %rest[0].id,
                    subject = %rest[0].subject,
                    "no stream takes this event's subject: skipped"
                );
                metrics::unroutable();
                done += 1;
                continue;
            }
            let (acked, failed) = self.js.publish(&rest[..routable]).await;
            done += acked;
            if failed.is_some() {
                return (done, failed);
            }
        }
        (done, None)
    }
}

impl LongLived for Relay {
    async fn step(&mut self) -> Pace {
        match self.run_once().await {
            Ok(n) if n > 0 => Pace::Now,
            Ok(_) if self.turn_taken => Pace::After(TURN_TAKEN),
            Ok(_) => {
                tokio::select! {
                    () = self.wake.woken() => {}
                    () = tokio::time::sleep(self.poll) => {}
                }
                Pace::Now
            }
            Err(e) => {
                tracing::warn!(error = %e, "event relay: will retry");
                Pace::After(self.poll)
            }
        }
    }
}
