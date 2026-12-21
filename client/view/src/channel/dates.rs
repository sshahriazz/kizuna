//! Dates and times as the person reads them: their time zone ([`Zone`]),
//! the minute it is now ([`Minute`]) and the words dates are written in
//! ([`DateWords`], the kit's `DateLocale` as plain data), together a
//! [`Calendar`].
//!
//! Portable: no clock and no time-zone database. The host reads the wall
//! clock and turns the person's time zone (their profile's
//! `Profile.timezone`, else the device's) into a [`Zone`]: its UTC offsets
//! and the moments they change (summer time), for the span the list may
//! show. Days are counted from 1970-01-01 in that zone.

/// Milliseconds in a day.
const DAY_MS: i64 = 86_400_000;
/// Milliseconds in a minute.
const MINUTE_MS: i64 = 60_000;
/// Days before a day is named by its date, not its weekday: today,
/// yesterday, then the weekday within the week.
const WEEK: i64 = 7;

/// A time zone as its UTC offsets: one before the first change, then each
/// change (summer time starting or ending), in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Zone {
    /// Seconds east of UTC before the first change.
    base: i32,
    /// From each Unix ms on, the offset in seconds east of UTC.
    changes: Vec<(i64, i32)>,
}

impl Zone {
    /// UTC itself.
    pub const UTC: Self = Self {
        base: 0,
        changes: Vec::new(),
    };

    /// A zone that never changes: `offset_s` seconds east of UTC.
    #[must_use]
    pub fn fixed(offset_s: i32) -> Self {
        Self {
            base: offset_s,
            changes: Vec::new(),
        }
    }

    /// `base` seconds east of UTC, then each of `changes`: (from Unix ms,
    /// seconds east of UTC). Their order doesn't matter; of two at the same
    /// moment, the first given is kept.
    #[must_use]
    pub fn with_changes(base: i32, changes: impl IntoIterator<Item = (i64, i32)>) -> Self {
        let mut changes: Vec<(i64, i32)> = changes.into_iter().collect();
        changes.sort_by_key(|(at, _)| *at);
        changes.dedup_by_key(|(at, _)| *at);
        Self { base, changes }
    }

    /// The offset at `unix_ms`, in seconds east of UTC.
    #[must_use]
    pub fn offset_at(&self, unix_ms: i64) -> i32 {
        let after = self.changes.partition_point(|(at, _)| *at <= unix_ms);
        after
            .checked_sub(1)
            .and_then(|ix| self.changes.get(ix))
            .map_or(self.base, |(_, offset)| *offset)
    }

    /// `unix_ms` on this zone's clocks: its day and the minute of it.
    #[must_use]
    pub fn local(&self, unix_ms: i64) -> Local {
        let offset_ms = i64::from(self.offset_at(unix_ms)).saturating_mul(1_000);
        let shifted = unix_ms.saturating_add(offset_ms);
        Local {
            day: shifted.div_euclid(DAY_MS),
            minute: u32::try_from(shifted.rem_euclid(DAY_MS) / MINUTE_MS).unwrap_or(0),
        }
    }
}

/// A moment on the person's clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Local {
    /// Days since 1970-01-01.
    pub day: i64,
    /// Minutes since that day's midnight (0 to 1439).
    pub minute: u32,
}

/// The wall clock's minute: what a channel's labels change with ("Today",
/// "2 h ago"), so a host that hands it in once a minute rebuilds a model
/// at most once a minute for time alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Minute(i64);

impl Minute {
    /// The minute `unix_ms` (the host's wall clock) falls in.
    #[must_use]
    pub fn of_unix_ms(unix_ms: i64) -> Self {
        Self(unix_ms.div_euclid(MINUTE_MS))
    }

    /// The first minute that starts at or after `unix_ms`: the one a model
    /// built per minute first sees a change at `unix_ms` in (a mute that
    /// ends at 10:01:30 still holds for 10:01, not for 10:02).
    #[must_use]
    pub fn at_or_after(unix_ms: i64) -> Self {
        let floor = Self::of_unix_ms(unix_ms);
        if floor.unix_ms() < unix_ms {
            Self(floor.0.saturating_add(1))
        } else {
            floor
        }
    }

    /// Its first millisecond, since the Unix epoch.
    #[must_use]
    pub fn unix_ms(self) -> i64 {
        self.0.saturating_mul(MINUTE_MS)
    }
}

/// A day of the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Date {
    pub year: i64,
    /// 1 is January.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
    /// 0 is Monday, 6 Sunday.
    pub weekday: u8,
}

