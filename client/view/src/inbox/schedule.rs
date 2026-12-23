//! The do not disturb schedule as its dialog edits it (docs/04 §9.11 "DND
//! schedule: setting rows, switch, time fields, day chips"; the sample's
//! words): on or off, from and to, which days (seven toggles, Monday
//! first), whether urgent mentions pass, and the summary line ("Weekdays, 18:00 to 09:00", "Off").
//!
//! Plain data with no engine read: the dialog starts from the saved
//! schedule ([`ScheduleForm::of`]) and saves [`ScheduleForm::schedule`].

use kizuna_client_core::backend::readstate::limits;
use kizuna_client_core::backend::{DndSchedule, LocalTime};

use super::words;
use crate::channel::{Date, DateWords, Zone};

/// Monday to Friday (bit 0 Monday).
pub const WEEKDAYS: u32 = 0b001_1111;
/// The days of a week.
const DAYS: usize = 7;
/// Saturday and Sunday.
pub const WEEKENDS: u32 = 0b110_0000;

/// The sets of days the summary has a name for.
const PRESETS: [(&str, u32); 3] = [
    (words::EVERY_DAY, limits::ALL_DAYS),
    (words::WEEKDAYS, WEEKDAYS),
    (words::WEEKENDS, WEEKENDS),
];

/// The schedule being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScheduleForm {
    pub enabled: bool,
    /// Minutes past midnight.
    pub from_minute: u32,
    pub to_minute: u32,
    /// Bit 0 Monday … bit 6 Sunday.
    pub days: u32,
    pub urgent: bool,
}

impl Default for ScheduleForm {
    /// Off, 18:00 to 09:00 on weekdays, urgent mentions held (the
    /// sample's times and days).
    fn default() -> Self {
        Self {
            enabled: false,
            from_minute: 18 * 60,
            to_minute: 9 * 60,
            days: WEEKDAYS,
            urgent: false,
        }
    }
}

impl ScheduleForm {
    /// The form for `saved` (the default when none is).
    #[must_use]
    pub fn of(saved: Option<&DndSchedule>) -> Self {
        saved.map_or_else(Self::default, |s| Self {
            enabled: s.enabled,
            from_minute: s.from_minute % limits::DAY_MINUTES,
            to_minute: s.to_minute % limits::DAY_MINUTES,
            days: s.days & limits::ALL_DAYS,
            urgent: s.urgent_bypass,
        })
    }

    /// The schedule to save, in `timezone` (an IANA name; empty: the
    /// person's profile's).
    #[must_use]
    pub fn schedule(&self, timezone: &str) -> DndSchedule {
        DndSchedule {
            enabled: self.enabled,
            from_minute: self.from_minute,
            to_minute: self.to_minute,
            days: self.days,
            urgent_bypass: self.urgent,
            timezone: timezone.to_owned(),
        }
    }

    /// Whether day `index` (0 Monday) is one of its days.
    #[must_use]
    pub const fn has_day(&self, index: usize) -> bool {
        index < DAYS && (self.days >> index) & 1 == 1
    }

    /// Turns day `index` (0 Monday) on or off (an index past Sunday
    /// changes nothing).
    pub const fn set_day(&mut self, index: usize, on: bool) {
        if index < DAYS {
            let bit = 1 << index;
            self.days = if on {
                self.days | bit
            } else {
                self.days & !bit
            };
        }
    }

    /// "Weekdays, 18:00 to 09:00", "Every day, all day", "Mon, Wed, 22:00
    /// to 07:00"; "Off" while it is off.
    #[must_use]
    pub fn summary(&self, dates: &DateWords) -> String {
        if !self.enabled {
            return words::OFF.to_owned();
        }
        let named = PRESETS.iter().find(|(_, days)| *days == self.days);
        let days = match (self.days, named) {
            (0, _) => words::NO_DAYS.to_owned(),
            (_, Some((name, _))) => (*name).to_owned(),
            (days, None) => short_days(days, dates),
        };
        if self.from_minute == self.to_minute {
            format!("{days}{}", words::ALL_DAY)
        } else {
            format!(
                "{days}, {} to {}",
                dates.time(self.from_minute),
                dates.time(self.to_minute)
            )
        }
    }
}

/// A day's name as its chip and the summary write it: its first three
/// letters ("Mon").
#[must_use]
pub fn short_day(name: &str) -> String {
    name.chars().take(3).collect()
}

/// "Mon, Wed, Fri".
fn short_days(days: u32, dates: &DateWords) -> String {
    let names: Vec<String> = dates
        .weekdays
        .iter()
        .enumerate()
        .filter(|(i, _)| (days >> i) & 1 == 1)
        .map(|(_, name)| short_day(name))
        .collect();
    names.join(", ")
}

/// Now in `zone` as a schedule reads it: the weekday (0 Monday) and the
/// minute of the day.
#[must_use]
pub fn local_time(zone: &Zone, unix_ms: i64) -> LocalTime {
    let local = zone.local(unix_ms);
    LocalTime {
        weekday: u32::from(Date::of_day(local.day).weekday),
        minute: local.minute,
    }
}

/// "Lagos" for "Africa/Lagos", "St Johns" for "America/St_Johns".
fn place_of(name: &str) -> String {
    name.rsplit('/')
        .next()
        .unwrap_or_default()
        .replace('_', " ")
}

/// The time zone's line under the times: "Times are in your time zone,
/// Lagos (UTC+1)." for the IANA `name` ("Africa/Lagos") at `offset_s`.
#[must_use]
pub fn zone_line(name: &str, offset_s: i32) -> String {
    words::zone_line(&place_of(name), offset_s)
}

/// The zone a schedule's times are in: the one it was saved in, else (a
/// new schedule, or one saved without) this device's `device` zone. Save
/// keeps it, so a schedule saved on another device stays in its zone.
#[must_use]
pub fn zone_of(saved: Option<&DndSchedule>, device: &str) -> String {
    match saved {
        Some(s) if !s.timezone.is_empty() => s.timezone.clone(),
        _ => device.to_owned(),
    }
}

/// The line under the times for `zone`: this device's (`device`, at
/// `device_offset_s`) says "your time zone"; another names it, with its
/// offset now when the device can read it (`offset_s`).
#[must_use]
pub fn zone_said(zone: &str, device: &str, device_offset_s: i32, offset_s: Option<i32>) -> String {
    if zone.is_empty() || zone == device {
        return zone_line(device, device_offset_s);
    }
    words::saved_zone_line(&place_of(zone), offset_s)
}
