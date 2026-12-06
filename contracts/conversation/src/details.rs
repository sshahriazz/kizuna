//! A channel's details (slice 5.4): the payloads of the query in
//! `proto/kizuna/conversation/v1/details.proto` (the op table is there).

pub use super::generated::{ChannelDetails, FetchChannelDetails};

/// `Command.type`: [`FetchChannelDetails`] → [`ChannelDetails`] (can see
/// the channel).
pub const FETCH_CHANNEL_DETAILS: &str = "conversation.fetch_channel_details";
/// The `Any` type of a [`ChannelDetails`] reply.
pub const CHANNEL_DETAILS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.ChannelDetails";
/// The most member ids [`ChannelDetails`] lists.
pub const DETAILS_MEMBERS_MAX: usize = 500;
