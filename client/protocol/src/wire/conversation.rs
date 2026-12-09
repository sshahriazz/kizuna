//! Conversation on the wire: a workspace's channels and categories
//! (slice 5.1).

use kizuna_client_core::backend::{
    Category, Channel, ChannelKind, ChannelList, ConversationCommand, ConversationReply, IdError,
    Push, WorkspaceChannels,
};
use kizuna_contract_conversation as conversation;
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::{all, id, maybe_id, optional_id};
use super::{Fault, Request, decode};

pub(super) fn request(command: &ConversationCommand) -> Request {
    match command {
        ConversationCommand::FetchChannels { workspace } => Request::new(
            conversation::FETCH_CHANNELS,
            &conversation::FetchChannels {
                workspace_id: workspace.to_wire(),
            },
        ),
        ConversationCommand::CreateChannel {
            workspace,
            name,
            kind,
            category,
            private,
            topic,
        } => Request::new(
            conversation::CREATE_CHANNEL,
            &conversation::CreateChannel {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
                kind: kind.to_wire().into(),
                category_id: optional_id(*category),
                private: *private,
                topic: topic.clone(),
                // Who to add arrives with the desktop's private channels (5.2).
                member_ids: Vec::new(),
            },
        ),
        ConversationCommand::CreateCategory { workspace, name } => Request::new(
            conversation::CREATE_CATEGORY,
            &conversation::CreateCategory {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
            },
        ),
    }
}

/// Every conversation command is the server's.
pub(super) fn on_server(command: &ConversationCommand) -> bool {
    match command {
        ConversationCommand::FetchChannels { .. }
        | ConversationCommand::CreateChannel { .. }
        | ConversationCommand::CreateCategory { .. } => true,
    }
}

pub(super) fn reply(command: &ConversationCommand, any: &Any) -> Result<ConversationReply, Fault> {
    Ok(match command {
        ConversationCommand::FetchChannels { .. } => {
            let list: conversation::Channels = decode(any, conversation::CHANNELS_TYPE)?;
            ConversationReply::Channels(workspace_channels(list)?)
        }
        ConversationCommand::CreateChannel { .. } => {
            let made: conversation::Channel = decode(any, conversation::CHANNEL_TYPE)?;
            ConversationReply::ChannelCreated(channel(made)?)
        }
        ConversationCommand::CreateCategory { .. } => {
            let made: conversation::Category = decode(any, conversation::CATEGORY_TYPE)?;
            ConversationReply::CategoryCreated(category(made)?)
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        conversation::CHANNEL_CREATED => conversation::ChannelCreated::decode(payload)
            .ok()
            .and_then(|c| c.channel)
            .map(channel)
            .transpose()?
            .map(Push::ChannelCreated),
        conversation::CATEGORY_CREATED => conversation::CategoryCreated::decode(payload)
            .ok()
            .and_then(|c| c.category)
            .map(category)
            .transpose()?
            .map(Push::CategoryCreated),
        _ => None,
    })
}

/// A category as the app keeps it.
fn category(c: conversation::Category) -> Result<Category, IdError> {
    Ok(Category {
        id: id(&c.id)?,
        workspace_id: id(&c.workspace_id)?,
        name: c.name,
        position: c.position,
    })
}

/// A channel as the app keeps it (no category: uncategorised).
fn channel(c: conversation::Channel) -> Result<Channel, IdError> {
    Ok(Channel {
        id: id(&c.id)?,
        workspace_id: id(&c.workspace_id)?,
        kind: ChannelKind::from_wire(c.kind()),
        category_id: maybe_id(&c.category_id)?,
        created_by: maybe_id(&c.created_by)?,
        name: c.name,
        topic: c.topic,
        position: c.position,
        member_count: c.member_count,
        is_private: c.is_private,
        created_at_ms: c.created_at_ms,
        can_post: c.can_post,
    })
}

/// A workspace's channels as the app keeps them, in the sidebar's order
/// (sorted again here, whatever order they came in).
fn workspace_channels(list: conversation::Channels) -> Result<WorkspaceChannels, IdError> {
    let mut out = WorkspaceChannels {
        workspace_id: id(&list.workspace_id)?,
        channel_list: match list.channel_list() {
            conversation::ChannelList::All => ChannelList::All,
            conversation::ChannelList::Joined | conversation::ChannelList::Unspecified => {
                ChannelList::Joined
            }
        },
        categories: all(list.categories, category)?,
        channels: all(list.channels, channel)?,
        may_create_channels: list.may_create_channels,
        may_create_categories: list.may_create_categories,
    };
    out.sort();
    Ok(out)
}
