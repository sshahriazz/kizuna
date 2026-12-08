//! Durable JetStream consumers (slice 2.5; docs/03 §9.3): what reads the
//! streams (the search indexer first, 12.2).
//!
//! - **Durable pull consumers** with explicit acks: JetStream remembers
//!   each consumer's place, so a restart (of the node or of NATS) carries
//!   on where it stopped.
//! - **At least once:** an event is acked only after its handler is done;
//!   handlers make a redelivery harmless (the inbox in their transaction,
//!   or an idempotent write such as a versioned document).
//! - **Poison events** ([`Failure::Failed`]) are retried with a growing
//!   delay, and once delivered [`events::MAX_DELIVER`] times copied to the
//!   DLQ stream (`dlq.{consumer}.{subject}`, with the consumer, subject and
//!   error in headers) and dropped, so one bad event never holds the rest
//!   back.
//! - **Replays to this consumer alone** (`kizuna dlq replay`): its filter
//!   takes `rpl.{name}.{subject}` too, for each subject it reads; the
//!   handler gets the original subject.
//! - **Something down** ([`Failure::Unavailable`]: the index, the
//!   database) is not the event's fault: it and the rest of the batch are
//!   put back for later and the consumer pauses; it is never dead-lettered
//!   for that (JetStream's own delivery limit is off; the consumer counts).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_nats::HeaderMap;
use async_nats::header::NATS_MESSAGE_ID;
use async_nats::jetstream::AckKind;
use async_nats::jetstream::consumer::{self, PullConsumer, pull};
use bytes::Bytes;
use futures_util::StreamExt as _;
use kizuna_contract_events::{self as events, StreamSpec};
use kizuna_kernel::{LongLived, Pace};

use super::jetstream::JetStream;
use super::metrics;

/// One event as a consumer gets it.
#[derive(Debug, Clone)]
pub struct Delivered {
    /// Its subject, without the bus's namespace.
    pub subject: String,
    pub payload: Bytes,
}

/// Why a handler didn't finish an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Something it needs is down: the event waits, however long.
    Unavailable(String),
    /// The event itself failed: retried, then dead-lettered.
    Failed(String),
}

/// What a consumer does with each event.
pub trait Handler: Send + Sync + 'static {
    /// The durable consumer's name (and the DLQ's token for it).
    fn name(&self) -> &'static str;
    /// The stream it reads.
    fn stream(&self) -> &'static StreamSpec;
    /// The subjects it wants (without the namespace); empty: all.
    fn subjects(&self) -> Vec<String>;
    /// Handles one event. `Err`: try again later (the reason is logged and,
    /// in the end, kept with the dead letter).
    fn handle(&self, event: &Delivered) -> impl Future<Output = Result<(), Failure>> + Send;
}

/// How long JetStream waits for an ack before delivering again.
const ACK_WAIT: Duration = Duration::from_secs(30);
/// Events fetched at a time.
const FETCH: usize = 100;
/// A fetch waits this long for events when there are none.
const IDLE: Duration = Duration::from_secs(1);
/// After a failed fetch, or with a dependency down: the wait before the next.
const PAUSE: Duration = Duration::from_secs(5);

/// Runs `H` as a supervised task.
pub struct Consumer<H: Handler> {
    js: JetStream,
    handler: Arc<H>,
    pull: Option<PullConsumer>,
    /// The delay before delivery `n + 1` ([`backoff`]).
    delay: fn(i64) -> Duration,
}

impl<H: Handler> Consumer<H> {
    pub fn new(js: JetStream, handler: Arc<H>) -> Self {
        Self {
            js,
            handler,
            pull: None,
            delay: backoff,
        }
    }

