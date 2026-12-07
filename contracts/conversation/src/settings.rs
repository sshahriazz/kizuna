//! A channel's settings (slice 5.3): the payloads of the commands in
//! `proto/kizuna/conversation/v1/settings.proto` (the op table is there),
//! and their refusals. Names follow [`super::channel_name`], topics
//! [`super::TOPIC_MAX`].

pub use super::generated::{
    ArchiveChannel, ChannelArchived, ChannelPlace, ChannelUpdated, PlacedChannel, UpdateChannel,
};

/// `Command.type`: [`UpdateChannel`] → [`ChannelUpdated`].
pub const UPDATE_CHANNEL: &str = "conversation.update_channel";
/// `Command.type`: [`ArchiveChannel`] → [`ChannelArchived`].
pub const ARCHIVE_CHANNEL: &str = "conversation.archive_channel";
/// `Event.type`: [`ChannelUpdated`], to those who can see the channel.
pub const CHANNEL_UPDATED: &str = "conversation.channel_updated";
/// `Event.type`: [`ChannelArchived`], to those who could see it.
pub const CHANNEL_ARCHIVED: &str = "conversation.channel_archived";
/// The `Any` type of a [`ChannelUpdated`] reply.
pub const CHANNEL_UPDATED_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.ChannelUpdated";
/// The `Any` type of a [`ChannelArchived`] reply.
pub const CHANNEL_ARCHIVED_TYPE: &str =
    "type.googleapis.com/kizuna.conversation.v1.ChannelArchived";

/// Changing a channel without manage on it.
pub const NO_MANAGE: &str = "Only the channel's managers can change it.";
/// Moving a channel without manage_channels on the workspace.
pub const NO_ARRANGE: &str = "Only Admins can arrange the workspace's channels.";
/// Archiving the workspace's default channel.
pub const DEFAULT_CANT_ARCHIVE: &str = "The workspace's default channel can't be archived.";

/// Slow mode's choices (10.4), in seconds: off, 5, 10 and 30 seconds, 1,
/// 5 and 15 minutes, an hour.
pub const SLOWMODE_CHOICES: [u32; 8] = [0, 5, 10, 30, 60, 300, 900, 3_600];
/// A slow mode that isn't one of [`SLOWMODE_CHOICES`].
pub const BAD_SLOWMODE: &str = "Choose a slow mode from the list.";
/// Changing slow mode without manage or manage_messages on the channel.
pub const NO_SLOWMODE: &str = "Only moderators can change slow mode.";
