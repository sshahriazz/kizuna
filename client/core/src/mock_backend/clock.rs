//! The mock's wall clock: it never reads one. It counts from a fixed start
//! ([`super::MOCK_EPOCH_MS`], or [`super::MockBackend::with_wall_clock`])
//! by the times the caller passes in, unless the host hands it its own
//! clock ([`super::MockBackend::with_wall_clock_source`]).

use super::MockBackend;
use crate::time::Moment;

/// Wall time (ms since the Unix epoch) for the caller's `now`: `unix_ms`
/// at `origin`, moving on with every later `now`; or, with a `source`,
/// whatever the host's clock says.
#[derive(Debug, Clone, Copy)]
pub(super) struct WallClock {
    /// The first `now` seen (`new`'s, or the first command's).
    pub(super) origin: Option<Moment>,
    /// The wall time at `origin`.
    pub(super) unix_ms: i64,
    /// The host's wall clock, read at each command instead of counting
    /// (the app: its monotonic clock, which `now` comes from, stops while the computer sleeps,
    /// so counting would fall behind real dates).
    pub(super) source: Option<fn() -> i64>,
}

impl WallClock {
    /// The wall time at `now`; the first `now` seen becomes the origin. A
    /// `now` before the origin reads as the origin. With a `source`, the
    /// source's answer.
    pub(super) fn at(&mut self, now: Moment) -> i64 {
        let origin = *self.origin.get_or_insert(now);
        if let Some(read) = self.source {
            return read();
        }
        let since = now.as_millis().saturating_sub(origin.as_millis());
        self.unix_ms
            .saturating_add(i64::try_from(since).unwrap_or(i64::MAX))
    }
}

impl MockBackend {
    /// The wall time (ms since the Unix epoch) at the mock's first
    /// moment: the `now` given to [`MockBackend::new`], or the first one a
    /// command arrives with. Later times move on from it by the caller's
    /// `now`. Without it, [`super::MOCK_EPOCH_MS`].
    #[must_use]
    pub fn with_wall_clock(mut self, unix_ms: i64) -> Self {
        self.clock.unix_ms = unix_ms;
        self.now_ms = unix_ms;
        self
    }

    /// Wall times read from the host's clock (`read`: ms since the Unix
    /// epoch) once per command, instead of counted from the caller's
    /// `now`: the app, whose monotonic clock stops while the computer
    /// sleeps. The mock itself still reads no clock; tests leave this out
    /// and stay deterministic.
    #[must_use]
    pub fn with_wall_clock_source(mut self, read: fn() -> i64) -> Self {
        self.clock.source = Some(read);
        self
    }
}