impl Date {
    /// The day `days` after 1970-01-01 (before it, negative), on the
    /// proleptic Gregorian calendar (H. Hinnant's `civil_from_days`).
    #[must_use]
    pub fn of_day(days: i64) -> Self {
        let z = days.saturating_add(719_468);
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            year: yoe + era.saturating_mul(400) + i64::from(month <= 2),
            month: u8::try_from(month).unwrap_or(1),
            day: u8::try_from(day).unwrap_or(1),
            weekday: u8::try_from(days.saturating_add(3).rem_euclid(7)).unwrap_or(0),
        }
    }
}

/// The order of a numeric date's parts (the kit's `DateOrder`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DateOrder {
    /// `12/08/2026` reads 12 August.
    #[default]
    DayMonthYear,
    /// `08/12/2026` reads August 12.
    MonthDayYear,
    /// `2026-08-12`.
    YearMonthDay,
}

/// How a day's hours are counted (the kit's `HourCycle`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HourCycle {
    /// `00` to `23`.
    #[default]
    H23,
    /// `12` to `11`, with AM and PM.
    H12,
}

/// The words dates and times are written in: the kit's `DateLocale` as
/// plain data, built by the host from the same source. British English
/// until it is ([`DateWords::english`]), as the kit's is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DateWords {
    /// January first.
    pub months: [String; 12],
    /// Monday first.
    pub weekdays: [String; 7],
    /// The person's date order (their Calendar's setting): every date the
    /// rows write follows it. Day first by default, as the kit's is.
    pub order: DateOrder,
    /// Between a numeric date's parts.
    pub separator: char,
    pub hour_cycle: HourCycle,
    pub am: String,
    pub pm: String,
    /// The day divider's words for today and the day before.
    pub today: String,
    pub yesterday: String,
}

impl Default for DateWords {
    fn default() -> Self {
        Self::english()
    }
}

impl DateWords {
    /// British English: "Wednesday, 18 November", `12/08/2026`, 24 hours.
    #[must_use]
    pub fn english() -> Self {
        Self {
            months: [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
            .map(String::from),
            weekdays: [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ]
            .map(String::from),
            order: DateOrder::DayMonthYear,
            separator: '/',
            hour_cycle: HourCycle::H23,
            am: "AM".into(),
            pm: "PM".into(),
            today: "Today".into(),
            yesterday: "Yesterday".into(),
        }
    }

    /// Month `month`'s name (1 is January).
    fn month(&self, month: u8) -> &str {
        self.months
            .get(usize::from(month.saturating_sub(1)))
            .map_or("", String::as_str)
    }

    /// Weekday `weekday`'s name (0 is Monday).
    fn weekday(&self, weekday: u8) -> &str {
        self.weekdays
            .get(usize::from(weekday))
            .map_or("", String::as_str)
    }

    /// "09:30", or "9:30 AM" on a 12-hour clock: `minute` of a day.
    #[must_use]
    pub fn time(&self, minute: u32) -> String {
        let (hour, minute) = (minute / 60 % 24, minute % 60);
        match self.hour_cycle {
            HourCycle::H23 => format!("{hour:02}:{minute:02}"),
            HourCycle::H12 => {
                let twelve = (hour + 11) % 12 + 1;
                let period = if hour < 12 { &self.am } else { &self.pm };
                format!("{twelve}:{minute:02} {period}")
            }
        }
    }

    /// "18 November" (or "November 18"), with the year when asked
    /// ("7 March 2025", "March 7, 2025").
    #[must_use]
    pub fn day_month(&self, date: Date, with_year: bool) -> String {
        let (d, month, y) = (date.day, self.month(date.month), date.year);
        match (self.order, with_year) {
            (DateOrder::DayMonthYear, false) => format!("{d} {month}"),
            (DateOrder::DayMonthYear, true) => format!("{d} {month} {y}"),
            (DateOrder::MonthDayYear | DateOrder::YearMonthDay, false) => format!("{month} {d}"),
            (DateOrder::MonthDayYear, true) => format!("{month} {d}, {y}"),
            (DateOrder::YearMonthDay, true) => format!("{y} {month} {d}"),
        }
    }

    /// "08/12/2026": a day as numbers, in the locale's order.
    #[must_use]
    pub fn numeric(&self, date: Date) -> String {
        let sep = self.separator;
        let (d, m, y) = (date.day, date.month, date.year);
        match self.order {
            DateOrder::DayMonthYear => format!("{d:02}{sep}{m:02}{sep}{y:04}"),
            DateOrder::MonthDayYear => format!("{m:02}{sep}{d:02}{sep}{y:04}"),
            DateOrder::YearMonthDay => format!("{y:04}{sep}{m:02}{sep}{d:02}"),
        }
    }

    /// The catalog's `day_label`: day `day` seen on day `today` ("Today",
    /// "Yesterday", the weekday within the week, then "Wednesday, 18
    /// November", with the year when it isn't this year's). A day ahead (a
    /// clock running fast) is today.
    #[must_use]
    pub fn day_label(&self, day: i64, today: i64) -> String {
        let date = Date::of_day(day);
        match today.saturating_sub(day) {
            ..=0 => self.today.clone(),
            1 => self.yesterday.clone(),
            2..WEEK => self.weekday(date.weekday).to_owned(),
            _ => {
                let this_year = Date::of_day(today).year == date.year;
                format!(
                    "{}, {}",
                    self.weekday(date.weekday),
                    self.day_month(date, !this_year)
                )
            }
        }
    }

    /// A message's time as its row shows it, seen on day `today`: "09:14"
    /// today, "Yesterday 17:42", "Monday 17:42" within the week, else
    /// "18/11/2026 17:42" (the sample screen's, docs/design/identity).
    #[must_use]
    pub fn time_label(&self, at: Local, today: i64) -> String {
        let time = self.time(at.minute);
        let date = Date::of_day(at.day);
        match today.saturating_sub(at.day) {
            ..=0 => time,
            1 => format!("{} {time}", self.yesterday),
            2..WEEK => format!("{} {time}", self.weekday(date.weekday)),
            _ => format!("{} {time}", self.numeric(date)),
        }
    }

    /// The full date and time, for a time's tooltip: "Tuesday, 8 December
    /// 2026, 17:42".
    #[must_use]
    pub fn full(&self, at: Local) -> String {
        let date = Date::of_day(at.day);
        format!(
            "{}, {}, {}",
            self.weekday(date.weekday),
            self.day_month(date, true),
            self.time(at.minute)
        )
    }
}

/// Which way [`DateWords::time_label`] writes a day seen from `today`: what
/// a row's label changes with as days pass (so a row is rebuilt only when
/// its words would change).
#[must_use]
pub fn label_bucket(day: i64, today: i64) -> u8 {
    match today.saturating_sub(day) {
        ..=0 => 0,
        1 => 1,
        2..WEEK => 2,
        _ => 3 + u8::from(Date::of_day(day).year == Date::of_day(today).year),
    }
}

/// Which words [`Calendar::ago`] says for `then_ms` at `now_ms`: what a
/// "Last reply 2 h ago" changes with (each minute in the first hour, then
/// each hour, then each day, then never).
#[must_use]
pub fn ago_bucket(then_ms: i64, now_ms: i64) -> i64 {
    let minutes = now_ms.saturating_sub(then_ms).max(0) / MINUTE_MS;
    let (hours, days) = (minutes / 60, minutes / (60 * 24));
    match (hours, days) {
        (0, _) => minutes,
        (_, 0) => 100 + hours,
        (_, d) if d < WEEK => 1_000 + d,
        _ => 10_000,
    }
}

/// A person's time zone and the words dates are written in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Calendar {
    pub zone: Zone,
    pub words: DateWords,
}

