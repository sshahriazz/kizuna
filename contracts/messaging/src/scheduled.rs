//! Scheduled messages (slice 7.5): the payloads in
//! `proto/kizuna/messaging/v1/scheduled.proto` (the op table is there),
//! the commands' names, the limits and the send time rule.

pub use super::generated::{
    CancelScheduledMessage, FetchScheduled, RescheduleMessage, ScheduleMessage, ScheduledMessage,
    ScheduledMessages, ScheduledStatus, ScheduledUpdated,
};

/// `Command.type`: [`ScheduleMessage`] → [`ScheduledUpdated`] (may post).
pub const SCHEDULE_MESSAGE: &str = "messaging.schedule_message";
/// `Command.type`: [`RescheduleMessage`] → [`ScheduledUpdated`] (its author).
pub const RESCHEDULE_MESSAGE: &str = "messaging.reschedule_message";
/// `Command.type`: [`CancelScheduledMessage`] → [`ScheduledUpdated`] (its
/// author).
pub const CANCEL_SCHEDULED_MESSAGE: &str = "messaging.cancel_scheduled_message";
/// `Command.type`: [`FetchScheduled`] → [`ScheduledMessages`] (signed in).
pub const FETCH_SCHEDULED: &str = "messaging.fetch_scheduled";
/// `Event.type`: [`ScheduledUpdated`], to the author's sessions.
pub const SCHEDULED_UPDATED: &str = "messaging.scheduled_updated";
/// [`ScheduledUpdated`] as the reply's `Any`.
pub const SCHEDULED_UPDATED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.ScheduledUpdated";
/// [`ScheduledMessages`] as the reply's `Any`.
pub const SCHEDULED_MESSAGES_TYPE: &str =
    "type.googleapis.com/kizuna.messaging.v1.ScheduledMessages";

/// The most messages one person has waiting to be sent (one page).
pub const SCHEDULED_MAX: i64 = 100;
/// The soonest a message may be scheduled for: a minute from now (sooner
/// is a send).
pub const SEND_AT_MIN_AHEAD_MS: i64 = 60 * 1000;
/// The latest: 120 days ahead (as Slack).
pub const SEND_AT_MAX_AHEAD_MS: i64 = 120 * 24 * 60 * 60 * 1000;

/// Scheduling in a channel without post (or no such channel).
pub const CANNOT_SCHEDULE: &str = "You can't post in this channel.";
/// A time too soon or too far ahead.
pub const BAD_SEND_AT: &str = "Choose a time between a minute and 120 days from now.";
/// A new one past [`SCHEDULED_MAX`].
pub const TOO_MANY_SCHEDULED: &str =
    "You have as many scheduled messages as you can. Send or cancel some first.";
/// Not one of the person's scheduled messages, or not waiting any more
/// (sent, being sent, cancelled or failed).
pub const NOT_SCHEDULED: &str = "That message isn't waiting to be sent any more.";
/// Why one failed: its author could no longer post there at its time.
pub const FAILED_NO_POST: &str = "You could no longer post in that channel when it was due.";
/// Why one failed: it couldn't be sent (after retries).
pub const FAILED_GAVE_UP: &str = "It couldn't be sent. Try sending it yourself.";

/// The send time asked at `now_ms`: from [`SEND_AT_MIN_AHEAD_MS`] to
/// [`SEND_AT_MAX_AHEAD_MS`] ahead.
///
/// # Errors
/// [`BAD_SEND_AT`].
pub fn send_at(send_at_ms: i64, now_ms: i64) -> Result<i64, &'static str> {
    let ahead = send_at_ms.saturating_sub(now_ms);
    if (SEND_AT_MIN_AHEAD_MS..=SEND_AT_MAX_AHEAD_MS).contains(&ahead) {
        Ok(send_at_ms)
    } else {
        Err(BAD_SEND_AT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_send_time_is_a_minute_to_120_days_ahead() {
        let now = 1_800_000_000_000;
        for ok in [
            now + SEND_AT_MIN_AHEAD_MS,
            now + 3_600_000,
            now + SEND_AT_MAX_AHEAD_MS,
        ] {
            assert_eq!(send_at(ok, now), Ok(ok));
        }
        for bad in [
            0,
            i64::MIN,
            now,
            now + SEND_AT_MIN_AHEAD_MS - 1,
            now + SEND_AT_MAX_AHEAD_MS + 1,
        ] {
            assert_eq!(send_at(bad, now), Err(BAD_SEND_AT), "{bad}");
        }
    }
}
