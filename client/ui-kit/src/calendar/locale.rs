//! How dates and times are written for people (docs/04 §9.3: "the first weekday and formats
//! from the locale"): month and weekday names, the first day of the week, the order of a
//! numeric date, the hour cycle. A plain value the app sets once from the person's locale
//! ([`set_date_locale`]); until it does, the kit writes British English, as docs/04's
//! examples do ("Choose a date, 12 December 2026", weeks from Monday, a 24-hour clock).
//!
//! The kit reads no OS locale itself and takes no locale crate (K21): the app owns where the
//! names come from.

use std::sync::LazyLock;

use gpui::{App, Global, SharedString};

use super::day::{Day, Time, Weekday};

/// The order of a numeric date's parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DateOrder {
    /// `12/08/2026` reads 12 August (most of the world).
    #[default]
    DayMonthYear,
    /// `08/12/2026` reads August 12 (the United States).
    MonthDayYear,
    /// `2026-08-12` (ISO 8601, East Asia).
    YearMonthDay,
}

/// How a day's hours are counted (the Unicode `hourCycle` names).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HourCycle {
    /// `00` to `23`.
    #[default]
    H23,
    /// `12` to `11`, with AM and PM.
    H12,
}

/// The names and formats dates and times are written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateLocale {
    /// January first.
    pub months: [SharedString; 12],
    /// Monday first, in full: what screen readers hear and the weekday headers are named.
    pub weekdays: [SharedString; 7],
    /// Monday first, short: what the calendar's weekday headers show.
    pub weekdays_short: [SharedString; 7],
    /// The week's first day: the calendar's first column.
    pub first_weekday: Weekday,
    pub order: DateOrder,
    /// Between a numeric date's parts.
    pub separator: char,
    pub hour_cycle: HourCycle,
    pub am: SharedString,
    pub pm: SharedString,
    /// Added to today's name for screen readers ("Tuesday, 8 December 2026, today").
    pub today: SharedString,
}

impl Global for DateLocale {}

impl Default for DateLocale {
    fn default() -> Self {
        Self::english()
    }
}

/// The kit's own: British English.
static ENGLISH: LazyLock<DateLocale> = LazyLock::new(DateLocale::english);

/// What dates are written in now: the app's ([`set_date_locale`]), or British English.
#[must_use]
pub fn date_locale(cx: &App) -> &DateLocale {
    cx.try_global::<DateLocale>().unwrap_or(&*ENGLISH)
}

/// Sets the names and formats every date and time is written in, and redraws.
pub fn set_date_locale(locale: DateLocale, cx: &mut App) {
    cx.set_global(locale);
    cx.refresh_windows();
}

impl DateLocale {
    /// British English: weeks from Monday, `12/08/2026`, a 24-hour clock.
    #[must_use]
    pub fn english() -> Self {
        let s = SharedString::new_static;
        Self {
            months: [
                s("January"),
                s("February"),
                s("March"),
                s("April"),
                s("May"),
                s("June"),
                s("July"),
                s("August"),
                s("September"),
                s("October"),
                s("November"),
                s("December"),
            ],
            weekdays: [
                s("Monday"),
                s("Tuesday"),
                s("Wednesday"),
                s("Thursday"),
                s("Friday"),
                s("Saturday"),
                s("Sunday"),
            ],
            weekdays_short: [
                s("Mon"),
                s("Tue"),
                s("Wed"),
                s("Thu"),
                s("Fri"),
                s("Sat"),
                s("Sun"),
            ],
            first_weekday: Weekday::Monday,
            order: DateOrder::DayMonthYear,
            separator: '/',
            hour_cycle: HourCycle::H23,
            am: s("AM"),
            pm: s("PM"),
            today: s("today"),
        }
    }

    /// `month`'s name (1 is January).
    #[must_use]
    pub fn month(&self, month: u8) -> &SharedString {
        let ix = usize::from(month.clamp(1, 12) - 1);
        &self.months[ix % 12]
    }

    #[must_use]
    pub fn weekday(&self, day: Weekday) -> &SharedString {
        &self.weekdays[usize::from(day.days_from_monday()) % 7]
    }

    #[must_use]
    pub fn weekday_short(&self, day: Weekday) -> &SharedString {
        &self.weekdays_short[usize::from(day.days_from_monday()) % 7]
    }

    /// The week's days in the calendar's column order.
    #[must_use]
    pub fn week(&self) -> [Weekday; 7] {
        std::array::from_fn(|i| self.first_weekday.plus(i as i64))
    }

    /// "December 2026": a month's heading.
    #[must_use]
    pub fn month_year(&self, day: Day) -> String {
        format!("{} {}", self.month(day.month()), day.year())
    }

