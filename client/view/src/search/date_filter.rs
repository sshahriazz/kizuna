//! The search overlay's Date filter (docs/04 §9.9): any time, today, this
//! week, this month, or after or before a day, as the field's `after:` and
//! `before:` words.
//!
//! The server counts days in UTC, and leaves the day named out. "Today"
//! starts at the person's own midnight, so its word names the day before
//! the UTC day that midnight falls in: nothing of today is missed, wherever
//! they are (a few hours of yesterday may show).

use super::filters::{self, Filter};
use super::words;
use crate::channel::{Calendar, Date, Minute};

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;

/// When the messages were sent. Days are counted from 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DateRange {
    #[default]
    Any,
    Today,
    /// The last seven days, today included.
    Week,
    /// The last thirty.
    Month,
    After(i64),
    Before(i64),
    /// After the first and before the second.
    Between(i64, i64),
}

impl DateRange {
    /// The ranges with no day to pick, in the menu's order.
    pub const PRESETS: [Self; 4] = [Self::Any, Self::Today, Self::Week, Self::Month];

    /// What `text` says, at `now` on the person's clocks. The last of each
    /// word counts, as at the server; a day that isn't one says nothing.
    #[must_use]
    pub fn of(text: &str, now: Minute, calendar: &Calendar) -> Self {
        let mut after = None;
        let mut before = None;
        for word in filters::said(text, Filter::Date) {
            let word = word.to_lowercase();
            if let Some(day) = word.strip_prefix("after:").and_then(day_of) {
                after = Some(day);
            } else if let Some(day) = word.strip_prefix("before:").and_then(day_of) {
                before = Some(day);
            }
        }
        match (after, before) {
            (None, None) => Self::Any,
            (None, Some(before)) => Self::Before(before),
            (Some(after), Some(before)) => Self::Between(after, before),
            (Some(after), None) => [Self::Today, Self::Week, Self::Month]
                .into_iter()
                .find(|r| r.since(now, calendar) == Some(after))
                .unwrap_or(Self::After(after)),
        }
    }

    /// The day a preset's `after:` names.
    fn since(self, now: Minute, calendar: &Calendar) -> Option<i64> {
        let back = match self {
            Self::Today => 0,
            Self::Week => 6,
            Self::Month => 29,
            _ => return None,
        };
        let into = i64::from(calendar.zone.local(now.unix_ms()).minute) * MINUTE_MS;
        let midnight = now.unix_ms().saturating_sub(into);
        Some(midnight.div_euclid(DAY_MS) - back - 1)
    }

    /// The field's words for it.
    #[must_use]
    pub fn said(self, now: Minute, calendar: &Calendar) -> Vec<String> {
        let after = |day| format!("after:{}", iso(day));
        let before = |day| format!("before:{}", iso(day));
        match self {
            Self::Any => Vec::new(),
            Self::After(day) => vec![after(day)],
            Self::Before(day) => vec![before(day)],
            Self::Between(a, b) => vec![after(a), before(b)],
            preset => preset.since(now, calendar).map(after).into_iter().collect(),
        }
    }

    /// `text` with this range in it.
    #[must_use]
    pub fn set_in(self, text: &str, now: Minute, calendar: &Calendar) -> String {
        filters::with(text, Filter::Date, &self.said(now, calendar))
    }

    /// "Today", "After 20 December": the menu's and the chip's words.
    #[must_use]
    pub fn label(self, now: Minute, calendar: &Calendar) -> String {
        let this_year = Date::of_day(calendar.day(now.unix_ms())).year;
        let day = |day| {
            let date = Date::of_day(day);
            calendar.words.day_month(date, date.year != this_year)
        };
        match self {
            Self::Any => words::ANY_TIME.to_owned(),
            Self::Today => words::TODAY.to_owned(),
            Self::Week => words::THIS_WEEK.to_owned(),
            Self::Month => words::THIS_MONTH.to_owned(),
            Self::After(a) => format!("{} {}", words::AFTER, day(a)),
            Self::Before(b) => format!("{} {}", words::BEFORE, day(b)),
            Self::Between(a, b) => {
                let before = words::BEFORE.to_lowercase();
                format!("{} {}, {before} {}", words::AFTER, day(a), day(b))
            }
        }
    }

