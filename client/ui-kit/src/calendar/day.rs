//! Days and times of day with no zone: the civil (proleptic Gregorian) calendar the date
//! picker, the calendar and the time field work in. Plain numbers, no clock and no time zone:
//! "today" is the caller's (the app knows the person's zone; tests and the Gallery fix it).
//!
//! The arithmetic is Howard Hinnant's `days_from_civil` and `civil_from_days` (public domain
//! algorithms, written here from their description), so the kit takes no date crate for it.

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// Monday first, as ISO 8601 counts them.
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// Days since Monday (Monday is 0, Sunday 6).
    #[must_use]
    pub const fn days_from_monday(self) -> u8 {
        self as u8
    }

    /// The weekday `n` days after Monday (wrapping).
    #[must_use]
    pub const fn nth_from_monday(n: i64) -> Self {
        Self::ALL[n.rem_euclid(7) as usize]
    }

    /// The day `n` days after this one (wrapping).
    #[must_use]
    pub const fn plus(self, n: i64) -> Self {
        Self::nth_from_monday(self.days_from_monday() as i64 + n)
    }

    /// Days from `start` forward to this one (0 to 6).
    #[must_use]
    pub const fn since(self, start: Self) -> u8 {
        (self.days_from_monday() + 7 - start.days_from_monday()) % 7
    }
}

/// A day of the civil calendar: a year, a month (1–12) and a day of the month, always valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Day {
    year: i32,
    month: u8,
    day: u8,
}

impl Day {
    /// The day, if `month` and `day` exist in `year`.
    #[must_use]
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let valid = (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month);
        valid.then_some(Self { year, month, day })
    }

    #[must_use]
    pub const fn year(self) -> i32 {
        self.year
    }

    /// 1 (January) to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// 1 to 31.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// Days since 1970-01-01 (negative before it).
    #[must_use]
    pub fn to_days(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let march_based = (month + 9) % 12;
        let day_of_year = (153 * march_based + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The day `days` after 1970-01-01. Years are kept within `i32`.
    #[must_use]
    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let march_based = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * march_based + 2) / 5 + 1;
        let month = if march_based < 10 {
            march_based + 3
        } else {
            march_based - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(if year < 0 { i32::MIN } else { i32::MAX }),
            month: u8::try_from(month).unwrap_or(1),
            day: u8::try_from(day).unwrap_or(1),
        }
    }

    #[must_use]
    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday, three days after a Monday.
        Weekday::nth_from_monday(self.to_days() + 3)
    }

    /// The day `n` days later (earlier when negative).
    #[must_use]
    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.to_days() + n)
    }

    /// The same day of the month `n` months later (earlier when negative), on the month's last
    /// day where it has fewer days (31 January plus a month is 28 or 29 February).
    #[must_use]
    pub fn add_months(self, n: i32) -> Self {
        let index = i64::from(self.year) * 12 + i64::from(self.month) - 1 + i64::from(n);
        let year = i32::try_from(index.div_euclid(12)).unwrap_or(self.year);
        let month = u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
        let day = self.day.min(days_in_month(year, month));
        Self { year, month, day }
    }

    /// The first day of this day's month.
    #[must_use]
    pub const fn first_of_month(self) -> Self {
        Self {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }

    /// The number of days in this day's month.
    #[must_use]
    pub fn month_length(self) -> u8 {
        days_in_month(self.year, self.month)
    }

    /// Whether `self` and `other` are in the same month of the same year.
    #[must_use]
    pub const fn same_month(self, other: Self) -> bool {
        self.year == other.year && self.month == other.month
    }
}

impl std::fmt::Display for Day {
    /// ISO 8601 (`2026-12-08`): for logs and tests, never for people (see `DateLocale`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Whether `year` has a 29 February.
#[must_use]
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The days in `month` (1–12) of `year`; 0 for a month that doesn't exist.
#[must_use]
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// A time of day to the minute (00:00 to 23:59), with no zone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Time {
    hour: u8,
    minute: u8,
}

impl Time {
    /// Midnight, the start of a day.
    pub const MIDNIGHT: Self = Self { hour: 0, minute: 0 };

    /// The time, if `hour` is 0–23 and `minute` 0–59.
    #[must_use]
    pub const fn new(hour: u8, minute: u8) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self { hour, minute })
        } else {
            None
        }
    }

    /// 0 to 23.
    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    /// 0 to 59.
    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }
}

impl std::fmt::Display for Time {
    /// 24-hour `09:30`: for logs and tests (see `DateLocale` for people).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> Day {
        Day::new(y, m, d).expect("a real day")
    }

    #[test]
    fn days_count_from_1970_both_ways() {
        assert_eq!(day(1970, 1, 1).to_days(), 0);
        assert_eq!(day(2000, 3, 1).to_days(), 11_017);
        assert_eq!(day(1969, 12, 31).to_days(), -1);
        for days in [-800_000, -1, 0, 1, 59, 60, 11_016, 20_795, 400_000] {
            assert_eq!(Day::from_days(days).to_days(), days, "{days}");
        }
        assert_eq!(Day::from_days(20_795), day(2026, 12, 8));
    }

    #[test]
    fn weekdays_months_and_leap_years() {
        assert_eq!(day(1970, 1, 1).weekday(), Weekday::Thursday);
        assert_eq!(day(2026, 12, 8).weekday(), Weekday::Tuesday);
        assert_eq!(day(2024, 2, 29).weekday(), Weekday::Thursday);
        assert!(Day::new(2023, 2, 29).is_none() && Day::new(2026, 13, 1).is_none());
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(Weekday::Sunday.since(Weekday::Monday), 6);
        assert_eq!(Weekday::Monday.since(Weekday::Sunday), 1);
        assert_eq!(Weekday::Saturday.plus(2), Weekday::Monday);
    }

    #[test]
    fn months_add_to_the_last_day_when_shorter() {
        assert_eq!(day(2026, 1, 31).add_months(1), day(2026, 2, 28));
        assert_eq!(day(2024, 1, 31).add_months(1), day(2024, 2, 29));
        assert_eq!(day(2026, 12, 8).add_months(1), day(2027, 1, 8));
        assert_eq!(day(2026, 1, 8).add_months(-1), day(2025, 12, 8));
        assert_eq!(day(2026, 3, 31).add_months(-13), day(2025, 2, 28));
        assert_eq!(day(2026, 12, 31).add_days(1), day(2027, 1, 1));
    }

    #[test]
    fn times_stay_inside_a_day() {
        assert_eq!(
            Time::new(9, 30).map(|t| t.to_string()),
            Some("09:30".into())
        );
        assert!(Time::new(24, 0).is_none() && Time::new(23, 60).is_none());
        assert_eq!(Time::default(), Time::MIDNIGHT);
    }
}