    /// "12 December 2026" (or "December 12, 2026", "2026 December 12").
    #[must_use]
    pub fn long(&self, day: Day) -> String {
        let month = self.month(day.month());
        match self.order {
            DateOrder::DayMonthYear => format!("{} {month} {}", day.day(), day.year()),
            DateOrder::MonthDayYear => format!("{month} {}, {}", day.day(), day.year()),
            DateOrder::YearMonthDay => format!("{} {month} {}", day.year(), day.day()),
        }
    }

    /// "Tuesday, 8 December 2026": a day as screen readers hear it.
    #[must_use]
    pub fn long_with_weekday(&self, day: Day) -> String {
        format!("{}, {}", self.weekday(day.weekday()), self.long(day))
    }

    /// "08/12/2026": a day in a field, as people type it.
    #[must_use]
    pub fn numeric(&self, day: Day) -> String {
        let sep = self.separator;
        let (d, m, y) = (day.day(), day.month(), day.year());
        match self.order {
            DateOrder::DayMonthYear => format!("{d:02}{sep}{m:02}{sep}{y:04}"),
            DateOrder::MonthDayYear => format!("{m:02}{sep}{d:02}{sep}{y:04}"),
            DateOrder::YearMonthDay => format!("{y:04}{sep}{m:02}{sep}{d:02}"),
        }
    }

    /// A day typed in [`Self::numeric`]'s order, with any separators between the three numbers
    /// ("8/12/2026", "08.12.2026", "8 12 2026"); a two-digit year is this century's. `None` for
    /// anything else, or a day that doesn't exist.
    #[must_use]
    pub fn parse(&self, text: &str) -> Option<Day> {
        let parts: Vec<&str> = text
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .collect();
        let [a, b, c] = parts.as_slice() else {
            return None;
        };
        let (d, m, y) = match self.order {
            DateOrder::DayMonthYear => (a, b, c),
            DateOrder::MonthDayYear => (b, a, c),
            DateOrder::YearMonthDay => (c, b, a),
        };
        let year: i32 = y.parse().ok()?;
        let year = if y.len() <= 2 { 2000 + year } else { year };
        Day::new(year, m.parse().ok()?, d.parse().ok()?)
    }

    /// "09:30", or "9:30 AM" on a 12-hour clock.
    #[must_use]
    pub fn time(&self, time: Time) -> String {
        match self.hour_cycle {
            HourCycle::H23 => format!("{:02}:{:02}", time.hour(), time.minute()),
            HourCycle::H12 => {
                let hour = (time.hour() + 11) % 12 + 1;
                let period = if time.hour() < 12 { &self.am } else { &self.pm };
                format!("{hour}:{:02} {period}", time.minute())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> Day {
        Day::new(y, m, d).expect("a real day")
    }

    #[test]
    fn english_writes_days_as_docs_04_does() {
        let en = DateLocale::english();
        assert_eq!(en.long(day(2026, 12, 12)), "12 December 2026");
        assert_eq!(
            en.long_with_weekday(day(2026, 12, 8)),
            "Tuesday, 8 December 2026"
        );
        assert_eq!(en.numeric(day(2026, 12, 8)), "08/12/2026");
        assert_eq!(en.month_year(day(2026, 12, 8)), "December 2026");
        assert_eq!(en.week()[0], Weekday::Monday);
        assert_eq!(en.time(Time::new(9, 5).expect("a time")), "09:05");
    }

    #[test]
    fn a_typed_day_reads_in_the_locales_order() {
        let mut en = DateLocale::english();
        assert_eq!(en.parse("8/12/2026"), Some(day(2026, 12, 8)));
        assert_eq!(en.parse(" 08.12.26 "), Some(day(2026, 12, 8)));
        assert_eq!(en.parse("31/02/2026"), None, "no 31 February");
        assert_eq!(en.parse("8/12"), None);
        assert_eq!(en.parse("soon"), None);
        en.order = DateOrder::MonthDayYear;
        en.first_weekday = Weekday::Sunday;
        en.hour_cycle = HourCycle::H12;
        assert_eq!(en.parse("12/8/2026"), Some(day(2026, 12, 8)));
        assert_eq!(en.long(day(2026, 12, 8)), "December 8, 2026");
        assert_eq!(en.week()[0], Weekday::Sunday);
        assert_eq!(en.week()[6], Weekday::Saturday);
        assert_eq!(en.time(Time::new(0, 30).expect("a time")), "12:30 AM");
        assert_eq!(en.time(Time::new(13, 0).expect("a time")), "1:00 PM");
        en.order = DateOrder::YearMonthDay;
        en.separator = '-';
        assert_eq!(en.numeric(day(2026, 12, 8)), "2026-12-08");
        assert_eq!(en.parse("2026-12-08"), Some(day(2026, 12, 8)));
    }
}
