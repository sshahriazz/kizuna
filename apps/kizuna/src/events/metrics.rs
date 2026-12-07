//! Event bus metrics (OpenTelemetry → OpenObserve), read by the Events
//! dashboard (`deploy/openobserve/dashboards/events.json`) and its lag
//! alert:
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.events.relay.relayed` | counter: events relayed to JetStream | |
//! | `kizuna.events.relay.unroutable` | counter: events no stream takes (skipped; a writer's bug) | |
//! | `kizuna.events.outbox.behind` | gauge: outbox events after a reader's cursor | `consumer` |
//! | `kizuna.events.outbox.lag` | gauge (s): age of the oldest of them | `consumer` |
//! | `kizuna.events.consumer.pending` | gauge: events a JetStream consumer hasn't acked | `consumer` |
//! | `kizuna.events.consumer.handled` | counter: events handled | `consumer`, `outcome` (`ok`, `retry`, `dead`) |
//! | `kizuna.events.dlq.messages` | gauge: dead letters kept | |
//!
//! Attribute values come from code (consumer names), never ids or user
//! data.

use std::sync::OnceLock;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge};

/// Every metric above, by name (the dashboard is checked against it).
pub const METRICS: [&str; 7] = [
    "kizuna.events.relay.relayed",
    "kizuna.events.relay.unroutable",
    "kizuna.events.outbox.behind",
    "kizuna.events.outbox.lag",
    "kizuna.events.consumer.pending",
    "kizuna.events.consumer.handled",
    "kizuna.events.dlq.messages",
];

struct Instruments {
    relayed: Counter<u64>,
    unroutable: Counter<u64>,
    behind: Gauge<u64>,
    lag: Gauge<f64>,
    pending: Gauge<u64>,
    #[allow(dead_code)]
    handled: Counter<u64>,
    dlq: Gauge<u64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = opentelemetry::global::meter("kizuna");
        Instruments {
            relayed: m
                .u64_counter(METRICS[0])
                .with_description("Events relayed from the outbox to JetStream")
                .build(),
            unroutable: m
                .u64_counter(METRICS[1])
                .with_description("Outbox events no stream takes (skipped)")
                .build(),
            behind: m
                .u64_gauge(METRICS[2])
                .with_description("Outbox events after a reader's cursor")
                .build(),
            lag: m
                .f64_gauge(METRICS[3])
                .with_description("Age of the oldest outbox event a reader hasn't handled")
                .with_unit("s")
                .build(),
            pending: m
                .u64_gauge(METRICS[4])
                .with_description("Events a JetStream consumer hasn't acked")
                .build(),
            handled: m
                .u64_counter(METRICS[5])
                .with_description("Events JetStream consumers handled, by outcome")
                .build(),
            dlq: m
                .u64_gauge(METRICS[6])
                .with_description("Dead letters kept in the DLQ stream")
                .build(),
        }
    })
}

pub fn relayed(n: u64) {
    instruments().relayed.add(n, &[]);
}

pub fn unroutable() {
    instruments().unroutable.add(1, &[]);
}

/// A reader of the outbox: how many events behind, and the oldest's age.
pub fn outbox(consumer: &str, behind: u64, lag_s: f64) {
    let attrs = [KeyValue::new("consumer", consumer.to_owned())];
    instruments().behind.record(behind, &attrs);
    instruments().lag.record(lag_s, &attrs);
}

pub fn pending(consumer: &str, n: u64) {
    instruments()
        .pending
        .record(n, &[KeyValue::new("consumer", consumer.to_owned())]);
}

#[allow(dead_code)]
pub fn handled(consumer: &'static str, outcome: &'static str) {
    instruments().handled.add(
        1,
        &[
            KeyValue::new("consumer", consumer),
            KeyValue::new("outcome", outcome),
        ],
    );
}

pub fn dead_letters(n: u64) {
    instruments().dlq.record(n, &[]);
}