impl Calendar {
    /// The day `unix_ms` falls on here.
    #[must_use]
    pub fn day(&self, unix_ms: i64) -> i64 {
        self.zone.local(unix_ms).day
    }

    /// A time's words: its row label, its gutter label (a continuation's
    /// time, shown on hover) and the full date for its tooltip.
    #[must_use]
    pub fn time(&self, unix_ms: i64, today: i64) -> super::TimeLabel {
        let at = self.zone.local(unix_ms);
        super::TimeLabel {
            label: self.words.time_label(at, today),
            gutter: self.words.time(at.minute),
            full: self.words.full(at),
        }
    }

    /// How long ago `then_ms` was at `now_ms`, written short ("2 h ago")
    /// and in full for screen readers ("2 hours ago"); past a week, its
    /// date ("on 18 November").
    #[must_use]
    pub fn ago(&self, then_ms: i64, now_ms: i64) -> (String, String) {
        let minutes = now_ms.saturating_sub(then_ms).max(0) / MINUTE_MS;
        let (hours, days) = (minutes / 60, minutes / (60 * 24));
        let plural =
            |n: i64, one: &str, many: &str| format!("{n} {} ago", if n == 1 { one } else { many });
        match (minutes, hours, days) {
            (0, _, _) => (super::words::JUST_NOW.into(), super::words::JUST_NOW.into()),
            (m, 0, _) => (format!("{m} min ago"), plural(m, "minute", "minutes")),
            (_, h, 0) => (format!("{h} h ago"), plural(h, "hour", "hours")),
            (_, _, d) if d < WEEK => {
                let words = plural(d, "day", "days");
                (words.clone(), words)
            }
            _ => {
                let date = Date::of_day(self.day(then_ms));
                let this_year = Date::of_day(self.day(now_ms)).year == date.year;
                let words = format!("on {}", self.words.day_month(date, !this_year));
                (words.clone(), words)
            }
        }
    }
}
