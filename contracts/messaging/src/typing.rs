//! Typing (slice 8.2): the payloads in
//! `proto/kizuna/messaging/v1/typing.proto` (the op table is there).
//! Ephemeral: the server never stores them.

pub use super::generated::{StartTyping, TypingStarted};

/// `Command.type`: [`StartTyping`] → Empty (may post in the channel).
pub const START_TYPING: &str = "messaging.start_typing";
/// `Event.type`: [`TypingStarted`], to the channel's subscribers.
pub const TYPING_STARTED: &str = "messaging.typing_started";
/// At most one start per person and conversation in this time: the app
/// sends no more often, and the server passes on no more.
pub const TYPING_THROTTLE_MS: u32 = 3_000;
/// How long a listener shows someone typing after their last start.
pub const TYPING_EXPIRES_MS: u32 = 6_000;
