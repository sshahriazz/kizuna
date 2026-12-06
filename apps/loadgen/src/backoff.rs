//! Jittered exponential backoff, as the desktop waits before it tries
//! again: 100 ms, doubling each time, never past 2 s. Each wait is a
//! random part of the current step (its upper half), so sessions that
//! lost the server together don't all come back in the same instant.

use std::time::Duration;

/// The first step.
pub const FIRST: Duration = Duration::from_millis(100);
/// The longest step.
pub const MOST: Duration = Duration::from_secs(2);

/// The waits between tries of one thing.
#[derive(Debug, Clone, Default)]
pub struct Backoff {
    tries: u32,
}

impl Backoff {
    /// The wait before the next try.
    pub fn next(&mut self) -> Duration {
        let wait = delay(self.tries);
        self.tries = self.tries.saturating_add(1);
        wait
    }
}

/// The wait before try `n + 1` (`n` tries failed so far): a random time in
/// the upper half of `min(FIRST × 2ⁿ, MOST)`.
#[must_use]
pub fn delay(n: u32) -> Duration {
    let step = FIRST.saturating_mul(1_u32 << n.min(16)).min(MOST);
    let half = step / 2;
    half + half.mul_f64(fastrand::f64())
}

/// The wait before retrying something the server refused for now: what
/// it asked for (`retry_after`), or the backoff, whichever is longer.
#[must_use]
pub fn after(retry_after: Duration, n: u32) -> Duration {
    retry_after.max(delay(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_double_from_100_ms_and_stay_within_2_s() {
        for _ in 0..200 {
            let mut b = Backoff::default();
            let waits: Vec<Duration> = (0..12).map(|_| b.next()).collect();
            for (n, w) in waits.iter().enumerate() {
                let step = (FIRST * (1 << n)).min(MOST);
                assert!(*w >= step / 2 && *w <= step, "try {n}: {w:?}");
                assert!(*w >= FIRST / 2 && *w <= MOST, "try {n}: {w:?}");
            }
        }
        assert!(delay(u32::MAX) <= MOST, "no overflow, however many tries");
    }

    #[test]
    fn the_server_s_retry_after_wins_when_longer() {
        assert_eq!(
            after(Duration::from_secs(5), 0),
            Duration::from_secs(5),
            "RATE_LIMITED's retry_after_ms"
        );
        let w = after(Duration::ZERO, 3);
        assert!(w >= Duration::from_millis(400) && w <= Duration::from_millis(800));
    }
}