    /// With retry delays of `delay` (tests: none).
    #[cfg(test)]
    pub fn with_delays(mut self, delay: fn(i64) -> Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The durable consumer, made if need be, or brought up to date: a
    /// handler that hears more subjects than before (the indexer's
    /// `author_erased`, 14.2) changes the existing consumer's filter
    /// (JetStream's create-or-update keeps its place).
    async fn pull(&mut self) -> Result<PullConsumer, String> {
        if let Some(pull) = &self.pull {
            return Ok(pull.clone());
        }
        let ns = self.js.namespace().clone();
        let stream = self.js.stream(self.handler.stream()).await?;
        let name = self.handler.name();
        let config = pull::Config {
            durable_name: Some(name.to_owned()),
            ack_policy: consumer::AckPolicy::Explicit,
            ack_wait: ACK_WAIT,
            // Unlimited: an outage mustn't use deliveries up (see above).
            max_deliver: -1,
            filter_subjects: filters(name, self.handler.stream(), self.handler.subjects())?
                .iter()
                .map(|s| ns.subject(s))
                .collect(),
            ..pull::Config::default()
        };
        let pull: PullConsumer = stream
            .create_consumer(config)
            .await
            .map_err(|e| format!("consumer {}: {e}", self.handler.name()))?;
        self.pull = Some(pull.clone());
        Ok(pull)
    }

    /// Handles one fetch; how many events it took.
    ///
    /// # Errors
    /// JetStream failed (the consumer is looked up again next time).
    pub async fn run_once(&mut self) -> Result<usize, String> {
        let pull = self.pull().await?;
        let mut batch = pull
            .fetch()
            .max_messages(FETCH)
            .expires(IDLE)
            .messages()
            .await
            .map_err(|e| {
                self.pull = None;
                format!("fetch: {e}")
            })?;
        let mut taken = 0;
        let mut down: Option<String> = None;
        while let Some(message) = batch.next().await {
            let message = message.map_err(|e| format!("fetch: {e}"))?;
            let delivered = message.info().map_or(1, |i| i.delivered);
            let local = self.js.namespace().local(message.subject.as_str());
            let event = Delivered {
                // A replay to this consumer: as first published.
                subject: events::replayed(local)
                    .map_or(local, |(_, original)| original)
                    .to_owned(),
                payload: message.payload.clone(),
            };
            let name = self.handler.name();
            let wait = AckKind::Nak(Some((self.delay)(delivered)));
            if down.is_some() {
                // Put back unread: what it needs is down.
                message
                    .ack_with(wait)
                    .await
                    .map_err(|e| format!("ack: {e}"))?;
                continue;
            }
            let outcome = match self.handler.handle(&event).await {
                Ok(()) => message.ack().await.map(|()| "ok"),
                Err(Failure::Unavailable(why)) => {
                    tracing::warn!(consumer = name, error = %why, "event consumer paused: a dependency is down");
                    down = Some(why);
                    message.ack_with(wait).await.map(|()| "waiting")
                }
                Err(Failure::Failed(why)) if delivered >= events::MAX_DELIVER => {
                    tracing::error!(consumer = name, subject = %event.subject, error = %why,
                        "event failed {delivered} times: dead-lettered");
                    self.dead_letter(&event, message.headers.as_ref(), &why)
                        .await?;
                    message.ack_with(AckKind::Term).await.map(|()| "dead")
                }
                Err(Failure::Failed(why)) => {
                    tracing::warn!(consumer = name, subject = %event.subject, error = %why,
                        delivered, "event failed: retried later");
                    message.ack_with(wait).await.map(|()| "retry")
                }
            }
            .map_err(|e| format!("ack: {e}"))?;
            metrics::handled(name, outcome);
            taken += 1;
        }
        match down {
            Some(why) => Err(format!("paused: {why}")),
            None => Ok(taken),
        }
    }

    async fn dead_letter(
        &self,
        event: &Delivered,
        original: Option<&HeaderMap>,
        why: &str,
    ) -> Result<(), String> {
        let name = self.handler.name();
        let mut headers = HeaderMap::new();
        if let Some(id) = original.and_then(|h| h.get(NATS_MESSAGE_ID)) {
            headers.insert(NATS_MESSAGE_ID, format!("dlq-{name}-{}", id.as_str()));
        }
        headers.insert(events::DLQ_CONSUMER, name);
        headers.insert(events::DLQ_SUBJECT, event.subject.as_str());
        headers.insert(events::DLQ_ERROR, cut(why, 500));
        let subject = self
            .js
            .namespace()
            .subject(&events::dead_letter_subject(name, &event.subject));
        self.js
            .context()
            .publish_with_headers(subject, headers, event.payload.clone())
            .await
            .map_err(|e| format!("dead letter: {e}"))?
            .await
            .map_err(|e| format!("dead letter: {e}"))?;
        Ok(())
    }
}

/// What `name` reads of `stream`: its `subjects` (all of the stream's when
/// empty) and the replays of them to it alone.
///
/// # Errors
/// `name` isn't one subject token.
fn filters(name: &str, stream: &StreamSpec, subjects: Vec<String>) -> Result<Vec<String>, String> {
    if !events::is_consumer_name(name) {
        return Err(format!(
            "consumer name {name:?}: letters, digits, _ and - only"
        ));
    }
    let own = if subjects.is_empty() {
        vec![stream.subjects.to_owned()]
    } else {
        subjects
    };
    let replays: Vec<String> = own
        .iter()
        .map(|s| events::replay_subject(name, s))
        .collect();
    Ok(own.into_iter().chain(replays).collect())
}

/// The delay before delivery `n + 1`: 1 s doubling, at most a minute.
fn backoff(delivered: i64) -> Duration {
    let exp = u32::try_from(delivered.clamp(1, 7) - 1).unwrap_or(0);
    Duration::from_secs(2_u64.pow(exp)).min(Duration::from_secs(60))
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

impl<H: Handler> LongLived for Consumer<H> {
    async fn step(&mut self) -> Pace {
        match self.run_once().await {
            Ok(_) => Pace::Now,
            Err(e) => {
                tracing::warn!(consumer = self.handler.name(), error = %e, "event consumer: will retry");
                self.pull = None;
                Pace::After(PAUSE)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{backoff, filters};
    use kizuna_contract_events as events;
    use std::time::Duration;

    #[test]
    fn a_consumer_reads_its_subjects_and_its_own_replays() {
        let stream = events::messaging_stream();
        assert_eq!(
            filters(
                "search",
                stream,
                vec!["evt.messaging.*.message_changed".into()]
            )
            .unwrap(),
            [
                "evt.messaging.*.message_changed",
                "rpl.search.evt.messaging.*.message_changed"
            ]
        );
        // All of the stream: still only its own replays.
        assert_eq!(
            filters("audit", stream, Vec::new()).unwrap(),
            ["evt.messaging.>", "rpl.audit.evt.messaging.>"]
        );
        assert!(filters("a.b", stream, Vec::new()).is_err());
    }

    #[test]
    fn retries_wait_longer_each_time_up_to_a_minute() {
        assert_eq!(backoff(1), Duration::from_secs(1));
        assert_eq!(backoff(3), Duration::from_secs(4));
        assert_eq!(backoff(9), Duration::from_secs(60));
    }
}
