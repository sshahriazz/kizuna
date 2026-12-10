//! What a person keeps for later (slice 7.5): saved messages with their
//! reminders, and messages scheduled to be sent at a time.

use kizuna_contract_messaging::{saved as saved_rules, scheduled as scheduled_rules};

use crate::backend::{ChannelId, ChatMessage, Id, MessageId, messages};

/// A message the person saved (the catalog's `SavedItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedItem {
    pub channel: ChannelId,
    pub message: MessageId,
    /// When to be reminded (Unix ms); `None`: no reminder.
    pub remind_at_ms: Option<i64>,
    /// When the reminder went off; `None`: not yet, or none.
    pub reminded_at_ms: Option<i64>,
    /// When it was marked done (the Completed list); `None`: open.
    pub done_at_ms: Option<i64>,
    pub saved_at_ms: i64,
}

/// Save or unsave a message, set or clear its reminder, mark it done
/// (`messaging.set_saved`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedChange {
    pub channel: ChannelId,
    pub message: MessageId,
    /// False: unsave it (the rest is ignored).
    pub saved: bool,
    /// `None`: no reminder.
    pub remind_at_ms: Option<i64>,
    pub done: bool,
}

impl SavedChange {
    /// Checked by the contract's rule at `now_ms` (the host's wall clock):
    /// a reminder in the next year.
    ///
    /// # Errors
    /// [`saved_rules::BAD_REMIND_AT`].
    pub fn check(&self, now_ms: i64) -> Result<(), &'static str> {
        if !self.saved {
            return Ok(());
        }
        // 0 is the wire's "none", so `Some(0)` is a bad time, not none.
        match self.remind_at_ms {
            None => Ok(()),
            Some(0) => Err(saved_rules::BAD_REMIND_AT),
            Some(at) => saved_rules::remind_at(at, now_ms).map(|_| ()),
        }
    }
}

/// A saved item changed (`messaging.saved_updated`, and the answer to
/// changing one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedUpdate {
    /// Unsaved: only its ids mean anything.
    pub item: SavedItem,
    pub removed: bool,
    /// Its reminder went off just now (the app shows it).
    pub reminder: bool,
}

/// Which saved items `messaging.fetch_saved` asks for: newest first, a page
/// at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedQuery {
    /// The done ones (Completed) instead of the open ones.
    pub done: bool,
    /// The next page: older than the last entry's `saved_at_ms` and
    /// message.
    pub before: Option<(i64, MessageId)>,
    /// 0: [`saved_rules::SAVED_PAGE_DEFAULT`]; at most
    /// [`saved_rules::SAVED_PAGE_MAX`].
    pub limit: u32,
}

/// A saved item and its message as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedEntry {
    pub item: SavedItem,
    /// `None`: it no longer opens (its key is gone).
    pub message: Option<ChatMessage>,
}

/// A page of saved items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedPage {
    pub entries: Vec<SavedEntry>,
    pub more: bool,
}

/// A scheduled message's id.
pub type ScheduledId = Id<ScheduledMessage>;

/// Where a scheduled message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledStatus {
    /// Waiting for its time.
    Scheduled,
    Sent,
    Cancelled,
    /// It couldn't be sent (why: [`ScheduledMessage::failure`]).
    Failed,
}

/// A message written now and sent later: the catalog's `ScheduledMessage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledMessage {
    pub id: ScheduledId,
    pub channel: ChannelId,
    /// `None` once sent, or when it no longer opens.
    pub text: Option<String>,
    pub send_at_ms: i64,
    pub status: ScheduledStatus,
    /// Sent: the message it became.
    pub message: Option<MessageId>,
    /// Failed: why, for the author.
    pub failure: String,
    pub created_at_ms: i64,
}

/// The body and time of a message to schedule, at `now_ms` (the host's
/// wall clock): the send rule for the words, and a time from a minute to
/// 120 days ahead. The body as it is sent.
///
/// # Errors
/// The rule broken, in the server's words.
pub fn check_send_at(text: &str, send_at_ms: i64, now_ms: i64) -> Result<String, &'static str> {
    let body = messages::body(text)?;
    scheduled_rules::send_at(send_at_ms, now_ms)?;
    Ok(body)
}

/// A new time for a scheduled message, at `now_ms` (the host's wall
/// clock): from a minute to 120 days ahead, as [`check_send_at`]'s.
///
/// # Errors
/// [`super::limits::BAD_SEND_AT`].
pub fn check_reschedule_at(send_at_ms: i64, now_ms: i64) -> Result<i64, &'static str> {
    scheduled_rules::send_at(send_at_ms, now_ms)
}
