//! Conversation's commands and replies: a workspace's channels and
//! categories.

use super::{Command, Reply};
use crate::backend::{Category, CategoryId, Channel, ChannelKind, WorkspaceChannels, WorkspaceId};

/// What the app asks conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationCommand {
    /// `workspace`'s channels the person can see and its categories
    /// (`conversation.fetch_channels`, slice 5.1; a member).
    FetchChannels { workspace: WorkspaceId },
    /// Make a channel in `workspace` (`conversation.create_channel`; needs
    /// `create_channels`). `name` is checked as
    /// [`channels::channel_name`](crate::backend::channels::channel_name)
    /// checks it; `category` is a category's id (`None`: uncategorised);
    /// only [`ChannelKind::is_offered`] kinds and `private: false` are
    /// accepted for now; `topic` may be empty.
    CreateChannel {
        workspace: WorkspaceId,
        name: String,
        kind: ChannelKind,
        category: Option<CategoryId>,
        private: bool,
        topic: String,
    },
    /// Make a category in `workspace` (`conversation.create_category`;
    /// needs `manage_channels`, Admins). `name` as
    /// [`channels::category_name`](crate::backend::channels::category_name).
    CreateCategory {
        workspace: WorkspaceId,
        name: String,
    },
}

/// Conversation's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationReply {
    /// A workspace's channels and categories
    /// ([`ConversationCommand::FetchChannels`]).
    Channels(WorkspaceChannels),
    /// The channel just made ([`ConversationCommand::CreateChannel`]).
    ChannelCreated(Channel),
    /// The category just made ([`ConversationCommand::CreateCategory`]).
    CategoryCreated(Category),
}

impl From<ConversationCommand> for Command {
    fn from(command: ConversationCommand) -> Self {
        Self::Conversation(command)
    }
}

impl From<ConversationReply> for Reply {
    fn from(reply: ConversationReply) -> Self {
        Self::Conversation(reply)
    }
}
