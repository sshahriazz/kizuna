//! The time the people screens show: the wall clock, the person's calendar, and how far a named
//! time zone is from UTC (someone's local time on their profile). Installed by the host: the app
//! reads the device's zone and the time zone database; tests install a fixed clock. The view
//! models read no clock (ADR 038): the screens hand them the minute.

use std::sync::Arc;

use gpui::{App, Global};
use kizuna_client_view::channel::Calendar;

/// How far zone `name` is from UTC at Unix ms `at`, in seconds east (`None`: not a zone).
pub type ZoneOffset = Arc<dyn Fn(&str, i64) -> Option<i32> + Send + Sync>;

/// The wall clock, the person's calendar and the zone reader.
#[derive(Clone)]
pub struct Clock {
    wall_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
    calendar: Arc<Calendar>,
    zones: ZoneOffset,
}

impl Global for Clock {}

/// Milliseconds in a minute.
const MINUTE_MS: i64 = 60_000;

impl Clock {
    /// The system's clock, with `calendar` and `zones`.
    #[must_use]
    pub fn system(calendar: Calendar, zones: ZoneOffset) -> Self {
        Self {
            wall_ms: Arc::new(system_ms),
            calendar: Arc::new(calendar),
            zones,
        }
    }

    /// A clock stopped at `unix_ms`, with `calendar` and `zones` (tests, the Gallery).
    #[must_use]
    pub fn fixed(unix_ms: i64, calendar: Calendar, zones: ZoneOffset) -> Self {
        Self {
            wall_ms: Arc::new(move || unix_ms),
            calendar: Arc::new(calendar),
            zones,
        }
    }

    /// Now, as ms since the epoch.
    #[must_use]
    pub fn now_ms(&self) -> i64 {
        (self.wall_ms)()
    }

    /// The minute it is now, as its first ms: what the models are built for.
    #[must_use]
    pub fn minute_ms(&self) -> i64 {
        let now = self.now_ms();
        now - now.rem_euclid(MINUTE_MS)
    }

    /// Ms until `at_ms` (Unix ms), at least 1 and at most a minute: a timer that wakes for a
    /// time ahead, or for the next minute's labels.
    #[must_use]
    pub fn until(&self, at_ms: Option<i64>) -> u64 {
        let now = self.now_ms();
        let next_minute = MINUTE_MS - now.rem_euclid(MINUTE_MS);
        let wait = at_ms.map_or(next_minute, |at| (at - now).min(next_minute));
        u64::try_from(wait).unwrap_or(1).max(1)
    }

    #[must_use]
    pub fn calendar(&self) -> &Arc<Calendar> {
        &self.calendar
    }

    /// Zone `name`'s offset at `at_ms`, in seconds east of UTC (`None`: not a zone).
    #[must_use]
    pub fn offset_in(&self, name: &str, at_ms: i64) -> Option<i32> {
        if name.is_empty() {
            return None;
        }
        (self.zones)(name, at_ms)
    }

    /// The installed clock, or the system's in UTC with English dates and no zones.
    #[must_use]
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::system(Calendar::default(), Arc::new(|_: &str, _: i64| None)))
    }
}

/// Installs `clock` for the people screens.
pub fn set_clock(clock: Clock, cx: &mut App) {
    cx.set_global(clock);
}

/// The system's wall clock, as ms since the epoch.
fn system_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
