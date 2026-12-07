//! Held messages (slice 10.4): the commands' names and answers. The
//! payloads (and the op table) are in `held.proto`.

pub use super::generated::{
    FetchHeldMessages, HeldMessage, HeldMessages, HeldStatus, ReviewHeldMessage,
};

/// `Command.type`: [`FetchHeldMessages`] → [`HeldMessages`].
pub const FETCH_HELD_MESSAGES: &str = "messaging.fetch_held_messages";
/// `Command.type`: [`ReviewHeldMessage`] → [`HeldMessage`].
pub const REVIEW_HELD_MESSAGE: &str = "messaging.review_held_message";
/// `Event.type`: [`HeldMessage`], to its author and the caller's other
/// sessions.
pub const HELD_MESSAGE_UPDATED: &str = "messaging.held_message_updated";
/// [`HeldMessages`] as the reply's `Any`.
pub const HELD_MESSAGES_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.HeldMessages";
/// [`HeldMessage`] as the reply's `Any`.
pub const HELD_MESSAGE_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.HeldMessage";

/// The most one page lists.
pub const HELD_PAGE_MAX: u32 = 100;
/// One page when the limit isn't given.
pub const HELD_PAGE_DEFAULT: u32 = 50;

/// Without manage_messages (or no such held message, or one in a channel
/// the caller doesn't see).
pub const NO_REVIEW: &str = "Only moderators can review held messages.";
/// Reviewed already by someone else.
pub const REVIEWED_ALREADY: &str = "Someone has already reviewed this message.";
/// Slow mode: too soon since the sender's last message here.
pub const SLOWED: &str = "Slow mode is on. Wait a little before sending again.";
/// A word on the list in a new forum post (9.5) or a scheduled message
/// (7.5): refused, not held (a held message carries neither a post's
/// title and tags nor a schedule).
pub const BLOCKED: &str = "Your message has a word this community doesn't allow.";
