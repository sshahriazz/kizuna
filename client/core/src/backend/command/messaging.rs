//! Messaging's commands and replies: subscribing to channels, sending,
//! and pages of history.

use super::{Command, Reply};
use crate::backend::{ChannelId, History, MessageId};

/// What the app asks messaging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagingCommand {
    /// Post `text` in `conversation` (a channel, DM or thread key). The
    /// command id is its idempotency key: sent twice, it posts once. The
    /// simulation's only (the mock screens' keys, not server ids): the
    /// server never says yes to it.
    Post { conversation: String, text: String },
    /// Receive these channels' messages live, replacing the set this
    /// connection had (`messaging.subscribe_channels`, slice 6.1; at most
    /// [`messages::SUBSCRIBE_MAX`](crate::backend::messages::SUBSCRIBE_MAX)).
    SubscribeChannels { channels: Vec<ChannelId> },
    /// Post `text` in `channel` (`messaging.send_message`; needs post).
    /// Check it with [`messages::body`](crate::backend::messages::body)
    /// first. The command id is its idempotency key.
    SendMessage { channel: ChannelId, text: String },
    /// A page of `channel`'s messages from `anchor`
    /// (`messaging.fetch_history`, slice 6.2; needs see). `limit` 0 means
    /// [`messages::HISTORY_PAGE_MAX`](crate::backend::messages::HISTORY_PAGE_MAX),
    /// the most a page holds.
    FetchHistory {
        channel: ChannelId,
        anchor: HistoryAnchor,
        limit: u32,
    },
}

/// Where a page of history starts ([`MessagingCommand::FetchHistory`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAnchor {
    /// The newest messages.
    Latest,
    /// Messages with a smaller seq (scrolling up).
    Before(u64),
    /// Messages with a larger seq (scrolling down; catching up).
    After(u64),
    /// That seq and the messages either side of it.
    AroundSeq(u64),
    /// That message and the messages either side of it.
    AroundId(MessageId),
}

/// Messaging's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagingReply {
    /// Posted ([`MessagingCommand::Post`]); `seq` is its place in the
    /// conversation.
    Posted { seq: u64 },
    /// The channels this connection now receives, in the order asked, and
    /// those refused (unknown, or not visible to the person).
    Subscribed {
        channels: Vec<ChannelId>,
        refused: Vec<ChannelId>,
    },
    /// The message just posted ([`MessagingCommand::SendMessage`]): its
    /// id, place and time; the body is what was sent.
    MessageSent {
        id: MessageId,
        seq: u64,
        created_at_ms: i64,
    },
    /// A page of a channel's messages ([`MessagingCommand::FetchHistory`]).
    History(History),
}

impl From<MessagingCommand> for Command {
    fn from(command: MessagingCommand) -> Self {
        Self::Messaging(command)
    }
}

impl From<MessagingReply> for Reply {
    fn from(reply: MessagingReply) -> Self {
        Self::Messaging(reply)
    }
}
