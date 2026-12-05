//! Crypto metrics (OpenTelemetry → OpenObserve):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.crypto.key_cache` | counter: data-key lookups | `result` (`hit`, `miss`) |
//! | `kizuna.crypto.keys_created` | counter: new data keys written | |
//! | `kizuna.crypto.transit.calls` | counter: calls to OpenBao | `call` (`login`, `encrypt`, `decrypt`, `revoke`: a replaced token), `outcome` (`ok`, `error`; a call refused while backing off counts as an error) |
//! | `kizuna.crypto.transit.duration` | histogram (s) | `call` |
//!
//! Attribute values come from code, never ids or key material.

use std::sync::OnceLock;
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram};

/// Every metric above, by name (dashboards are checked against it).
pub const METRICS: [&str; 4] = [
    "kizuna.crypto.key_cache",
    "kizuna.crypto.keys_created",
    "kizuna.crypto.transit.calls",
    "kizuna.crypto.transit.duration",
];

struct Instruments {
    cache: Counter<u64>,
    created: Counter<u64>,
    calls: Counter<u64>,
    duration: Histogram<f64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let m = opentelemetry::global::meter("kizuna");
        Instruments {
            cache: m
                .u64_counter(METRICS[0])
                .with_description("Data-key lookups, by whether the unwrapped key was cached")
                .build(),
            created: m
                .u64_counter(METRICS[1])
                .with_description("New data keys wrapped and written")
                .build(),
            calls: m
                .u64_counter(METRICS[2])
                .with_description("Calls to OpenBao Transit, by call and outcome")
                .build(),
            duration: m
                .f64_histogram(METRICS[3])
                .with_unit("s")
                .with_description("Time an OpenBao Transit call took")
                .with_boundaries(vec![
                    0.001, 0.002_5, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0,
                ])
                .build(),
        }
    })
}

pub(crate) fn cache(hit: bool) {
    instruments().cache.add(
        1,
        &[KeyValue::new("result", if hit { "hit" } else { "miss" })],
    );
}

pub(crate) fn created() {
    instruments().created.add(1, &[]);
}

pub(crate) fn transit(call: &'static str, ok: bool, took: Duration) {
    let i = instruments();
    i.calls.add(
        1,
        &[
            KeyValue::new("call", call),
            KeyValue::new("outcome", if ok { "ok" } else { "error" }),
        ],
    );
    i.duration
        .record(took.as_secs_f64(), &[KeyValue::new("call", call)]);
}
