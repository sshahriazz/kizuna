//! Saved for later and reminders (slice 7.5): the payloads in
//! `proto/kizuna/messaging/v1/saved.proto` (the op table is there), the
//! commands' names, the limits and the reminder's time rule.

pub use super::generated::{FetchSaved, SavedEntry, SavedItem, SavedItems, SavedUpdated, SetSaved};

/// `Command.type`: [`SetSaved`] → [`SavedUpdated`] (sees the channel).
pub const SET_SAVED: &str = "messaging.set_saved";
/// `Command.type`: [`FetchSaved`] → [`SavedItems`] (signed in).
pub const FETCH_SAVED: &str = "messaging.fetch_saved";
/// `Event.type`: [`SavedUpdated`], to the person's sessions.
pub const SAVED_UPDATED: &str = "messaging.saved_updated";
/// [`SavedUpdated`] as the reply's `Any`.
pub const SAVED_UPDATED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.SavedUpdated";
/// [`SavedItems`] as the reply's `Any`.
pub const SAVED_ITEMS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.SavedItems";

/// The most messages one person keeps saved.
pub const SAVED_MAX: i64 = 5_000;
/// The most entries one [`FetchSaved`] returns.
pub const SAVED_PAGE_MAX: u32 = 100;
/// A page when none is asked for.
pub const SAVED_PAGE_DEFAULT: u32 = 50;
/// How far ahead a reminder may be: a year (366 days).
pub const REMIND_AHEAD_MAX_MS: i64 = 366 * 24 * 60 * 60 * 1000;

/// Saving in a channel the person can't see (or no such channel).
pub const CANNOT_SAVE: &str = "You can't save messages from this channel.";
/// A new save past [`SAVED_MAX`].
pub const TOO_MANY_SAVED: &str =
    "You have as many saved messages as you can keep. Remove some first.";
/// A reminder in the past, or too far ahead.
pub const BAD_REMIND_AT: &str = "Choose a time in the next year for the reminder.";

/// The reminder time asked (`remind_at_ms`, 0: none) at `now_ms`: `None`,
/// or a time after now and at most [`REMIND_AHEAD_MAX_MS`] ahead.
///
/// # Errors
/// [`BAD_REMIND_AT`].
pub fn remind_at(remind_at_ms: i64, now_ms: i64) -> Result<Option<i64>, &'static str> {
    if remind_at_ms == 0 {
        return Ok(None);
    }
    let ahead = remind_at_ms.saturating_sub(now_ms);
    if ahead <= 0 || ahead > REMIND_AHEAD_MAX_MS {
        return Err(BAD_REMIND_AT);
    }
    Ok(Some(remind_at_ms))
}

#[cfg(test)]
mod tests {
    use prost::Message as _;

    use super::super::{ChannelDelta, History};
    use super::*;

    /// A page without saved messages is the bytes it was before
    /// `History.saved` (and `ChannelDelta.saved`); the reader's saved ones
    /// follow them, and read back. `SavedItem` moved to messages.proto
    /// keeps its name, so its bytes and `Any` type URLs are the same.
    #[test]
    fn pages_without_saved_messages_keep_their_bytes() {
        let page = History {
            more_before: true,
            last_seq: 7,
            ..History::default()
        };
        let golden = [0x10, 0x01, 0x20, 0x07];
        assert_eq!(page.encode_to_vec(), golden);
        let item = SavedItem {
            channel_id: vec![1; 16],
            message_id: vec![2; 16],
            done_at_ms: 5,
            saved_at_ms: 4,
            ..SavedItem::default()
        };
        let saved = History {
            saved: vec![item.clone()],
            ..page.clone()
        };
        let bytes = saved.encode_to_vec();
        assert_eq!(bytes[..4], golden);
        assert_eq!(bytes[4], 0x3a, "field 7, length-delimited");
        assert_eq!(History::decode(bytes.as_slice()).unwrap(), saved);
        assert_eq!(History::decode(golden.as_slice()).unwrap(), page);
        let delta = ChannelDelta {
            reload: true,
            ..ChannelDelta::default()
        };
        assert_eq!(delta.encode_to_vec(), [0x18, 0x01]);
        let with = ChannelDelta {
            saved: vec![item],
            ..delta
        };
        assert_eq!(
            ChannelDelta::decode(with.encode_to_vec().as_slice()).unwrap(),
            with
        );
    }

    #[test]
    fn a_reminder_is_none_or_within_the_next_year() {
        let now = 1_800_000_000_000;
        assert_eq!(remind_at(0, now), Ok(None));
        assert_eq!(remind_at(now + 60_000, now), Ok(Some(now + 60_000)));
        assert_eq!(
            remind_at(now + REMIND_AHEAD_MAX_MS, now),
            Ok(Some(now + REMIND_AHEAD_MAX_MS))
        );
        for bad in [now, now - 1, -5, i64::MIN, now + REMIND_AHEAD_MAX_MS + 1] {
            assert_eq!(remind_at(bad, now), Err(BAD_REMIND_AT), "{bad}");
        }
    }
}
