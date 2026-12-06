//! Access metrics (OpenTelemetry → OpenObserve), read by the Authorization
//! dashboard (`deploy/openobserve/dashboards/authz.json`):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.authz.outbox.pending` | gauge: relationship changes committed, not yet in SpiceDB | |
//! | `kizuna.authz.relay.applied` | counter: changes applied to SpiceDB | |
//! | `kizuna.authz.decisions` | counter | `source` (`cache`, `spicedb`, `stale`, `revoked`, `unavailable`) |
//! | `kizuna.authz.spicedb.duration` | histogram (s) | `call` |
//! | `kizuna.authz.spicedb.busy` | counter: reads answered "busy" after waiting their turn too long | `call` |
//! | `kizuna.authz.reconcile.fixed` | counter: relationships the reconcile repaired | `op` (`touch`, `delete`) |
//! | `kizuna.authz.watch.gaps` | counter: Watch couldn't resume (whole cache dropped) | |
//!
//! Attribute values come from code, never ids or user data.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Histogram};

/// Every metric above, by name (the dashboard is checked against it).
pub const METRICS: [&str; 7] = [
    "kizuna.authz.outbox.pending",
    "kizuna.authz.relay.applied",
    "kizuna.authz.decisions",
    "kizuna.authz.spicedb.duration",
    "kizuna.authz.spicedb.busy",
    "kizuna.authz.reconcile.fixed",
    "kizuna.authz.watch.gaps",
];

struct Instruments {
    pending: Gauge<u64>,
    applied: Counter<u64>,
    decisions: Counter<u64>,
    duration: Histogram<f64>,
    busy: Counter<u64>,
    fixed: Counter<u64>,
    gaps: Counter<u64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = opentelemetry::global::meter("kizuna");
        Instruments {
            pending: m
                .u64_gauge("kizuna.authz.outbox.pending")
                .with_description("Relationship changes committed in Postgres, not yet in SpiceDB")
                .build(),
            applied: m
                .u64_counter("kizuna.authz.relay.applied")
                .with_description("Relationship changes the relay applied to SpiceDB")
                .build(),
            decisions: m
                .u64_counter("kizuna.authz.decisions")
                .with_description("Permission decisions, by where the answer came from")
                .build(),
            duration: m
                .f64_histogram("kizuna.authz.spicedb.duration")
                .with_unit("s")
                .with_description("Time a SpiceDB call took")
                .with_boundaries(vec![
                    0.000_5, 0.001, 0.002_5, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5,
                ])
                .build(),
            busy: m
                .u64_counter("kizuna.authz.spicedb.busy")
                .with_description(
                    "SpiceDB reads answered busy: they waited too long for a turn (SpiceDB overloaded)",
                )
                .build(),
            fixed: m
                .u64_counter("kizuna.authz.reconcile.fixed")
                .with_description("Relationships the reconcile found wrong in SpiceDB and repaired")
                .build(),
            gaps: m
                .u64_counter("kizuna.authz.watch.gaps")
                .with_description(
                    "Watch couldn't resume where it stopped; every cached decision was dropped",
                )
                .build(),
        }
    })
}

pub(crate) fn pending(n: u64) {
    instruments().pending.record(n, &[]);
}

pub(crate) fn applied(n: u64) {
    instruments().applied.add(n, &[]);
}

pub(crate) fn decision(source: &'static str) {
    instruments()
        .decisions
        .add(1, &[KeyValue::new("source", source)]);
}

pub(crate) fn spicedb_call(call: &'static str, took: Duration) {
    instruments()
        .duration
        .record(took.as_secs_f64(), &[KeyValue::new("call", call)]);
}

pub(crate) fn spicedb_busy(call: &'static str) {
    instruments().busy.add(1, &[KeyValue::new("call", call)]);
}

pub(crate) fn fixed(op: &'static str, n: u64) {
    instruments().fixed.add(n, &[KeyValue::new("op", op)]);
}

pub(crate) fn watch_gap() {
    instruments().gaps.add(1, &[]);
}
