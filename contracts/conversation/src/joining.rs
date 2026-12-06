//! Browsing, joining, leaving and hiding channels (slice 5.2): the
//! payloads of the commands in `proto/kizuna/conversation/v1/joining.proto`
//! (the op table is there), and their limits and refusals.

pub use super::generated::{
    BrowseChannels, BrowsedChannels, HideChannel, JoinChannel, LeaveChannel,
};

/// `Command.type`: [`BrowseChannels`] → [`BrowsedChannels`] (a member).
pub const BROWSE_CHANNELS: &str = "conversation.browse_channels";
/// `Command.type`: [`JoinChannel`] → `Channel` (a JOINED list).
pub const JOIN_CHANNEL: &str = "conversation.join_channel";
/// `Command.type`: [`LeaveChannel`] → `Channel` (a JOINED list).
pub const LEAVE_CHANNEL: &str = "conversation.leave_channel";
/// `Command.type`: [`HideChannel`] → `Channel` (an ALL list).
pub const HIDE_CHANNEL: &str = "conversation.hide_channel";
/// `Event.type`: `Channel`, to the joiner's other sessions.
pub const CHANNEL_MEMBER_ADDED: &str = "conversation.channel_member_added";
/// `Event.type`: `Channel`, to the leaver's other sessions.
pub const CHANNEL_MEMBER_REMOVED: &str = "conversation.channel_member_removed";
/// `Event.type`: `Channel`, to the person's other sessions.
pub const CHANNEL_HIDDEN: &str = "conversation.channel_hidden";
/// The `Any` type of a [`BrowsedChannels`] reply.
pub const BROWSED_CHANNELS_TYPE: &str =
    "type.googleapis.com/kizuna.conversation.v1.BrowsedChannels";

/// The most channels the browser lists.
pub const BROWSE_MAX: usize = 500;
/// The longest browser query, in characters.
pub const BROWSE_QUERY_MAX: usize = 80;
/// The most default channels a team puts newcomers in (besides #general).
pub const DEFAULT_CHANNELS_MAX: usize = 10;

/// A channel that doesn't exist, is archived, or the caller can't see (one
/// answer, so ids can't be probed).
pub const NO_SUCH_CHANNEL: &str = "That channel doesn't exist or you can't see it.";
/// Joining or leaving where the sidebar lists every channel (a community).
pub const EVERY_CHANNEL_LISTED: &str =
    "Every channel you can see is in your list here; hide one instead.";
/// Hiding where the sidebar lists joined channels (a team).
pub const LEAVE_INSTEAD: &str = "Leave the channel instead.";
/// Leaving or hiding the default channel.
pub const DEFAULT_STAYS: &str = "Everyone stays in the workspace's default channel.";
/// Joining a private channel one isn't in (a manager adds people).
pub const ASK_TO_BE_ADDED: &str = "Ask one of the channel's managers to add you.";
/// A browser query past [`BROWSE_QUERY_MAX`].
pub const BROWSE_QUERY_TOO_LONG: &str = "Keep the search to 80 characters or fewer.";
/// Default channels that aren't the workspace's public channels, or too many.
pub const BAD_DEFAULT_CHANNELS: &str =
    "Default channels must be up to 10 of the workspace's public channels.";
