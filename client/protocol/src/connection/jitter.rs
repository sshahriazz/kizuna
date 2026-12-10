//! The connection's waits: full-jitter backoff, the spread of a
//! `Control.Reconnect`, and HTTP 429's `Retry-After` (docs/02 §9.3).
//!
//! Random, so clients told together don't come back together; seeded by
//! the host ([`Entropy`](super::Entropy)), since portable code has no
//! source of its own, and so a test's waits are the same every run.

use std::time::Duration;

/// The first reconnect waits up to twice this; each attempt doubles it…
pub const BACKOFF_BASE: Duration = Duration::from_millis(250);
/// …up to this.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);

/// A small seeded generator (SplitMix64): fast, and plenty for spreading
/// waits. Never for secrets.
#[derive(Debug, Clone)]
pub(super) struct Jitter(u64);

impl Jitter {
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..=max` (Lemire's multiply-shift; its bias is far
    /// below anything a wait can show).
    fn up_to(&mut self, max: u64) -> u64 {
        let raw = self.next();
        match max.checked_add(1) {
            None => raw,
            Some(span) => {
                let scaled = (u128::from(raw) * u128::from(span)) >> 64;
                u64::try_from(scaled).unwrap_or(max)
            }
        }
    }

    /// Full jitter: a random wait up to [`BACKOFF_BASE`] × 2^attempt,
    /// capped at [`BACKOFF_MAX`].
    pub(super) fn backoff(&mut self, attempt: u32) -> Duration {
        Duration::from_millis(self.up_to(millis(backoff_ceiling(attempt))))
    }

    /// A random part of `after_ms`, so clients told together don't return
    /// together.
    pub(super) fn spread(&mut self, after_ms: u32) -> Duration {
        Duration::from_millis(self.up_to(u64::from(after_ms)))
    }

    /// HTTP 429's `Retry-After` (whole seconds; missing or unreadable is
    /// one, more than [`BACKOFF_MAX`] is that), plus up to a second of
    /// jitter.
    pub(super) fn retry_after(&mut self, header: Option<&str>) -> Duration {
        let seconds = header
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(1)
            .min(millis(BACKOFF_MAX) / 1000);
        Duration::from_secs(seconds) + Duration::from_millis(self.up_to(999))
    }
}

/// The most [`Jitter::backoff`] waits after `attempt` failures.
#[must_use]
pub fn backoff_ceiling(attempt: u32) -> Duration {
    BACKOFF_BASE
        .saturating_mul(1 << attempt.min(16))
        .min(BACKOFF_MAX)
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_is_jittered_and_capped() {
        let mut jitter = Jitter::new(7);
        for attempt in [1, 2, 5, 30, u32::MAX] {
            let ceiling = backoff_ceiling(attempt);
            for _ in 0..200 {
                assert!(jitter.backoff(attempt) <= ceiling);
            }
        }
        assert_eq!(backoff_ceiling(1), Duration::from_millis(500));
        assert_eq!(backoff_ceiling(6), Duration::from_millis(16_000));
        assert_eq!(backoff_ceiling(7), BACKOFF_MAX);
        let spread_out: std::collections::HashSet<_> = (0..20).map(|_| jitter.backoff(8)).collect();
        assert!(spread_out.len() > 1, "clients don't all come back at once");
    }

    #[test]
    fn the_same_seed_gives_the_same_waits() {
        let waits = |seed| {
            let mut jitter = Jitter::new(seed);
            (1..=8).map(|a| jitter.backoff(a)).collect::<Vec<_>>()
        };
        assert_eq!(waits(42), waits(42));
        assert_ne!(waits(42), waits(43));
    }

    #[test]
    fn up_to_covers_its_range_and_never_passes_it() {
        let mut jitter = Jitter::new(1);
        let seen: std::collections::BTreeSet<_> = (0..500).map(|_| jitter.up_to(3)).collect();
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(jitter.up_to(0), 0);
        let _ = jitter.up_to(u64::MAX);
    }

    #[test]
    fn spread_and_retry_after_stay_in_their_windows() {
        let mut jitter = Jitter::new(9);
        for _ in 0..200 {
            assert!(jitter.spread(50) <= Duration::from_millis(50));
            let busy = jitter.retry_after(Some(" 3 "));
            assert!(busy >= Duration::from_secs(3) && busy < Duration::from_secs(4));
        }
        assert_eq!(jitter.spread(0), Duration::ZERO);
        for missing in [None, Some("soon"), Some("")] {
            let wait = jitter.retry_after(missing);
            assert!(wait >= Duration::from_secs(1) && wait < Duration::from_secs(2));
        }
        let capped = jitter.retry_after(Some("86400"));
        assert!(capped >= Duration::from_secs(30) && capped < Duration::from_secs(31));
    }
}
