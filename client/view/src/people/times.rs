//! Time on the people screens: someone's local time against yours ("18:20 local time, 7 hours
//! ahead of you", the sample's), when do not disturb or a status ends, and the custom status
//! editor's "Clear after" choices. Every time comes in as Unix ms (the host's wall clock) and
//! the person's [`Calendar`]; nothing here reads a clock.

use crate::channel::{Calendar, Date, Zone};

/// Milliseconds in a minute, an hour, a day.
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

/// How long a status may last (the contract's `STATUS_EXPIRY_MAX_DAYS`).
pub const EXPIRY_MAX_MS: i64 = 8 * DAY_MS;

/// Someone's local time now and how it compares with yours: ("18:20", "7 hours ahead of you").
/// `theirs_s` is their zone's offset now, in seconds east of UTC.
#[must_use]
pub fn local_time(calendar: &Calendar, now_ms: i64, theirs_s: i32) -> (String, String) {
    let mine_s = calendar.zone.offset_at(now_ms);
    let at = Zone::fixed(theirs_s).local(now_ms);
    let time = calendar.words.time(at.minute);
    let diff_min = (theirs_s - mine_s) / 60;
    (time, compared(diff_min))
}

/// "same time as you", "1 hour ahead of you", "5½ hours behind you", "45 minutes ahead of you"
/// (the sample's).
fn compared(diff_min: i32) -> String {
    let span = |m: i32| {
        let (h, r) = (m / 60, m % 60);
        match (h, r) {
            (0, r) => format!("{r} minutes"),
            (1, 0) => "1 hour".to_owned(),
            (h, 0) => format!("{h} hours"),
            (h, 30) => format!("{h}½ hours"),
            (h, r) => format!("{h} hours {r} minutes"),
        }
    };
    match diff_min {
        0 => "same time as you".to_owned(),
        d if d > 0 => format!("{} ahead of you", span(d)),
        d => format!("{} behind you", span(-d)),
    }
}

/// "18:20 local time, 7 hours ahead of you" (the sample's).
#[must_use]
pub fn local_time_line(time: &str, compared: &str) -> String {
    format!("{time} local time, {compared}")
}

/// When `until_ms` is, said from `now_ms` on the person's calendar: "14:30" today, "tomorrow
/// 09:00", else the weekday and time.
#[must_use]
pub fn when(calendar: &Calendar, until_ms: i64, now_ms: i64) -> String {
    let at = calendar.zone.local(until_ms);
    let today = calendar.day(now_ms);
    let time = calendar.words.time(at.minute);
    match at.day.saturating_sub(today) {
        ..=0 => time,
        1 => format!("tomorrow {time}"),
        _ => {
            let weekday = Date::of_day(at.day).weekday;
            let name = calendar
                .words
                .weekdays
                .get(usize::from(weekday))
                .map_or("", String::as_str);
            format!("{name} {time}")
        }
    }
}

/// The start of the day after `now_ms`'s, on the person's calendar (Unix ms).
#[must_use]
pub fn tomorrow(calendar: &Calendar, now_ms: i64) -> i64 {
    day_start(calendar, calendar.day(now_ms) + 1, now_ms)
}

/// The first Unix ms of `day` on the person's calendar (its offset taken near `near_ms`).
fn day_start(calendar: &Calendar, day: i64, near_ms: i64) -> i64 {
    let offset_ms = i64::from(calendar.zone.offset_at(near_ms)) * 1000;
    day.saturating_mul(DAY_MS).saturating_sub(offset_ms)
}

/// The custom status editor's "Clear after" choices (the sample's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClearAfter {
    Never,
    Minutes30,
    Hour1,
    Hours4,
    Today,
    ThisWeek,
}

impl ClearAfter {
    /// Every choice, in the select's order.
    pub const ALL: [Self; 6] = [
        Self::Never,
        Self::Minutes30,
        Self::Hour1,
        Self::Hours4,
        Self::Today,
        Self::ThisWeek,
    ];

