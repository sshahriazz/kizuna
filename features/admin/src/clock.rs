//! The time workspace settings show (until when someone is muted or timed out, when an invite
//! ends, when an audit entry happened): the wall clock and the person's calendar, installed by
//! the host (the app builds the calendar from the device's time zone; tests install a fixed
//! one). The view models read no clock (ADR 038): the pages hand them the minute.
//!
//! A feature never depends on another, so this is the admin feature's own; the app installs it
//! from the same device calendar as the others.

use std::sync::Arc;

use gpui::{App, Global};
use kizuna_client_view::channel::{Calendar, Minute};

/// The wall clock and the person's calendar.
#[derive(Clone)]
pub struct Clock {
    /// Now, as ms since the epoch.
    wall_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
    calendar: Arc<Calendar>,
}

impl Global for Clock {}

impl Clock {
    /// The system's clock, with `calendar`.
    #[must_use]
    pub fn system(calendar: Calendar) -> Self {
        Self {
            wall_ms: Arc::new(system_ms),
            calendar: Arc::new(calendar),
        }
    }

    /// A clock stopped at `unix_ms`, with `calendar` (tests, the Gallery).
    #[must_use]
    pub fn fixed(unix_ms: i64, calendar: Calendar) -> Self {
        Self {
            wall_ms: Arc::new(move || unix_ms),
            calendar: Arc::new(calendar),
        }
    }

    /// Now, as ms since the epoch.
    #[must_use]
    pub fn now_ms(&self) -> i64 {
        (self.wall_ms)()
    }

    /// The minute it is now.
    #[must_use]
    pub fn minute(&self) -> Minute {
        Minute::of_unix_ms(self.now_ms())
    }

    /// Ms until the next minute starts (at least 1).
    #[must_use]
    pub fn until_next_minute(&self) -> u64 {
        let into = self.now_ms().rem_euclid(60_000);
        u64::try_from(60_000 - into).unwrap_or(60_000).max(1)
    }

    #[must_use]
    pub fn calendar(&self) -> &Arc<Calendar> {
        &self.calendar
    }

    /// The installed clock, or the system's in UTC with English dates.
    #[must_use]
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::system(Calendar::default()))
    }
}

/// Installs `clock` for every workspace settings page opened from now on.
pub fn set_clock(clock: Clock, cx: &mut App) {
    cx.set_global(clock);
}

/// The system's wall clock, as ms since the epoch.
fn system_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
