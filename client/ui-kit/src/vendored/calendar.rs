// Adapted from gpui-base 0.13.0, `src/calendar.rs` (`Matcher`; `CalendarState`'s choosing,
// month paging, keyboard day and `handle_key`; `days_in_month`), Copyright 2024 - 2026
// Longbridge, Apache-2.0 (see `LICENSE-APACHE` and `NOTICE`).
// Changed for Kizuna: the kit's own `Day` in place of jiff's `civil::Date` (no date crate); plain
// data with no window, focus handle, events or drawing (the kit's `Calendar` view owns those);
// the keyboard's day (`cursor`) is always set and readable, where gpui-base kept a private
// `Option` (R2: the cursor wasn't visible or announced); today is the caller's, not the system
// clock's; the first weekday is the locale's, not always Sunday; one month shown, with no month
// or year views, no year pages and no range choice (a range is two pickers until docs/04 draws
// one); a key outcome says whether a day was picked or refused.

use std::rc::Rc;

use crate::calendar::{Day, Weekday};

/// Days that can't be chosen ("no dates in the past", "weekdays only").
pub enum Matcher {
    /// These weekdays.
    DayOfWeek(Vec<Weekday>),
    /// Before `before` or after `after`.
    Outside {
        before: Option<Day>,
        after: Option<Day>,
    },
    /// From `from` to `to`, both included.
    Within { from: Option<Day>, to: Option<Day> },
    /// Whatever the function says.
    Custom(Box<dyn Fn(Day) -> bool>),
}

impl Matcher {
    /// Whether `day` is one of them.
    #[must_use]
    pub fn matched(&self, day: Day) -> bool {
        match self {
            Self::DayOfWeek(days) => days.contains(&day.weekday()),
            Self::Outside { before, after } => {
                before.is_some_and(|x| day < x) || after.is_some_and(|x| day > x)
            }
            Self::Within { from, to } => {
                !from.is_some_and(|x| day < x) && !to.is_some_and(|x| day > x)
            }
            Self::Custom(f) => f(day),
        }
    }
}

impl std::fmt::Debug for Matcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DayOfWeek(days) => f.debug_tuple("DayOfWeek").field(days).finish(),
            Self::Outside { before, after } => f
                .debug_struct("Outside")
                .field("before", before)
                .field("after", after)
                .finish(),
            Self::Within { from, to } => f
                .debug_struct("Within")
                .field("from", from)
                .field("to", to)
                .finish(),
            Self::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}

/// What a key did to the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyOutcome {
    /// The cursor moved (and the month with it, when it left the month).
    Moved,
    /// Enter or Space chose the cursor's day.
    Picked(Day),
    /// Enter or Space on a day that can't be chosen: nothing changed.
    Refused,
    /// Not a calendar key.
    Unhandled,
}

/// A month on screen, the day chosen, and the keyboard's day.
#[derive(Debug, Clone)]
pub struct CalendarState {
    chosen: Option<Day>,
    /// The first day of the month shown.
    month: Day,
    /// The keyboard's day: always in the month shown.
    cursor: Day,
    today: Day,
    unavailable: Option<Rc<Matcher>>,
}

impl CalendarState {
    /// Today's month, the cursor on today, nothing chosen.
    #[must_use]
    pub fn new(today: Day) -> Self {
        Self {
            chosen: None,
            month: today.first_of_month(),
            cursor: today,
            today,
            unavailable: None,
        }
    }

    #[must_use]
    pub const fn chosen(&self) -> Option<Day> {
        self.chosen
    }

    #[must_use]
    pub const fn cursor(&self) -> Day {
        self.cursor
    }

    /// The first day of the month shown.
    #[must_use]
    pub const fn month(&self) -> Day {
        self.month
    }

    #[must_use]
    pub const fn today(&self) -> Day {
        self.today
    }

    /// Today moved on (the app's clock passed midnight).
    pub const fn set_today(&mut self, today: Day) {
        self.today = today;
    }

    pub fn set_unavailable(&mut self, matcher: Option<Matcher>) {
        self.unavailable = matcher.map(Rc::new);
    }

    /// Whether `day` can't be chosen.
    #[must_use]
    pub fn is_unavailable(&self, day: Day) -> bool {
        self.unavailable.as_ref().is_some_and(|m| m.matched(day))
    }

    /// Shows `day` chosen (or nothing), its month, the cursor on it (on today for nothing).
    /// Returns `false`, changing nothing, for a day that can't be chosen.
    pub fn set_chosen(&mut self, day: Option<Day>) -> bool {
        if day.is_some_and(|d| self.is_unavailable(d)) {
            return false;
        }
        self.chosen = day;
        self.focus_day(day.unwrap_or(self.today));
        true
    }

    /// Chooses `day` if it can be chosen.
    pub fn select(&mut self, day: Day) -> bool {
        if self.is_unavailable(day) {
            return false;
        }
        self.chosen = Some(day);
        self.focus_day(day);
        true
    }

    /// Moves the cursor to `day`, paging to its month.
    pub fn focus_day(&mut self, day: Day) {
        self.cursor = day;
        self.month = day.first_of_month();
    }

    /// Shows the month `months` away; the cursor keeps its day of the month (on the month's
    /// last day where it is shorter).
    pub fn page(&mut self, months: i32) {
        let day = self.cursor.add_months(months);
        self.focus_day(day);
    }