    /// Its words in the select.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Don't clear",
            Self::Minutes30 => "30 minutes",
            Self::Hour1 => "1 hour",
            Self::Hours4 => "4 hours",
            Self::Today => "Today",
            Self::ThisWeek => "This week",
        }
    }

    /// When a status set at `now_ms` clears (`None`: never): the end of today or of Sunday on
    /// the person's calendar, at most [`EXPIRY_MAX_MS`] ahead.
    #[must_use]
    pub fn expires_at(self, calendar: &Calendar, now_ms: i64) -> Option<i64> {
        let at = match self {
            Self::Never => return None,
            Self::Minutes30 => now_ms + 30 * MINUTE_MS,
            Self::Hour1 => now_ms + HOUR_MS,
            Self::Hours4 => now_ms + 4 * HOUR_MS,
            Self::Today => tomorrow(calendar, now_ms),
            Self::ThisWeek => {
                let today = calendar.day(now_ms);
                // 0 is Monday: the day after Sunday starts the next week.
                let left = 7 - i64::from(Date::of_day(today).weekday);
                day_start(calendar, today + left, now_ms)
            }
        };
        Some(at.min(now_ms + EXPIRY_MAX_MS))
    }
}

/// A ready-made status (the sample's suggestions): its emoji, words and how long it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suggestion {
    pub emoji: &'static str,
    pub text: &'static str,
    pub clears: ClearAfter,
}

/// The suggestions, in the editor's order (the sample's).
pub const SUGGESTIONS: [Suggestion; 5] = [
    Suggestion {
        emoji: "📅",
        text: "In a meeting",
        clears: ClearAfter::Hour1,
    },
    Suggestion {
        emoji: "🚌",
        text: "Commuting",
        clears: ClearAfter::Minutes30,
    },
    Suggestion {
        emoji: "🤒",
        text: "Out sick",
        clears: ClearAfter::Today,
    },
    Suggestion {
        emoji: "🌴",
        text: "On holiday",
        clears: ClearAfter::Never,
    },
    Suggestion {
        emoji: "🏡",
        text: "Working remotely",
        clears: ClearAfter::Today,
    },
];

impl Suggestion {
    /// "📅 In a meeting, clears: 1 hour" (the sample's).
    #[must_use]
    pub fn label(&self) -> String {
        format!(
            "{} {}, clears: {}",
            self.emoji,
            self.text,
            self.clears.label()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-08 12:00 UTC, a Tuesday.
    const NOON: i64 = 1_796_731_200_000;

    fn utc() -> Calendar {
        Calendar::default()
    }

    #[test]
    fn local_time_says_how_far_ahead_or_behind() {
        let cal = utc();
        assert_eq!(
            local_time(&cal, NOON, 7 * 3600),
            ("19:00".into(), "7 hours ahead of you".into())
        );
        assert_eq!(local_time(&cal, NOON, 0).1, "same time as you");
        assert_eq!(local_time(&cal, NOON, 3600).1, "1 hour ahead of you");
        assert_eq!(
            local_time(&cal, NOON, -(5 * 3600 + 1800)).1,
            "5½ hours behind you"
        );
        assert_eq!(local_time(&cal, NOON, 45 * 60).1, "45 minutes ahead of you");
        assert_eq!(
            local_time_line("19:00", "7 hours ahead of you"),
            "19:00 local time, 7 hours ahead of you"
        );
    }

    #[test]
    fn clear_after_ends_today_or_on_sunday_within_eight_days() {
        let cal = utc();
        assert_eq!(ClearAfter::Never.expires_at(&cal, NOON), None);
        assert_eq!(
            ClearAfter::Minutes30.expires_at(&cal, NOON),
            Some(NOON + 30 * MINUTE_MS)
        );
        // The end of today: midnight.
        assert_eq!(
            ClearAfter::Today.expires_at(&cal, NOON),
            Some(NOON + 12 * HOUR_MS)
        );
        // Tuesday noon: the week ends at Monday's midnight, 5½ days on.
        assert_eq!(
            ClearAfter::ThisWeek.expires_at(&cal, NOON),
            Some(NOON + 5 * DAY_MS + 12 * HOUR_MS)
        );
        assert_eq!(tomorrow(&cal, NOON), NOON + 12 * HOUR_MS);
        assert_eq!(SUGGESTIONS[0].label(), "📅 In a meeting, clears: 1 hour");
    }

    #[test]
    fn when_says_today_tomorrow_or_the_weekday() {
        let cal = utc();
        assert_eq!(when(&cal, NOON + 2 * HOUR_MS, NOON), "14:00");
        assert_eq!(when(&cal, NOON + DAY_MS, NOON), "tomorrow 12:00");
        assert_eq!(when(&cal, NOON + 3 * DAY_MS, NOON), "Friday 12:00");
    }
}
