//! The desktop's clock, turned into the portable crates' time (ADR 038,
//! plan step C3.1): a [`Moment`] is whole milliseconds since an origin
//! `Instant` the host picks. The conversion happens here, at the edge;
//! the portable crates never see an `Instant`.

use std::time::Instant;

use kizuna_client_core::time::Moment;

/// A monotonic clock counting [`Moment`]s from `origin`.
#[derive(Debug, Clone, Copy)]
pub struct HostClock {
    origin: Instant,
}

impl HostClock {
    /// Counts from now.
    #[must_use]
    pub fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    /// Counts from `origin` (`Moment::ZERO`): a GPUI executor's `now()`,
    /// which tests drive by hand.
    #[must_use]
    pub fn starting_at(origin: Instant) -> Self {
        Self { origin }
    }

    /// The moment `at` is, in whole milliseconds (an `at` before the
    /// origin is the origin).
    #[must_use]
    pub fn moment(&self, at: Instant) -> Moment {
        Moment::from_duration(at.saturating_duration_since(self.origin))
    }

    /// The moment it is now (reads the computer's clock).
    #[must_use]
    pub fn now(&self) -> Moment {
        self.moment(Instant::now())
    }

    /// The `Instant` that `moment` is (the other way from
    /// [`HostClock::moment`]; reads no clock).
    ///
    /// # Panics
    /// Past what `Instant` holds (centuries from the origin): never for a
    /// moment this clock or a wait from it gave.
    #[must_use]
    pub fn instant(&self, moment: Moment) -> Instant {
        self.origin + moment.as_duration()
    }
}

impl Default for HostClock {
    fn default() -> Self {
        Self::new()
    }
}

/// This computer's clock as a backend's `now`, counted from the first
/// call (tests that talk to a real socket and need real time).
#[cfg(test)]
pub(crate) fn at_now() -> Moment {
    static CLOCK: std::sync::LazyLock<HostClock> = std::sync::LazyLock::new(HostClock::new);
    CLOCK.now()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn moments_are_whole_milliseconds_since_the_origin() {
        let origin = Instant::now();
        let clock = HostClock::starting_at(origin);
        assert_eq!(clock.moment(origin), Moment::ZERO);
        let later = origin + Duration::from_micros(2_750);
        assert_eq!(clock.moment(later), Moment::from_millis(2));
        assert_eq!(
            clock.moment(origin + Duration::from_secs(90)),
            Moment::from_millis(90_000)
        );
        assert_eq!(
            clock.instant(Moment::from_millis(2)),
            origin + Duration::from_millis(2)
        );
        assert_eq!(
            clock.moment(clock.instant(Moment::from_millis(90_000))),
            Moment::from_millis(90_000)
        );
    }

    #[test]
    fn before_the_origin_is_the_origin_and_now_moves_on() {
        let origin = Instant::now() + Duration::from_secs(60);
        let clock = HostClock::starting_at(origin);
        assert_eq!(clock.now(), Moment::ZERO);
        let clock = HostClock::new();
        let first = clock.now();
        assert!(clock.now() >= first);
    }
}
