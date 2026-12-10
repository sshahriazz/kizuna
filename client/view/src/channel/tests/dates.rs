//! Dates as the person reads them: days counted in their time zone (summer
//! time included), the catalog's `day_label`, a message's time and how
//! long ago.

use crate::channel::dates::{ago_bucket, label_bucket};
use crate::channel::{Calendar, Date, DateOrder, DateWords, HourCycle, Local, Zone};

use super::{HOUR, MIDNIGHT_MS, MINUTE, NOW_MS, TODAY};

/// Europe/London in 2026: GMT, then BST from 29 March 01:00 UTC to 25
/// October 01:00 UTC.
fn london() -> Zone {
    Zone::with_changes(0, [(1_792_890_000_000, 0), (1_774_746_000_000, 3_600)])
}

#[test]
fn days_are_counted_on_the_proleptic_calendar() {
    let date = |days| {
        let d = Date::of_day(days);
        (d.year, d.month, d.day, d.weekday)
    };
    assert_eq!(date(0), (1970, 1, 1, 3), "a Thursday");
    assert_eq!(date(-1), (1969, 12, 31, 2));
    assert_eq!(date(11_016), (2000, 2, 29, 1), "a leap day");
    assert_eq!(date(TODAY), (2026, 12, 11, 4), "a Friday");
    assert_eq!(date(20_541), (2026, 3, 29, 6), "a Sunday");
}

#[test]
fn a_zone_says_the_day_and_minute_on_its_clocks() {
    assert_eq!(
        Zone::UTC.local(NOW_MS),
        Local {
            day: TODAY,
            minute: 15 * 60
        }
    );
    assert_eq!(Zone::UTC.local(MIDNIGHT_MS - 1).day, TODAY - 1);
    let east = Zone::fixed(14 * 3_600);
    assert_eq!(
        east.local(MIDNIGHT_MS - HOUR).day,
        TODAY,
        "already tomorrow there"
    );
    let west = Zone::fixed(-10 * 3_600);
    assert_eq!(west.local(MIDNIGHT_MS + 9 * HOUR).day, TODAY - 1);
    assert_eq!(
        Zone::UTC.local(-1),
        Local {
            day: -1,
            minute: 1_439
        }
    );
}

#[test]
fn summer_time_moves_the_days_where_it_starts_and_ends() {
    let zone = london();
    let starts = 1_774_746_000_000; // 2026-03-29 01:00 UTC
    assert_eq!(zone.offset_at(starts - 1), 0);
    assert_eq!(zone.offset_at(starts), 3_600);
    assert_eq!(
        zone.local(starts - 1),
        Local {
            day: 20_541,
            minute: 59
        }
    );
    assert_eq!(
        zone.local(starts),
        Local {
            day: 20_541,
            minute: 120
        },
        "02:00 BST"
    );
    // 23:30 UTC on the 28th is still the 28th; on the 29th it is the 30th.
    assert_eq!(zone.local(1_774_740_600_000).day, 20_540);
    assert_eq!(
        zone.local(1_774_827_000_000),
        Local {
            day: 20_542,
            minute: 30
        }
    );
    assert_eq!(Zone::UTC.local(1_774_827_000_000).day, 20_541);
    // Back to GMT on 25 October 01:00 UTC.
    assert_eq!(zone.offset_at(1_792_890_000_000), 0);
    assert_eq!(zone.offset_at(1_792_890_000_000 - 1), 3_600);
}

#[test]
fn the_day_label_names_today_yesterday_the_week_then_the_date() {
    let words = DateWords::english();
    let label = |day| words.day_label(day, TODAY);
    assert_eq!(label(TODAY), "Today");
    assert_eq!(label(TODAY + 1), "Today", "a clock running fast");
    assert_eq!(label(TODAY - 1), "Yesterday");
    assert_eq!(label(TODAY - 2), "Wednesday");
    assert_eq!(label(TODAY - 6), "Saturday");
    assert_eq!(label(TODAY - 7), "Friday, 4 December");
    assert_eq!(label(20_790), "Thursday, 3 December");
    assert_eq!(label(20_154), "Friday, 7 March 2025", "another year's");
}

#[test]
fn the_day_label_follows_the_locale() {
    let words = DateWords {
        order: DateOrder::MonthDayYear,
        today: "Heute".into(),
        ..DateWords::english()
    };
    assert_eq!(words.day_label(TODAY, TODAY), "Heute");
    assert_eq!(words.day_label(20_154, TODAY), "Friday, March 7, 2025");
    assert_eq!(words.day_month(Date::of_day(20_790), false), "December 3");
}