    /// This range with `day` as the day after which.
    #[must_use]
    pub const fn after(self, day: i64) -> Self {
        match self {
            Self::Before(b) | Self::Between(_, b) if b > day => Self::Between(day, b),
            _ => Self::After(day),
        }
    }

    /// This range with `day` as the day before which.
    #[must_use]
    pub const fn before(self, day: i64) -> Self {
        match self {
            Self::After(a) | Self::Between(a, _) if a < day => Self::Between(a, day),
            _ => Self::Before(day),
        }
    }

    /// The days it names: after which, before which.
    #[must_use]
    pub const fn days(self) -> (Option<i64>, Option<i64>) {
        match self {
            Self::After(a) => (Some(a), None),
            Self::Before(b) => (None, Some(b)),
            Self::Between(a, b) => (Some(a), Some(b)),
            _ => (None, None),
        }
    }
}

/// `2026-12-01`.
fn iso(day: i64) -> String {
    let d = Date::of_day(day);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// The day `2026-12-01` names.
fn day_of(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // H. Hinnant's `days_from_civil`, the inverse of `Date::of_day`.
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    // 30 February isn't a day.
    (i64::from(Date::of_day(days).day) == d).then_some(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Zone;

    /// 23 December 2026, 03:30 in UTC+6 (21:30 on the 22nd in UTC).
    const NOW_MS: i64 = 1_797_975_000_000;

    fn dhaka() -> Calendar {
        Calendar {
            zone: Zone::fixed(6 * 3_600),
            ..Calendar::default()
        }
    }

    #[test]
    fn days_read_back_as_written() {
        for day in [0, 59, 60, 11_016, 20_810, 20_811] {
            assert_eq!(day_of(&iso(day)), Some(day), "{}", iso(day));
        }
        for wrong in ["2026-02-30", "2026-13-01", "2026-12", "yesterday", ""] {
            assert_eq!(day_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn today_starts_at_the_persons_own_midnight() {
        let now = Minute::of_unix_ms(NOW_MS);
        let here = dhaka();
        assert_eq!(iso(here.day(NOW_MS)), "2026-12-23");
        // Midnight there is 18:00 on the 22nd at the server: the 21st is
        // the day left out.
        let text = DateRange::Today.set_in("rail", now, &here);
        assert_eq!(text, "rail after:2026-12-21");
        assert_eq!(DateRange::of(&text, now, &here), DateRange::Today);
        assert_eq!(
            DateRange::Week.said(now, &here),
            ["after:2026-12-15"],
            "seven days with today"
        );
        // In UTC, it is still the 22nd.
        let utc = Calendar::default();
        assert_eq!(DateRange::Today.said(now, &utc), ["after:2026-12-21"]);
    }

    #[test]
    fn a_day_picked_shows_in_the_chip_and_joins_the_other_end() {
        let now = Minute::of_unix_ms(NOW_MS);
        let here = dhaka();
        let read = |text: &str| DateRange::of(text, now, &here);
        let picked = read("before:2026-12-10").after(day_of("2025-12-01").unwrap_or(0));
        assert_eq!(
            picked.label(now, &here),
            "After 1 December 2025, before 10 December"
        );
        assert_eq!(
            picked.set_in("rail before:2026-12-10", now, &here),
            "rail after:2025-12-01 before:2026-12-10"
        );
        assert_eq!(
            read("before:2026-12-10").after(20_900),
            DateRange::After(20_900),
            "past the other end: that end goes"
        );
        assert_eq!(read("after:soon"), DateRange::Any);
        for preset in DateRange::PRESETS {
            assert_eq!(read(&preset.set_in("x", now, &here)), preset);
        }
    }
}
