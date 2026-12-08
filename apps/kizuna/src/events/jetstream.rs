//! JetStream for the event bus (slice 2.5; docs/03 §9.2): the connection,
//! the streams (made or brought up to date at first use) and publishing.
//!
//! - **Publishing is pipelined:** a batch is sent in order on the one
//!   connection, then its acks are awaited in order; the caller saves its
//!   position after the last event acked, so an event is never counted
//!   sent before JetStream has it.
//! - **A republished event is dropped by JetStream:** each carries
//!   `Nats-Msg-Id` = its event id, and the streams keep ids for
//!   [`events::DUPLICATE_WINDOW`].
//! - **A namespace** prefixes stream names and subjects; it is empty in a
//!   server and unique per test, so tests share a NATS without meeting.

use std::time::Duration;

use async_nats::header::NATS_MESSAGE_ID;
use async_nats::jetstream::{self, stream};
use async_nats::{HeaderMap, ServerAddr};
use bytes::Bytes;
use kizuna_config::NatsConfig;
use kizuna_contract_events::{self as events, StreamSpec};
use kizuna_module_infra::Stored;

/// Stream names and subjects as this bus uses them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Namespace(String);

impl Namespace {
    /// A test's own namespace (`prefix` lower case letters and digits).
    #[cfg(test)]
    pub fn testing(prefix: &str) -> Self {
        Self(prefix.to_owned())
    }

    pub fn stream(&self, spec: &StreamSpec) -> String {
        if self.0.is_empty() {
            spec.name.to_owned()
        } else {
            format!("{}_{}", self.0.to_uppercase(), spec.name)
        }
    }

    pub fn subject(&self, subject: &str) -> String {
        if self.0.is_empty() {
            subject.to_owned()
        } else {
            format!("{}.{subject}", self.0)
        }
    }

    /// `subject` without this namespace's prefix.
    pub fn local<'a>(&self, subject: &'a str) -> &'a str {
        if self.0.is_empty() {
            subject
        } else {
            subject
                .strip_prefix(self.0.as_str())
                .and_then(|s| s.strip_prefix('.'))
                .unwrap_or(subject)
        }
    }
}

/// The event bus's JetStream.
#[derive(Clone)]
pub struct JetStream {
    client: async_nats::Client,
    js: jetstream::Context,
    ns: Namespace,
}

impl JetStream {
    /// Connects as `name`; returns at once and keeps trying in the
    /// background (NATS is never a startup dependency, ADR 032).
    ///
    /// # Errors
    /// The URL is malformed.
    pub async fn connect(cfg: &NatsConfig, name: &str) -> Result<Self, String> {
        let url: ServerAddr = cfg.url.parse().map_err(|e| format!("[nats] url: {e}"))?;
        let options = match (&cfg.user, &cfg.password) {
            (Some(user), Some(pw)) => async_nats::ConnectOptions::with_user_and_password(
                user.clone(),
                pw.expose().to_owned(),
            ),
            _ => async_nats::ConnectOptions::new(),
        };
        let client = options
            .name(name)
            .retry_on_initial_connect()
            .connection_timeout(Duration::from_secs(2))
            .connect(url)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self::on(client, Namespace::default()))
    }

    pub fn on(client: async_nats::Client, ns: Namespace) -> Self {
        let js = jetstream::new(client.clone());
        Self { client, js, ns }
    }

    pub fn client(&self) -> &async_nats::Client {
        &self.client
    }

    pub fn context(&self) -> &jetstream::Context {
        &self.js
    }

    pub fn namespace(&self) -> &Namespace {
        &self.ns
    }

    /// Makes every stream of [`events::STREAMS`], or brings it up to date.
    ///
    /// # Errors
    /// JetStream refused or is unreachable.
    pub async fn ensure_streams(&self) -> Result<(), String> {
        for spec in &events::STREAMS {
            self.js
                .create_or_update_stream(self.config(spec))
                .await
                .map_err(|e| format!("stream {}: {e}", spec.name))?;
        }
        Ok(())
    }

    fn config(&self, spec: &StreamSpec) -> stream::Config {
        stream::Config {
            name: self.ns.stream(spec),
            // Its events, and replays of them to one consumer (2.5).
            subjects: std::iter::once(spec.subjects.to_owned())
                .chain(spec.replays())
                .map(|s| self.ns.subject(&s))
                .collect(),
            max_age: spec.max_age,
            max_bytes: spec.max_bytes,
            storage: stream::StorageType::File,
            discard: stream::DiscardPolicy::Old,
            retention: stream::RetentionPolicy::Limits,
            duplicate_window: events::DUPLICATE_WINDOW,
            num_replicas: 1,
            allow_direct: true,
            ..stream::Config::default()
        }
    }

    /// The stream `spec` (made if need be).
    ///
    /// # Errors
    /// JetStream refused or is unreachable.
    pub async fn stream(&self, spec: &StreamSpec) -> Result<stream::Stream, String> {
        self.js
            .get_or_create_stream(self.config(spec))
            .await
            .map_err(|e| format!("stream {}: {e}", spec.name))
    }

    /// Publishes `batch` in order, pipelined: how many of its first events
    /// JetStream has (0 to all), and why it stopped short.
    pub async fn publish(&self, batch: &[Stored]) -> (usize, Option<String>) {
        let mut sent = Vec::with_capacity(batch.len());
        let mut failed = None;
        for event in batch {
            let mut headers = HeaderMap::new();
            headers.insert(NATS_MESSAGE_ID, event.id.to_string());
            match self
                .js
                .publish_with_headers(
                    self.ns.subject(&event.subject),
                    headers,
                    Bytes::from(event.payload.clone()),
                )
                .await
            {
                Ok(ack) => sent.push(ack),
                Err(e) => {
                    failed = Some(format!("publishing {}: {e}", event.subject));
                    break;
                }
            }
        }
        // Counted up to the first ack that fails: after it, JetStream may
        // have some and not others, and the caller resends from there.
        let mut acked = 0;
        let mut whole = true;
        for ack in sent {
            match ack.await {
                Ok(_) if whole => acked += 1,
                Ok(_) => {}
                Err(e) => {
                    whole = false;
                    failed.get_or_insert_with(|| format!("ack: {e}"));
                }
            }
        }
        (acked, failed)
    }
}