#[test]
fn a_time_reads_by_how_far_back_it_is() {
    let words = DateWords::english();
    let at = |day, minute| words.time_label(Local { day, minute }, TODAY);
    assert_eq!(at(TODAY, 9 * 60 + 14), "09:14");
    assert_eq!(at(TODAY - 1, 17 * 60 + 42), "Yesterday 17:42");
    assert_eq!(at(TODAY - 4, 8 * 60), "Monday 08:00");
    assert_eq!(at(20_790, 0), "03/12/2026 00:00");
    let full = words.full(Local {
        day: 20_795,
        minute: 17 * 60 + 42,
    });
    assert_eq!(full, "Tuesday, 8 December 2026, 17:42");
}

#[test]
fn twelve_hour_clocks_and_numeric_orders() {
    let twelve = DateWords {
        hour_cycle: HourCycle::H12,
        ..DateWords::english()
    };
    assert_eq!(twelve.time(0), "12:00 AM");
    assert_eq!(twelve.time(9 * 60 + 5), "9:05 AM");
    assert_eq!(twelve.time(12 * 60), "12:00 PM");
    assert_eq!(twelve.time(23 * 60 + 59), "11:59 PM");
    let date = Date::of_day(20_790);
    let order = |order, separator| {
        DateWords {
            order,
            separator,
            ..DateWords::english()
        }
        .numeric(date)
    };
    assert_eq!(order(DateOrder::DayMonthYear, '/'), "03/12/2026");
    assert_eq!(order(DateOrder::MonthDayYear, '/'), "12/03/2026");
    assert_eq!(order(DateOrder::YearMonthDay, '-'), "2026-12-03");
}

#[test]
fn a_calendar_writes_times_in_its_zone() {
    let calendar = Calendar {
        zone: Zone::fixed(9 * 3_600),
        words: DateWords::english(),
    };
    let today = calendar.day(NOW_MS);
    assert_eq!(today, TODAY + 1, "midnight has passed in Tokyo");
    let time = calendar.time(NOW_MS, today);
    assert_eq!(time.label, "00:00");
    assert_eq!(time.gutter, "00:00");
    assert_eq!(time.full, "Saturday, 12 December 2026, 00:00");
    let earlier = calendar.time(NOW_MS - 10 * HOUR, today);
    assert_eq!(earlier.label, "Yesterday 14:00");
    assert_eq!(earlier.full, "Friday, 11 December 2026, 14:00");
    assert_eq!(
        calendar.time(NOW_MS - MINUTE, today).label,
        "Yesterday 23:59"
    );
}

#[test]
fn how_long_ago_short_and_in_full() {
    let calendar = Calendar::default();
    let ago = |back| calendar.ago(NOW_MS - back, NOW_MS);
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(ago(30_000), pair("just now", "just now"));
    assert_eq!(ago(MINUTE), pair("1 min ago", "1 minute ago"));
    assert_eq!(ago(5 * MINUTE), pair("5 min ago", "5 minutes ago"));
    assert_eq!(ago(2 * HOUR), pair("2 h ago", "2 hours ago"));
    assert_eq!(ago(25 * HOUR), pair("1 day ago", "1 day ago"));
    assert_eq!(ago(8 * 24 * HOUR), pair("on 3 December", "on 3 December"));
    assert_eq!(
        ago(-HOUR),
        pair("just now", "just now"),
        "a clock running fast"
    );
}

#[test]
fn labels_change_only_when_their_words_do() {
    assert_eq!(label_bucket(TODAY, TODAY), label_bucket(TODAY + 1, TODAY));
    assert_ne!(label_bucket(TODAY, TODAY), label_bucket(TODAY, TODAY + 1));
    assert_eq!(
        label_bucket(TODAY - 3, TODAY),
        label_bucket(TODAY - 3, TODAY + 1)
    );
    assert_ne!(
        label_bucket(20_154, TODAY),
        label_bucket(20_790, TODAY),
        "the year shows"
    );
    assert_eq!(
        ago_bucket(NOW_MS - 2 * HOUR, NOW_MS),
        ago_bucket(NOW_MS - 2 * HOUR, NOW_MS + MINUTE)
    );
    assert_ne!(
        ago_bucket(NOW_MS - 5 * MINUTE, NOW_MS),
        ago_bucket(NOW_MS - 5 * MINUTE, NOW_MS + MINUTE)
    );
}
