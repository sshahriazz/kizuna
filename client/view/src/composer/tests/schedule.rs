//! When a message written in the composer goes later.

use super::super::schedule::{MORNING, at, check, in_an_hour, scheduled, tomorrow, tomorrow_label};
use crate::channel::{Calendar, DateWords, Zone};

/// Wednesday, 23 December 2026, 12:00 UTC.
const NOON: i64 = 1_798_027_200_000;
const HOUR: i64 = 3_600_000;

fn calendar(zone: Zone) -> Calendar {
    Calendar {
        zone,
        words: DateWords::english(),
    }
}

#[test]
fn tomorrow_is_nine_in_the_morning_where_you_are() {
    let utc = calendar(Zone::UTC);
    assert_eq!(tomorrow(&utc, NOON), NOON + 21 * HOUR);
    let dhaka = calendar(Zone::fixed(6 * 3600));
    assert_eq!(tomorrow(&dhaka, NOON), NOON + 15 * HOUR);
    assert_eq!(
        scheduled(&utc, tomorrow(&utc, NOON)),
        "Scheduled for Thursday, 24 December 2026, 09:00."
    );
    assert_eq!(tomorrow_label(&utc), "Tomorrow at 09:00");
}

#[test]
fn nine_is_nine_on_both_sides_of_a_clock_change() {
    // The clocks go an hour ahead at 01:00 UTC on the 24th.
    let change = NOON + 13 * HOUR;
    let zone = Zone::with_changes(0, [(change, 3600)]);
    let calendar = calendar(zone.clone());
    let morning = tomorrow(&calendar, NOON);
    assert_eq!(zone.local(morning).minute, MORNING);
    assert_eq!(morning, NOON + 20 * HOUR);
    let day = zone.local(NOON).day;
    assert_eq!(at(&calendar, day, 12 * 60), NOON, "before it, as it was");
}

#[test]
fn it_waits_from_a_minute_to_120_days() {
    assert!(check(in_an_hour(NOON), NOON).is_ok());
    assert!(check(NOON + 1_000, NOON).is_err());
    assert!(check(NOON - HOUR, NOON).is_err());
    assert!(check(NOON + 121 * 24 * HOUR, NOON).is_err());
}
