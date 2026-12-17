//! The time the inbox and the alerts read, installed by the host: the wall clock, the person's
//! calendar (their zone and date words, for "4 min ago"), this device's time zone by its IANA
//! name (saved with a schedule, named under its times), and now in another zone (a schedule
//! saved on another device, in its own zone). The view models read no clock (ADR 038).
//!
//! A feature never depends on another, so this is the inbox's own (the message list keeps one
//! too); the app installs both from the same device calendar.

use std::sync::Arc;

use gpui::{App, Global};
use kizuna_client_core::backend::LocalTime;
use kizuna_client_view::channel::{Calendar, Minute, Zone};
use kizuna_client_view::inbox::schedule::local_time;

/// Now in the IANA zone named, at a time (Unix ms); `None` if the host can't read the zone.
pub type ZoneClock = Arc<dyn Fn(&str, i64) -> Option<LocalTime> + Send + Sync>;

/// The wall clock, the person's calendar and this device's zone.
#[derive(Clone)]
pub struct Clock {
    wall_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
    calendar: Arc<Calendar>,
    /// This device's zone ("Africa/Lagos"); empty: not known.
    zone: String,
    elsewhere: Option<ZoneClock>,
}

impl Global for Clock {}

impl Clock {
    /// The system's clock, with `calendar` (this device's zone), the zone's IANA `name`, and how
    /// to read another zone.
    #[must_use]
    pub fn system(calendar: Calendar, name: impl Into<String>, elsewhere: ZoneClock) -> Self {
        Self {
            wall_ms: Arc::new(system_ms),
            calendar: Arc::new(calendar),
            zone: name.into(),
            elsewhere: Some(elsewhere),
        }
    }

    /// A clock stopped at `unix_ms`, with `calendar` in the zone `name` (tests).
    #[must_use]
    pub fn fixed(unix_ms: i64, calendar: Calendar, name: impl Into<String>) -> Self {
        Self {
            wall_ms: Arc::new(move || unix_ms),
            calendar: Arc::new(calendar),
            zone: name.into(),
            elsewhere: None,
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

    /// This device's zone by its IANA name (empty: not known).
    #[must_use]
    pub fn zone(&self) -> &str {
        &self.zone
    }

    /// This device's offset from UTC now, in seconds.
    #[must_use]
    pub fn offset_s(&self) -> i32 {
        self.calendar.zone.offset_at(self.now_ms())
    }

    /// Now in `timezone` (a schedule's; empty or this device's: the calendar's zone), if it
    /// can be read.
    #[must_use]
    pub fn local_in(&self, timezone: &str) -> Option<LocalTime> {
        let now = self.now_ms();
        if timezone.is_empty() || timezone == self.zone {
            return Some(local_time(&self.calendar.zone, now));
        }
        self.elsewhere.as_ref().and_then(|read| read(timezone, now))
    }

    /// `timezone`'s offset from UTC now, in seconds, if it can be read (this device's always).
    #[must_use]
    pub fn offset_in(&self, timezone: &str) -> Option<i32> {
        if timezone.is_empty() || timezone == self.zone {
            return Some(self.offset_s());
        }
        let there = self.local_in(timezone)?;
        let utc = local_time(&Zone::UTC, self.now_ms());
        let week = |t: LocalTime| i64::from(t.weekday) * 1440 + i64::from(t.minute);
        // Within half a week either way: the week wraps between Sunday and Monday.
        let minutes = (week(there) - week(utc) + 5040).rem_euclid(10_080) - 5040;
        i32::try_from(minutes * 60).ok()
    }

    /// The installed clock, or the system's in UTC with English dates.
    #[must_use]
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_else(|| Self {
            wall_ms: Arc::new(system_ms),
            calendar: Arc::new(Calendar::default()),
            zone: String::new(),
            elsewhere: None,
        })
    }
}

/// Installs `clock` for the inbox and the alerts.
pub fn set_clock(clock: Clock, cx: &mut App) {
    cx.set_global(clock);
}

/// The system's wall clock, as ms since the epoch.
fn system_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
