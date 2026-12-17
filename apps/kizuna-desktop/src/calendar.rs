//! The person's calendar for message times and day dividers (S4): this device's time zone,
//! with its summer-time changes, and English date words. A profile's own time zone takes its
//! place when profiles carry one (F-S4). Also the zone's IANA name and now in another zone,
//! for the do not disturb schedule (S10).

use jiff::Timestamp;
use jiff::tz::TimeZone;
use kizuna_client_core::backend::LocalTime;
use kizuna_client_view::channel::{Calendar, DateWords, Zone};

/// How far back and ahead the zone's changes are read: messages older than this take the
/// offset in force then (a summer-time hour may be off on a message years old).
const YEARS_BACK: i64 = 5;
const YEARS_AHEAD: i64 = 1;
const MS_PER_YEAR: i64 = 365 * 24 * 60 * 60 * 1000;

/// This device's calendar, its zone read from the system (UTC if it can't be).
#[must_use]
pub fn device() -> Calendar {
    Calendar {
        zone: zone(&TimeZone::system(), Timestamp::now().as_millisecond()),
        words: DateWords::english(),
    }
}

/// This device's zone by its IANA name ("Africa/Lagos"; empty if the system doesn't say).
#[must_use]
pub fn device_zone_name() -> String {
    TimeZone::system()
        .iana_name()
        .unwrap_or_default()
        .to_owned()
}

/// The day of the week (0 Monday) and the minute of the day at `unix_ms` in the IANA zone
/// `name` (a schedule saved on another device), if this device knows the zone.
#[must_use]
pub fn local_in(name: &str, unix_ms: i64) -> Option<LocalTime> {
    let tz = TimeZone::get(name).ok()?;
    let at = Timestamp::from_millisecond(unix_ms).ok()?.to_zoned(tz);
    let minute = i32::from(at.hour()) * 60 + i32::from(at.minute());
    Some(LocalTime {
        weekday: u32::try_from(at.weekday().to_monday_zero_offset()).ok()?,
        minute: u32::try_from(minute).ok()?,
    })
}

/// How far the time zone `name` (an IANA name, as a profile carries it) is from UTC at Unix ms
/// `at_ms`, in seconds east; `None` if the time zone database doesn't know it. Someone's local
/// time on their profile (S11).
#[must_use]
pub fn offset_in(name: &str, at_ms: i64) -> Option<i32> {
    let tz = TimeZone::get(name).ok()?;
    let at = Timestamp::from_millisecond(at_ms).ok()?;
    Some(tz.to_offset(at).seconds())
}

/// `tz` as the view model's zone, around `now_ms`.
fn zone(tz: &TimeZone, now_ms: i64) -> Zone {
    let at = |ms: i64| Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH);
    let from = at(now_ms.saturating_sub(YEARS_BACK * MS_PER_YEAR));
    let until = at(now_ms.saturating_add(YEARS_AHEAD * MS_PER_YEAR));
    let base = tz.to_offset(from).seconds();
    let changes = tz
        .following(from)
        .take_while(|t| t.timestamp() < until)
        .map(|t| (t.timestamp().as_millisecond(), t.offset().seconds()));
    Zone::with_changes(base, changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_zone_has_no_changes_and_its_offset() {
        let tz = TimeZone::fixed(jiff::tz::offset(6));
        let zone = zone(&tz, 1_800_000_000_000);
        assert_eq!(zone, Zone::fixed(6 * 3600));
    }

    #[test]
    fn a_named_zone_has_its_offset_and_an_unknown_name_none() {
        assert_eq!(offset_in("UTC", 1_800_000_000_000), Some(0));
        assert_eq!(offset_in("Not/AZone", 1_800_000_000_000), None);
        if TimeZone::get("Asia/Tokyo").is_ok() {
            assert_eq!(offset_in("Asia/Tokyo", 1_800_000_000_000), Some(9 * 3600));
        }
    }

    #[test]
    fn a_zone_with_summer_time_changes_its_offset() {
        let Ok(tz) = TimeZone::get("Europe/Lisbon") else {
            return; // no tz database on this machine
        };
        // 2026-01-15 and 2026-07-15, noon UTC.
        let zone = zone(&tz, 1_768_478_400_000);
        assert_eq!(zone.offset_at(1_768_478_400_000), 0);
        assert_eq!(zone.offset_at(1_784_116_800_000), 3600);
    }

    #[test]
    fn another_zone_reads_its_own_day_and_minute() {
        if TimeZone::get("Asia/Tokyo").is_err() {
            return; // no tz database on this machine
        }
        // 2026-12-08 (a Tuesday) 20:00 UTC is Wednesday 05:00 in Tokyo.
        let at = local_in("Asia/Tokyo", 1_796_760_000_000);
        assert_eq!(
            at,
            Some(LocalTime {
                weekday: 2,
                minute: 5 * 60
            })
        );
        assert_eq!(local_in("Not/AZone", 0), None);
    }
}
