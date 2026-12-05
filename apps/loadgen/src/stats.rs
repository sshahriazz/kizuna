//! Latency histograms (HdrHistogram, microseconds, 3 significant figures)
//! shared by thousands of session tasks: a few shards behind their own
//! locks, so recording never waits long, merged when the run ends.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use hdrhistogram::Histogram;
use serde::Serialize;

/// Shards per histogram (a session records into `index % SHARDS`).
const SHARDS: usize = 32;
/// The longest latency tracked: 2 minutes (longer ones count as this).
const MAX_MICROS: u64 = 120_000_000;

fn empty() -> Histogram<u64> {
    // 1 µs to 2 min at 3 significant figures: fixed bounds, so a value can
    // never fail to record (saturating at the top).
    Histogram::new_with_bounds(1, MAX_MICROS, 3).unwrap_or_else(|_| unreachable!())
}

/// One latency distribution, recorded from many tasks.
pub struct Latencies {
    shards: Vec<Mutex<Histogram<u64>>>,
}

impl Default for Latencies {
    fn default() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::new(empty())).collect(),
        }
    }
}

impl Latencies {
    /// Records `latency` from task `index`.
    pub fn record(&self, index: usize, latency: Duration) {
        let micros = u64::try_from(latency.as_micros()).unwrap_or(u64::MAX);
        self.shards[index % SHARDS]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .saturating_record(micros.max(1));
    }

    /// Every shard in one histogram.
    #[must_use]
    pub fn merged(&self) -> Histogram<u64> {
        let mut all = empty();
        for shard in &self.shards {
            let shard = shard.lock().unwrap_or_else(PoisonError::into_inner);
            // Same bounds on both sides: adding can't fail.
            let _ = all.add(&*shard);
        }
        all
    }
}

/// A distribution in milliseconds, as reported.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Summary {
    pub count: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub max_ms: f64,
    pub mean_ms: f64,
}

/// Microseconds as milliseconds.
#[allow(clippy::cast_precision_loss)] // latencies are far below 2^52 µs
fn ms(micros: u64) -> f64 {
    micros as f64 / 1_000.0
}

impl Summary {
    #[must_use]
    pub fn of(h: &Histogram<u64>) -> Self {
        if h.is_empty() {
            return Self {
                count: 0,
                p50_ms: 0.0,
                p95_ms: 0.0,
                p99_ms: 0.0,
                p999_ms: 0.0,
                max_ms: 0.0,
                mean_ms: 0.0,
            };
        }
        Self {
            count: h.len(),
            p50_ms: ms(h.value_at_quantile(0.50)),
            p95_ms: ms(h.value_at_quantile(0.95)),
            p99_ms: ms(h.value_at_quantile(0.99)),
            p999_ms: ms(h.value_at_quantile(0.999)),
            max_ms: ms(h.max()),
            mean_ms: h.mean() / 1_000.0,
        }
    }
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "p50 {:.2} ms · p95 {:.2} ms · p99 {:.2} ms · max {:.2} ms ({} samples)",
            self.p50_ms, self.p95_ms, self.p99_ms, self.max_ms, self.count
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shards_merge_into_one_distribution() {
        let l = Latencies::default();
        for i in 0..1_000_u64 {
            l.record(usize::try_from(i).unwrap(), Duration::from_micros(i + 1));
        }
        l.record(0, Duration::from_secs(600));
        let s = Summary::of(&l.merged());
        assert_eq!(s.count, 1_001);
        assert!((s.p50_ms - 0.5).abs() < 0.01, "{s:?}");
        assert!((s.p99_ms - 0.99).abs() < 0.01, "{s:?}");
        assert!(s.max_ms >= 119_000.0, "saturates at the top: {s:?}");
        assert_eq!(Summary::of(&empty()).count, 0);
    }
}
