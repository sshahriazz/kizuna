//! Jobs metrics (OpenTelemetry → OpenObserve), read by the Jobs dashboard
//! (`deploy/openobserve/dashboards/jobs.json`) and its failure alert:
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.jobs.count` | gauge: jobs in the table | `queue`, `state` |
//! | `kizuna.jobs.finished` | counter: attempts that ended | `queue`, `kind`, `outcome` (`completed`, `retried`, `discarded`, `lost`, `cancelled`) |
//! | `kizuna.jobs.duration` | histogram (s): one attempt | `queue`, `kind` |
//! | `kizuna.jobs.lag` | histogram (s): due until claimed | `queue` |
//!
//! Attribute values come from code (queue and kind names, states), never
//! ids or user data: a name the code doesn't know shows as `other`.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Histogram};

/// Every metric above, by name (the dashboard is checked against it).
pub const METRICS: [&str; 4] = [
    "kizuna.jobs.count",
    "kizuna.jobs.finished",
    "kizuna.jobs.duration",
    "kizuna.jobs.lag",
];

/// The states a job can be in.
pub(crate) const STATES: [&str; 5] = [
    "available",
    "running",
    "completed",
    "discarded",
    "cancelled",
];

struct Instruments {
    count: Gauge<u64>,
    finished: Counter<u64>,
    duration: Histogram<f64>,
    lag: Histogram<f64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = opentelemetry::global::meter("kizuna");
        Instruments {
            count: m
                .u64_gauge("kizuna.jobs.count")
                .with_description("Jobs in the queue table, by queue and state")
                .build(),
            finished: m
                .u64_counter("kizuna.jobs.finished")
                .with_description(
                    "Job attempts that ended: completed, retried, discarded, lost (its node stopped) or cancelled",
                )
                .build(),
            duration: m
                .f64_histogram("kizuna.jobs.duration")
                .with_unit("s")
                .with_description("Time one job attempt ran")
                .with_boundaries(vec![
                    0.001, 0.005, 0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0, 300.0,
                ])
                .build(),
            lag: m
                .f64_histogram("kizuna.jobs.lag")
                .with_unit("s")
                .with_description("Time from a job's due time until a worker claimed it")
                .with_boundaries(vec![
                    0.005, 0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0, 300.0,
                ])
                .build(),
        }
    })
}

/// `name` if it is one of `known`, else `other`.
pub(crate) fn known(name: &str, known: &[&'static str]) -> &'static str {
    known
        .iter()
        .find(|k| **k == name)
        .copied()
        .unwrap_or("other")
}

pub(crate) fn count(queue: &'static str, state: &'static str, n: u64) {
    instruments().count.record(
        n,
        &[KeyValue::new("queue", queue), KeyValue::new("state", state)],
    );
}

pub(crate) fn finished(queue: &'static str, kind: &'static str, outcome: &'static str) {
    instruments().finished.add(
        1,
        &[
            KeyValue::new("queue", queue),
            KeyValue::new("kind", kind),
            KeyValue::new("outcome", outcome),
        ],
    );
}

pub(crate) fn duration(queue: &'static str, kind: &'static str, took: Duration) {
    instruments().duration.record(
        took.as_secs_f64(),
        &[KeyValue::new("queue", queue), KeyValue::new("kind", kind)],
    );
}

pub(crate) fn lag(queue: &'static str, lag_ms: i64) {
    #[allow(clippy::cast_precision_loss)] // ms of lag: far below 2^52
    let secs = lag_ms.max(0) as f64 / 1000.0;
    instruments()
        .lag
        .record(secs, &[KeyValue::new("queue", queue)]);
}
