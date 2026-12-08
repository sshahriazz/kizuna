//! Contract for the event bus (slice 2.5; docs/03 §9, ADRs 032, 033): the
//! envelope every domain event travels in (`proto/kizuna/events/v1`), the
//! subjects it is published on and the JetStream streams that keep them.
//! Internal to the server: never sent to the apps.

/// Generated from `proto/kizuna/events/v1/events.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.events.v1.rs"));
}

use std::time::Duration;

pub use generated::{AuthorErased, DataClass, EventEnvelope, MessageChange, MessageChanged};
pub use prost::Message;

/// Messaging subjects carry a partition token (`p0` … `p63`), so a
/// channel's events stay in order on one partition while consumers scale
/// out over the rest.
pub const PARTITIONS: u64 = 64;

/// The partition of the aggregate `id` (16 bytes; anything else is
/// partition 0): its last 8 bytes, the random part of a UUIDv7, modulo
/// [`PARTITIONS`].
#[must_use]
pub fn partition(id: &[u8]) -> u64 {
    match <[u8; 8]>::try_from(id.get(8..16).unwrap_or_default()) {
        Ok(tail) => u64::from_be_bytes(tail) % PARTITIONS,
        Err(_) => 0,
    }
}

/// The subject of event `name` of `context` (`evt.directory.member_joined`).
#[must_use]
pub fn subject(context: &str, name: &str) -> String {
    format!("evt.{context}.{name}")
}

/// The subject of messaging event `name` about channel `channel`
/// (`evt.messaging.p7.message_created`).
#[must_use]
pub fn messaging_subject(channel: &[u8], name: &str) -> String {
    format!("evt.messaging.p{}.{name}", partition(channel))
}

/// Messaging's one event name (12.2): a message posted or changed
/// ([`MessageChanged`]); the envelope's `type` is `messaging.` and this.
pub const MESSAGE_CHANGED: &str = "message_changed";

/// Messaging's event of an erased person (14.2, [`AuthorErased`]): their
/// messages leave search. Its subject is partitioned by the person's id.
pub const AUTHOR_ERASED: &str = "author_erased";

/// Where a consumer's poison events go: `dlq.{consumer}.{subject}`.
#[must_use]
pub fn dead_letter_subject(consumer: &str, subject: &str) -> String {
    format!("dlq.{consumer}.{subject}")
}

/// A dead letter replayed to `consumer` alone: `rpl.{consumer}.{subject}`
/// (follow-up of 2.5). The stream of `subject` keeps it (see
/// [`StreamSpec::replays`]) and only `consumer`'s filter takes it, so the
/// other consumers of that stream don't get the event again.
#[must_use]
pub fn replay_subject(consumer: &str, subject: &str) -> String {
    format!("{REPLAY}.{consumer}.{subject}")
}

/// A replay's consumer and original subject; `None`: not a replay.
#[must_use]
pub fn replayed(subject: &str) -> Option<(&str, &str)> {
    let rest = subject.strip_prefix(REPLAY)?.strip_prefix('.')?;
    let (consumer, original) = rest.split_once('.')?;
    (!consumer.is_empty() && stream_of(original).is_some()).then_some((consumer, original))
}

/// Whether `name` can be a consumer's name: one subject token, so its
/// replays' subjects say whose they are.
#[must_use]
pub fn is_consumer_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

const REPLAY: &str = "rpl";

/// One JetStream stream (docs/03 §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSpec {
    pub name: &'static str,
    /// Its subjects (one wildcard pattern).
    pub subjects: &'static str,
    pub max_age: Duration,
    pub max_bytes: i64,
}

impl StreamSpec {
    /// The subjects of replays to one consumer this stream keeps besides
    /// its own (`rpl.*.evt.messaging.>`); `None` for the DLQ.
    #[must_use]
    pub fn replays(&self) -> Option<String> {
        self.subjects
            .starts_with("evt.")
            .then(|| replay_subject("*", self.subjects))
    }
}

const MIB: i64 = 1024 * 1024;

