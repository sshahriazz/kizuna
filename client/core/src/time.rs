//! Time as the portable crates see it (ADR 038, plan step C3.1): a
//! [`Moment`] on the host's monotonic clock, in whole milliseconds.
//!
//! Portable code never reads a clock. The host reads its own (the desktop:
//! `kizuna_client_host_native::clock::HostClock`, over `std::time::Instant`)
//! and passes `now` in; a test passes moments it makes up, which is all a
//! fake clock is. Only moments from the same clock compare meaningfully.

use std::ops::{Add, AddAssign, Sub, SubAssign};
use std::time::Duration;

/// A point on the host's monotonic clock: whole milliseconds since an
/// origin the host picks (when it started, say). Plain, `Copy` and
/// ordered, so state machines can keep deadlines and compare them with
/// the `now` they are given.
///
/// **Never panics.** The operators saturate (`+` and `-` with a
/// [`Duration`], and `-` between moments, which gives the time between
/// them or zero); the `checked_*` methods say when a result doesn't fit.
/// A [`Duration`] counts in whole milliseconds: what is finer is dropped,
/// so a deadline computed here is never later than the exact one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Moment(u64);

impl Moment {
    /// The clock's origin.
    pub const ZERO: Self = Self(0);
    /// The last moment there is (what saturating arithmetic stops at).
    pub const MAX: Self = Self(u64::MAX);

    /// `ms` milliseconds after the origin.
    #[must_use]
    pub const fn from_millis(ms: u64) -> Self {
        Self(ms)
    }

    /// Milliseconds since the origin.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// `since_origin` after the origin, in whole milliseconds; a span past
    /// [`Moment::MAX`] is `MAX`.
    #[must_use]
    pub fn from_duration(since_origin: Duration) -> Self {
        Self(millis(since_origin).unwrap_or(u64::MAX))
    }

    /// The time since the origin.
    #[must_use]
    pub const fn as_duration(self) -> Duration {
        Duration::from_millis(self.0)
    }

    /// `self + by`, or `None` past [`Moment::MAX`].
    #[must_use]
    pub fn checked_add(self, by: Duration) -> Option<Self> {
        millis(by).and_then(|ms| self.0.checked_add(ms)).map(Self)
    }

    /// `self - by`, or `None` before the origin.
    #[must_use]
    pub fn checked_sub(self, by: Duration) -> Option<Self> {
        millis(by).and_then(|ms| self.0.checked_sub(ms)).map(Self)
    }

    /// `self + by`, stopping at [`Moment::MAX`].
    #[must_use]
    pub fn saturating_add(self, by: Duration) -> Self {
        self.checked_add(by).unwrap_or(Self::MAX)
    }

    /// `self - by`, stopping at [`Moment::ZERO`].
    #[must_use]
    pub fn saturating_sub(self, by: Duration) -> Self {
        self.checked_sub(by).unwrap_or(Self::ZERO)
    }

    /// The time from `earlier` to `self`; `None` if `earlier` is later.
    #[must_use]
    pub fn checked_duration_since(self, earlier: Self) -> Option<Duration> {
        self.0.checked_sub(earlier.0).map(Duration::from_millis)
    }

    /// The time from `earlier` to `self`; zero if `earlier` is later.
    #[must_use]
    pub fn saturating_duration_since(self, earlier: Self) -> Duration {
        self.checked_duration_since(earlier)
            .unwrap_or(Duration::ZERO)
    }
}

/// Whole milliseconds in `d`; `None` past `u64`.
fn millis(d: Duration) -> Option<u64> {
    u64::try_from(d.as_millis()).ok()
}

impl Add<Duration> for Moment {
    type Output = Self;

    /// Saturating: [`Moment::saturating_add`].
    fn add(self, by: Duration) -> Self {
        self.saturating_add(by)
    }
}

impl AddAssign<Duration> for Moment {
    fn add_assign(&mut self, by: Duration) {
        *self = self.saturating_add(by);
    }
}

impl Sub<Duration> for Moment {
    type Output = Self;

    /// Saturating: [`Moment::saturating_sub`].
    fn sub(self, by: Duration) -> Self {
        self.saturating_sub(by)
    }
}

impl SubAssign<Duration> for Moment {
    fn sub_assign(&mut self, by: Duration) {
        *self = self.saturating_sub(by);
    }
}

impl Sub for Moment {
    type Output = Duration;

    /// The time from `earlier` to `self`, zero if `earlier` is later:
    /// [`Moment::saturating_duration_since`].
    fn sub(self, earlier: Self) -> Duration {
        self.saturating_duration_since(earlier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn moments_count_whole_milliseconds_from_the_origin() {
        let t = Moment::from_millis(1_500);
        assert_eq!(t.as_millis(), 1_500);
        assert_eq!(t.as_duration(), ms(1_500));
        assert_eq!(Moment::from_duration(ms(1_500)), t);
        // Finer than a millisecond is dropped, so never later.
        assert_eq!(
            Moment::from_duration(Duration::from_micros(1_999)),
            Moment::from_millis(1)
        );
        assert_eq!(t + Duration::from_micros(999), t);
        assert_eq!(Moment::default(), Moment::ZERO);
    }

    #[test]
    fn they_order_and_compare_like_numbers() {
        let (a, b) = (Moment::from_millis(10), Moment::from_millis(20));
        assert!(a < b && b > a && a <= a);
        assert_eq!(a.max(b), b);
        assert_eq!([b, a].into_iter().min(), Some(a));
        assert_eq!(a + ms(10), b);
    }

    #[test]
    fn a_fake_clock_drives_deadlines() {
        // What an engine does: keep a deadline, compare it with each `now`.
        let start = Moment::ZERO;
        let deadline = start + ms(250);
        let mut now = start;
        let mut polls = 0;
        while now < deadline {
            now += ms(100);
            polls += 1;
        }
        assert_eq!((polls, now), (3, Moment::from_millis(300)));
        assert_eq!(now - deadline, ms(50));
        assert_eq!(deadline.saturating_duration_since(now), Duration::ZERO);
    }

    #[test]
    fn checked_arithmetic_says_when_it_does_not_fit() {
        let t = Moment::from_millis(100);
        assert_eq!(t.checked_add(ms(5)), Some(Moment::from_millis(105)));
        assert_eq!(t.checked_sub(ms(100)), Some(Moment::ZERO));
        assert_eq!(t.checked_sub(ms(101)), None);
        assert_eq!(Moment::MAX.checked_add(ms(1)), None);
        assert_eq!(t.checked_add(Duration::MAX), None);
        assert_eq!(
            t.checked_duration_since(Moment::from_millis(40)),
            Some(ms(60))
        );
        assert_eq!(Moment::from_millis(40).checked_duration_since(t), None);
    }

    #[test]
    fn saturating_arithmetic_and_the_operators_never_panic() {
        let t = Moment::from_millis(100);
        assert_eq!(t + Duration::MAX, Moment::MAX);
        assert_eq!(Moment::MAX + ms(1), Moment::MAX);
        assert_eq!(t - ms(500), Moment::ZERO);
        assert_eq!(Moment::ZERO - t, Duration::ZERO);
        assert_eq!(t - Moment::ZERO, ms(100));
        let mut u = t;
        u -= ms(30);
        assert_eq!(u, Moment::from_millis(70));
        u -= Duration::MAX;
        assert_eq!(u, Moment::ZERO);
        u += Duration::MAX;
        assert_eq!(u, Moment::MAX);
        assert_eq!(Moment::from_duration(Duration::MAX), Moment::MAX);
    }
}