    /// The weeks of the month shown, each from `first`: the days before and after the month
    /// fill the first and last weeks.
    #[must_use]
    pub fn weeks(&self, first: Weekday) -> Vec<[Day; 7]> {
        weeks_of(self.month, first)
    }

    /// The WAI-ARIA date grid's keys (gpui-base's `handle_key`): ← → a day, ↑ ↓ a week, Home and
    /// End the week's ends, Page Up and Page Down a month (with Shift a year), Enter or Space
    /// choose. `key` is GPUI's key name.
    pub fn handle_key(&mut self, key: &str, shift: bool, first: Weekday) -> KeyOutcome {
        let day = self.cursor;
        let back = i64::from(day.weekday().since(first));
        let target = match key {
            "left" => day.add_days(-1),
            "right" => day.add_days(1),
            "up" => day.add_days(-7),
            "down" => day.add_days(7),
            "home" => day.add_days(-back),
            "end" => day.add_days(6 - back),
            "pageup" => day.add_months(if shift { -12 } else { -1 }),
            "pagedown" => day.add_months(if shift { 12 } else { 1 }),
            "enter" | "space" => {
                return if self.select(day) {
                    KeyOutcome::Picked(day)
                } else {
                    KeyOutcome::Refused
                };
            }
            _ => return KeyOutcome::Unhandled,
        };
        self.focus_day(target);
        KeyOutcome::Moved
    }
}

/// The weeks `month`'s days fall in, each from `first` (gpui-base's `days_in_month`).
#[must_use]
pub fn weeks_of(month: Day, first: Weekday) -> Vec<[Day; 7]> {
    let first_day = month.first_of_month();
    let offset = i64::from(first_day.weekday().since(first));
    let start = first_day.add_days(-offset);
    let count = i64::from(first_day.month_length()) + offset;
    let weeks = (count + 6) / 7;
    (0..weeks)
        .map(|w| std::array::from_fn(|d| start.add_days(w * 7 + d as i64)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> Day {
        Day::new(y, m, d).expect("a real day")
    }

    #[test]
    fn the_keyboard_moves_pages_and_chooses() {
        // gpui-base's `calendar_keyboard_moves_pages_and_selects`, on a Monday-first week.
        let mut s = CalendarState::new(day(2026, 1, 15));
        assert!(s.set_chosen(Some(day(2026, 1, 30))));
        let first = Weekday::Monday;
        assert_eq!(s.handle_key("right", false, first), KeyOutcome::Moved);
        assert_eq!(s.handle_key("right", false, first), KeyOutcome::Moved);
        assert_eq!(s.cursor(), day(2026, 2, 1));
        assert_eq!(s.month(), day(2026, 2, 1), "the month follows the cursor");
        s.handle_key("up", false, first);
        assert_eq!(s.cursor(), day(2026, 1, 25));
        s.handle_key("pagedown", false, first);
        assert_eq!(s.cursor(), day(2026, 2, 25));
        s.handle_key("pageup", true, first);
        assert_eq!(s.cursor(), day(2025, 2, 25));
        s.handle_key("home", false, first);
        assert_eq!(s.cursor(), day(2025, 2, 24), "the Monday");
        s.handle_key("end", false, first);
        assert_eq!(s.cursor(), day(2025, 3, 2), "the Sunday, in March");
        assert_eq!(
            s.handle_key("enter", false, first),
            KeyOutcome::Picked(day(2025, 3, 2))
        );
        assert_eq!(s.chosen(), Some(day(2025, 3, 2)));
        assert_eq!(s.handle_key("x", false, first), KeyOutcome::Unhandled);
    }

    #[test]
    fn unavailable_days_are_reached_but_not_chosen() {
        let mut s = CalendarState::new(day(2026, 12, 8));
        s.set_unavailable(Some(Matcher::Outside {
            before: Some(day(2026, 12, 8)),
            after: None,
        }));
        s.handle_key("left", false, Weekday::Monday);
        assert_eq!(s.cursor(), day(2026, 12, 7));
        assert_eq!(
            s.handle_key("space", false, Weekday::Monday),
            KeyOutcome::Refused
        );
        assert_eq!(s.chosen(), None);
        assert!(!s.set_chosen(Some(day(2026, 1, 1))));
        assert!(Matcher::DayOfWeek(vec![Weekday::Sunday]).matched(day(2026, 12, 13)));
        let within = Matcher::Within {
            from: Some(day(2026, 12, 1)),
            to: Some(day(2026, 12, 31)),
        };
        assert!(within.matched(day(2026, 12, 31)) && !within.matched(day(2027, 1, 1)));
    }

    #[test]
    fn weeks_fill_from_the_locales_first_day() {
        let monday = weeks_of(day(2026, 12, 1), Weekday::Monday);
        assert_eq!(monday.len(), 5);
        assert_eq!(monday[0][0], day(2026, 11, 30));
        assert_eq!(monday[4][6], day(2027, 1, 3));
        let sunday = weeks_of(day(2026, 2, 1), Weekday::Sunday);
        assert_eq!(sunday.len(), 4, "February 2026 starts on a Sunday");
        assert_eq!(sunday[0][0], day(2026, 2, 1));
        let paged = {
            let mut s = CalendarState::new(day(2026, 1, 31));
            s.page(1);
            s.cursor()
        };
        assert_eq!(paged, day(2026, 2, 28));
    }
}