/// Every stream the relay publishes to, and the dead letters. File
/// storage, old messages discarded first, one replica until clustering.
/// `EVT_MESSAGING` holds 1 GiB to start (the deployed NATS reserves 2 GB
/// of file store); docs/03 §9.2 sizes it from the measured daily volume.
pub const STREAMS: [StreamSpec; 7] = [
    StreamSpec {
        name: "EVT_IDENTITY",
        subjects: "evt.identity.>",
        max_age: Duration::from_secs(30 * 86_400),
        max_bytes: 64 * MIB,
    },
    StreamSpec {
        name: "EVT_DIRECTORY",
        subjects: "evt.directory.>",
        max_age: Duration::from_secs(30 * 86_400),
        max_bytes: 64 * MIB,
    },
    StreamSpec {
        name: "EVT_ACCESS",
        subjects: "evt.access.>",
        max_age: Duration::from_secs(30 * 86_400),
        max_bytes: 64 * MIB,
    },
    StreamSpec {
        name: "EVT_CONVERSATION",
        subjects: "evt.conversation.>",
        max_age: Duration::from_secs(30 * 86_400),
        max_bytes: 64 * MIB,
    },
    StreamSpec {
        name: "EVT_MESSAGING",
        subjects: "evt.messaging.>",
        max_age: Duration::from_secs(7 * 86_400),
        max_bytes: 1024 * MIB,
    },
    StreamSpec {
        name: "EVT_MEDIA",
        subjects: "evt.media.>",
        max_age: Duration::from_secs(7 * 86_400),
        max_bytes: 64 * MIB,
    },
    DLQ,
];

/// Poison events, kept 30 days (`kizuna dlq ls` / `replay`).
pub const DLQ: StreamSpec = StreamSpec {
    name: "DLQ",
    subjects: "dlq.>",
    max_age: Duration::from_secs(30 * 86_400),
    max_bytes: 64 * MIB,
};

/// The stream `subject` belongs to, if any.
#[must_use]
pub fn stream_of(subject: &str) -> Option<&'static StreamSpec> {
    STREAMS
        .iter()
        .find(|s| subject.starts_with(s.subjects.trim_end_matches('>')))
}

/// The `EVT_MESSAGING` stream (search's indexer reads it, 12.2).
#[must_use]
pub fn messaging_stream() -> &'static StreamSpec {
    &STREAMS[4]
}

/// How long JetStream drops a republished event (same `Nats-Msg-Id`): a
/// relay that crashed between publishing and saving its cursor is back
/// well within it.
pub const DUPLICATE_WINDOW: Duration = Duration::from_secs(10 * 60);

/// A consumer gets an event this many times before it goes to the DLQ.
pub const MAX_DELIVER: i64 = 10;

/// Dead-letter headers: the consumer, the original subject, why it failed.
pub const DLQ_CONSUMER: &str = "Kizuna-Dlq-Consumer";
pub const DLQ_SUBJECT: &str = "Kizuna-Dlq-Subject";
pub const DLQ_ERROR: &str = "Kizuna-Dlq-Error";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjects_and_partitions_are_stable() {
        let channel = [0u8, 1, 2, 3, 4, 5, 6, 7, 0, 0, 0, 0, 0, 0, 0, 65];
        assert_eq!(partition(&channel), 1);
        assert_eq!(partition(&[1, 2]), 0);
        assert_eq!(
            messaging_subject(&channel, "message_created"),
            "evt.messaging.p1.message_created"
        );
        assert_eq!(
            stream_of("evt.messaging.p1.message_created").map(|s| s.name),
            Some("EVT_MESSAGING")
        );
        assert_eq!(stream_of("dlq.search.evt.x").map(|s| s.name), Some("DLQ"));
        assert_eq!(stream_of("ops.x"), None);
        assert_eq!(messaging_stream().name, "EVT_MESSAGING");
        assert_eq!(
            dead_letter_subject("search", "evt.messaging.p1.message_created"),
            "dlq.search.evt.messaging.p1.message_created"
        );
    }

    #[test]
    fn a_replay_names_its_consumer_and_stays_in_its_stream() {
        let original = "evt.messaging.p1.message_changed";
        let replay = replay_subject("search", original);
        assert_eq!(replay, "rpl.search.evt.messaging.p1.message_changed");
        assert_eq!(replayed(&replay), Some(("search", original)));
        assert_eq!(replayed(original), None);
        assert_eq!(replayed("rpl.search.ops.x"), None, "no stream's");
        assert_eq!(replayed("rpl..evt.media.x"), None);
        assert_eq!(
            messaging_stream().replays().as_deref(),
            Some("rpl.*.evt.messaging.>")
        );
        assert_eq!(DLQ.replays(), None);
        // Every event stream keeps its replays.
        let all: Vec<String> = STREAMS.iter().filter_map(StreamSpec::replays).collect();
        assert_eq!(all.len(), STREAMS.len() - 1);
        assert!(is_consumer_name("search"));
        assert!(!is_consumer_name("a.b") && !is_consumer_name("*") && !is_consumer_name(""));
    }
}
