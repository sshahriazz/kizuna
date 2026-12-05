//! The gateway's metrics (OpenTelemetry → OpenObserve; docs/02 §13):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.gateway.handshakes` | counter | `outcome`: welcome, update_required, refused, timeout, draining, full, panicked |
//! | `kizuna.gateway.sessions` | up-down counter: open sessions | — |
//! | `kizuna.gateway.closed` | counter | `reason`: client, idle, flood, protocol, operator, draining |
//! | `kizuna.gateway.rate_limited` | counter | `class` (a command class, or `ip_connects`, `ip_sessions`) |
//! | `kizuna.messaging.sends` | counter | `outcome`: sent, invalid, refused, down, failed |
//! | `kizuna.messaging.send.duration` | histogram, seconds: a send from its command to the commit | `outcome` |
//!
//! Attribute values come from code, never from the client.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, UpDownCounter};

/// Every metric above, by name.
pub const METRICS: [&str; 6] = [
    "kizuna.gateway.handshakes",
    "kizuna.gateway.sessions",
    "kizuna.gateway.closed",
    "kizuna.gateway.rate_limited",
    "kizuna.messaging.sends",
    "kizuna.messaging.send.duration",
];

struct Instruments {
    handshakes: Counter<u64>,
    sessions: UpDownCounter<i64>,
    closed: Counter<u64>,
    rate_limited: Counter<u64>,
    sends: Counter<u64>,
    send_duration: Histogram<f64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = opentelemetry::global::meter("kizuna");
        let i = Instruments {
            handshakes: m
                .u64_counter(METRICS[0])
                .with_description("WebSocket version handshakes, by outcome")
                .build(),
            sessions: m
                .i64_up_down_counter(METRICS[1])
                .with_description("Open WebSocket sessions on this node")
                .build(),
            closed: m
                .u64_counter(METRICS[2])
                .with_description("Sessions that ended, by reason")
                .build(),
            rate_limited: m
                .u64_counter(METRICS[3])
                .with_description("Commands or connections refused by a rate limit, by class")
                .build(),
            sends: m
                .u64_counter(METRICS[4])
                .with_description("Messages sent, by outcome")
                .build(),
            send_duration: m
                .f64_histogram(METRICS[5])
                .with_unit("s")
                .with_description("How long a send took, from its command to the commit")
                .with_boundaries(vec![
                    0.002, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
                ])
                .build(),
        };
        // The series exist before anything happens.
        i.sessions.add(0, &[]);
        i
    })
}

/// Makes the series exist at start.
pub fn init() {
    let _ = instruments();
}

pub fn handshake(outcome: &'static str) {
    instruments()
        .handshakes
        .add(1, &[KeyValue::new("outcome", outcome)]);
}

pub fn session_started() {
    instruments().sessions.add(1, &[]);
}

pub fn session_ended() {
    instruments().sessions.add(-1, &[]);
}

pub fn closed(reason: &'static str) {
    instruments()
        .closed
        .add(1, &[KeyValue::new("reason", reason)]);
}

pub fn rate_limited(class: &'static str) {
    instruments()
        .rate_limited
        .add(1, &[KeyValue::new("class", class)]);
}

/// One send and how it ended (`sent`, `invalid`, `refused`, `down`,
/// `failed`).
pub fn sent(outcome: &'static str, took: Duration) {
    let i = instruments();
    let attrs = [KeyValue::new("outcome", outcome)];
    i.sends.add(1, &attrs);
    i.send_duration.record(took.as_secs_f64(), &attrs);
}
