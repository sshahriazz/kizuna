//! Compliance metrics (OpenTelemetry → OpenObserve), read by the
//! `kizuna-erasure-overdue` alert (`deploy/openobserve/alerts/erasure-overdue.json`):
//!
//! | Metric | Kind | Attributes |
//! |---|---|---|
//! | `kizuna.compliance.erasures.overdue` | gauge: erasures not done a day after their grace period ended | |
//!
//! Recorded by the app's hourly compliance sweep ([`erasures_overdue`]).

use std::sync::OnceLock;

use opentelemetry::metrics::Gauge;

/// Every metric above, by name (the alerts are checked against it).
pub const METRICS: [&str; 1] = ["kizuna.compliance.erasures.overdue"];

fn overdue() -> &'static Gauge<u64> {
    static OVERDUE: OnceLock<Gauge<u64>> = OnceLock::new();
    OVERDUE.get_or_init(|| {
        opentelemetry::global::meter("kizuna")
            .u64_gauge("kizuna.compliance.erasures.overdue")
            .with_description(
                "Account erasures not carried out a day after their grace period ended (a job that gave up)",
            )
            .build()
    })
}

/// How many erasures are overdue now ([`crate::Compliance::overdue_erasures`]).
pub fn erasures_overdue(n: u64) {
    overdue().record(n, &[]);
}
