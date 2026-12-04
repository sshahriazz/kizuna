//! The kernel's metrics (OpenTelemetry → OTLP → OpenObserve; docs/02 §13),
//! read by the Runtime dashboard (`deploy/openobserve/dashboards/runtime.json`):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.task.restarts` | counter | `task` |
//! | `kizuna.task.down` | counter (the alert) | `task` |
//! | `kizuna.task.up` | gauge: 1 running or restarting, 0 down (a stopped task is not reported, so a deploy never reads as down) | `task` |
//! | `kizuna.queue.depth` | gauge | `queue` |
//! | `kizuna.queue.rejected` | counter | `queue` |
//! | `kizuna.breaker.state` | gauge: 0 closed, 1 half-open, 2 open | `dependency` |
//! | `kizuna.breaker.transitions` | counter | `dependency`, `to` |
//! | `kizuna.handler.duration` | histogram (s) | `handler` |
//! | `kizuna.handler.slow` | counter | `handler`, `level` (`warn` > 10 ms, `slow` > 250 ms) |
//! | `kizuna.handler.panics` | counter | `handler` |
//! | `kizuna.hub.subscribers` | gauge | `hub` |
//! | `kizuna.hub.dropped` | counter | `hub` |
//!
//! Attribute values are names from code or route templates (bounded), never
//! ids or user data. A task's counters start at 0 when it is registered, so
//! their series (and the alert on `kizuna.task.down`) exist before anything
//! fails.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, Meter};

use crate::breaker::BreakerState;
use crate::handler::Speed;
use crate::tree::{TaskState, Tree};

/// Every metric above, by name (dashboards and alerts are checked against it).
pub const METRICS: [&str; 12] = [
    "kizuna.task.restarts",
    "kizuna.task.down",
    "kizuna.task.up",
    "kizuna.queue.depth",
    "kizuna.queue.rejected",
    "kizuna.breaker.state",
    "kizuna.breaker.transitions",
    "kizuna.handler.duration",
    "kizuna.handler.slow",
    "kizuna.handler.panics",
    "kizuna.hub.subscribers",
    "kizuna.hub.dropped",
];

fn meter() -> Meter {
    opentelemetry::global::meter("kizuna")
}

struct Instruments {
    restarts: Counter<u64>,
    down: Counter<u64>,
    rejected: Counter<u64>,
    transitions: Counter<u64>,
    duration: Histogram<f64>,
    slow: Counter<u64>,
    panics: Counter<u64>,
    dropped: Counter<u64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = meter();
        Instruments {
            restarts: m
                .u64_counter("kizuna.task.restarts")
                .with_description("Restarts of a long-lived task after a panic")
                .build(),
            down: m
                .u64_counter("kizuna.task.down")
                .with_description("A long-lived task failed past its restart limit and stays down")
                .build(),
            rejected: m
                .u64_counter("kizuna.queue.rejected")
                .with_description("Sends refused because a bounded queue was full")
                .build(),
            transitions: m
                .u64_counter("kizuna.breaker.transitions")
                .with_description("Circuit breaker state changes")
                .build(),
            duration: m
                .f64_histogram("kizuna.handler.duration")
                .with_unit("s")
                .with_description("Time spent in a request handler")
                .with_boundaries(vec![
                    0.000_5, 0.001, 0.002_5, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
                ])
                .build(),
            slow: m
                .u64_counter("kizuna.handler.slow")
                .with_description("Handlers over 10 ms (level warn) or 250 ms (level slow)")
                .build(),
            panics: m
                .u64_counter("kizuna.handler.panics")
                .with_description("Handlers that panicked (the request failed, nothing else)")
                .build(),
            dropped: m
                .u64_counter("kizuna.hub.dropped")
                .with_description("Broadcast messages a full subscriber queue refused")
                .build(),
        }
    })
}

/// A task was registered: its counters start at 0.
pub(crate) fn task_registered(task: &str) {
    let i = instruments();
    let attrs = [KeyValue::new("task", task.to_owned())];
    i.restarts.add(0, &attrs);
    i.down.add(0, &attrs);
}

