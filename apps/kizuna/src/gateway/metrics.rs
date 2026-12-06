//! The gateway's metrics (OpenTelemetry → OpenObserve; docs/02 §13):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.gateway.handshakes` | counter | `outcome`: welcome, update_required, refused, timeout, draining, full, panicked |
//! | `kizuna.gateway.sessions` | up-down counter: open sessions | — |
//! | `kizuna.gateway.closed` | counter | `reason`: client, idle, flood, protocol, operator, killed (chaos tooling), signed_out, draining |
//! | `kizuna.gateway.rate_limited` | counter | `class` (a command class, or `ip_connects`, `ip_sessions`) |
//! | `kizuna.messaging.sends` | counter | `outcome`: sent, replayed, invalid, refused, down, failed |
//! | `kizuna.messaging.send.duration` | histogram, seconds: a send from its command to the commit | `outcome` |
//! | `kizuna.messaging.history` | counter: pages read | `outcome`: read, invalid, refused, not_found, down, failed |
//! | `kizuna.messaging.history.duration` | histogram, seconds: a page from its command to its reply, opened | `outcome` |
//! | `kizuna.messaging.history.unreadable` | counter: messages served unreadable (key destroyed, or altered or broken) | — |
//! | `kizuna.gateway.replays` | counter: commands answered from their idempotency key (sent before) | `handler` (`ws.messaging.send_message`, …) |
//!
//! Attribute values come from code, never from the client.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, UpDownCounter};

/// Every metric above, by name.
pub const METRICS: [&str; 10] = [
    "kizuna.gateway.handshakes",
    "kizuna.gateway.sessions",
    "kizuna.gateway.closed",
    "kizuna.gateway.rate_limited",
    "kizuna.messaging.sends",
    "kizuna.messaging.send.duration",
    "kizuna.messaging.history",
    "kizuna.messaging.history.duration",
    "kizuna.messaging.history.unreadable",
    "kizuna.gateway.replays",
];

struct Instruments {
    handshakes: Counter<u64>,
    sessions: UpDownCounter<i64>,
    closed: Counter<u64>,
    rate_limited: Counter<u64>,
    sends: Counter<u64>,
    send_duration: Histogram<f64>,
    history: Counter<u64>,
    history_duration: Histogram<f64>,
    unreadable: Counter<u64>,
    replays: Counter<u64>,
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
            history: m
                .u64_counter(METRICS[6])
                .with_description("History pages read, by outcome")
                .build(),
            history_duration: m
                .f64_histogram(METRICS[7])
                .with_unit("s")
                .with_description("How long a history page took, from its command to its reply")
                .with_boundaries(vec![
                    0.002, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
                ])
                .build(),
            unreadable: m
                .u64_counter(METRICS[8])
                .with_description(
                    "Messages served unreadable: key destroyed, or the row altered or broken",
                )
                .build(),
            replays: m
                .u64_counter(METRICS[9])
                .with_description(
                    "Commands answered from their idempotency key (sent before), by handler",
                )
                .build(),
        };
        // The series exist before anything happens.
        i.sessions.add(0, &[]);
        i.unreadable.add(0, &[]);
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

/// One send and how it ended (`sent`, `replayed`, `invalid`, `refused`,
/// `down`, `failed`).
pub fn sent(outcome: &'static str, took: Duration) {
    let i = instruments();
    let attrs = [KeyValue::new("outcome", outcome)];
    i.sends.add(1, &attrs);
    i.send_duration.record(took.as_secs_f64(), &attrs);
}

/// One history page and how it ended (`read`, `invalid`, `refused`,
/// `not_found`, `down`, `failed`), and how many of its messages were
/// unreadable.
pub fn history(outcome: &'static str, took: Duration, unreadable: usize) {
    let i = instruments();
    let attrs = [KeyValue::new("outcome", outcome)];
    i.history.add(1, &attrs);
    i.history_duration.record(took.as_secs_f64(), &attrs);
    if unreadable > 0 {
        i.unreadable
            .add(u64::try_from(unreadable).unwrap_or(u64::MAX), &[]);
    }
}

/// A command answered from its idempotency key (`handler`: its handler
/// name, from code).
pub fn replayed(handler: &'static str) {
    instruments()
        .replays
        .add(1, &[KeyValue::new("handler", handler)]);
}
