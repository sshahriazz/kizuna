//! The mock's wall clock: it never reads one. It counts from a fixed start
//! ([`super::MOCK_EPOCH_MS`], or [`super::MockBackend::with_wall_clock`])
//! by the times the caller passes in.

use std::time::Instant;

/// Wall time (ms since the Unix epoch) for the caller's `now`: `unix_ms`
/// at `origin`, moving on with every later `now`.
///
/// C6 replaces `Instant` here with the portable time type.
#[derive(Debug, Clone, Copy)]
pub(super) struct WallClock {
    /// The first `now` seen (`new`'s, or the first command's).
    pub(super) origin: Option<Instant>,
    /// The wall time at `origin`.
    pub(super) unix_ms: i64,
}

impl WallClock {
    /// The wall time at `now`; the first `now` seen becomes the origin. A
    /// `now` before the origin reads as the origin.
    pub(super) fn at(&mut self, now: Instant) -> i64 {
        let origin = *self.origin.get_or_insert(now);
        let since = now.saturating_duration_since(origin).as_millis();
        self.unix_ms
            .saturating_add(i64::try_from(since).unwrap_or(i64::MAX))
    }
}