pub(crate) fn task_restarted(task: &str) {
    instruments()
        .restarts
        .add(1, &[KeyValue::new("task", task.to_owned())]);
}

pub(crate) fn task_down(task: &str) {
    instruments()
        .down
        .add(1, &[KeyValue::new("task", task.to_owned())]);
}

pub(crate) fn queue_rejected(queue: &'static str) {
    instruments()
        .rejected
        .add(1, &[KeyValue::new("queue", queue)]);
}

pub(crate) fn breaker_transition(dependency: &'static str, _from: BreakerState, to: BreakerState) {
    instruments().transitions.add(
        1,
        &[
            KeyValue::new("dependency", dependency),
            KeyValue::new("to", to.as_str()),
        ],
    );
}

pub(crate) fn handler_ran(handler: &str, elapsed: Duration, speed: Speed) {
    let i = instruments();
    let handler = handler.to_owned();
    i.duration.record(
        elapsed.as_secs_f64(),
        &[KeyValue::new("handler", handler.clone())],
    );
    let level = match speed {
        Speed::Ok => return,
        Speed::Slow => "warn",
        Speed::VerySlow => "slow",
    };
    i.slow.add(
        1,
        &[
            KeyValue::new("handler", handler),
            KeyValue::new("level", level),
        ],
    );
}

pub(crate) fn handler_panicked(handler: &str) {
    instruments()
        .panics
        .add(1, &[KeyValue::new("handler", handler.to_owned())]);
}

pub(crate) fn hub_dropped(hub: &'static str, n: u64) {
    instruments().dropped.add(n, &[KeyValue::new("hub", hub)]);
}

/// Exports `tree`'s live state as gauges, read at each metrics push.
pub(crate) fn observe(tree: &Tree) {
    let m = meter();
    let t = tree.clone();
    let _ = m
        .i64_observable_gauge("kizuna.task.up")
        .with_description("1 while a long-lived task runs (or restarts); 0 when down")
        .with_callback(move |o| {
            for task in t.snapshot().tasks {
                if task.state == TaskState::Stopped {
                    continue;
                }
                let up = task.state != TaskState::Down;
                o.observe(i64::from(up), &[KeyValue::new("task", task.name)]);
            }
        })
        .build();
    let t = tree.clone();
    let _ = m
        .u64_observable_gauge("kizuna.queue.depth")
        .with_description("Items waiting in a bounded queue")
        .with_callback(move |o| {
            for q in t.snapshot().queues {
                o.observe(q.depth as u64, &[KeyValue::new("queue", q.name)]);
            }
        })
        .build();
    let t = tree.clone();
    let _ = m
        .i64_observable_gauge("kizuna.breaker.state")
        .with_description("Circuit breaker per dependency: 0 closed, 1 half-open, 2 open")
        .with_callback(move |o| {
            for b in t.snapshot().breakers {
                o.observe(b.state.level(), &[KeyValue::new("dependency", b.name)]);
            }
        })
        .build();
    let t = tree.clone();
    let _ = m
        .u64_observable_gauge("kizuna.hub.subscribers")
        .with_description("Subscribers of a broadcast hub")
        .with_callback(move |o| {
            for h in t.snapshot().hubs {
                o.observe(h.subscribers as u64, &[KeyValue::new("hub", h.name)]);
            }
        })
        .build();
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_matches_the_table_and_the_instruments() {
        let source = include_str!("metrics.rs");
        let table: Vec<&str> = source
            .lines()
            .filter_map(|l| l.strip_prefix("//! | `kizuna."))
            .map(|l| l.split('`').next().unwrap_or_default())
            .collect();
        let listed: Vec<String> = super::METRICS
            .iter()
            .map(|m| m.trim_start_matches("kizuna.").to_owned())
            .collect();
        assert_eq!(table, listed);
        for name in super::METRICS {
            let built = [
                format!("_counter(\"{name}\")"),
                format!("_histogram(\"{name}\")"),
                format!("_gauge(\"{name}\")"),
            ];
            assert!(
                built.iter().any(|b| source.contains(b.as_str())),
                "{name} is listed but no instrument is built with that name"
            );
        }
    }
}
