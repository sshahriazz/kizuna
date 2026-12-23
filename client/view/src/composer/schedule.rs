//! Sending what is written later, from the composer's "Add" menu: an hour
//! from now, tomorrow morning, or a day and time chosen in a dialog. Times
//! are the person's own ([`Calendar`]); the contract says how far ahead a
//! message may wait ([`check`]).

use kizuna_client_core::backend::check_reschedule_at;
use kizuna_client_core::backend::messaging::limits::SEND_AT_MAX_AHEAD_MS;

use crate::channel::Calendar;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
/// "Tomorrow" is tomorrow at 09:00, as a saved item's reminder is.
pub const MORNING: u32 = 9 * 60;

/// The furthest day a message may be scheduled for, from today (the
/// contract's 120 days).
pub const DAYS_AHEAD: i64 = SEND_AT_MAX_AHEAD_MS / DAY_MS;

/// An hour after `now_ms`.
#[must_use]
pub const fn in_an_hour(now_ms: i64) -> i64 {
    now_ms.saturating_add(HOUR_MS)
}

/// The day after `now_ms`'s, at [`MORNING`].
#[must_use]
pub fn tomorrow(calendar: &Calendar, now_ms: i64) -> i64 {
    at(calendar, calendar.day(now_ms) + 1, MORNING)
}

/// `minute` of `day` (days from 1970-01-01) on the person's calendar, as
/// Unix ms: with the offset in force then, so 09:00 is 09:00 on both sides
/// of a clock change.
#[must_use]
pub fn at(calendar: &Calendar, day: i64, minute: u32) -> i64 {
    let local = day
        .saturating_mul(DAY_MS)
        .saturating_add(i64::from(minute) * MINUTE_MS);
    let shift = |near| i64::from(calendar.zone.offset_at(near)) * 1_000;
    let near = local.saturating_sub(shift(local));
    local.saturating_sub(shift(near))
}

/// A message written at `now_ms` may wait until `send_at_ms`.
///
/// # Errors
/// The contract's words.
pub fn check(send_at_ms: i64, now_ms: i64) -> Result<(), &'static str> {
    check_reschedule_at(send_at_ms, now_ms).map(|_| ())
}

/// "Scheduled for Thursday, 24 December 2026, 09:00."
#[must_use]
pub fn scheduled(calendar: &Calendar, send_at_ms: i64) -> String {
    let at = calendar.words.full(calendar.zone.local(send_at_ms));
    format!("Scheduled for {at}.")
}

/// "Tomorrow at 09:00", the menu's.
#[must_use]
pub fn tomorrow_label(calendar: &Calendar) -> String {
    format!("Tomorrow at {}", calendar.words.time(MORNING))
}
