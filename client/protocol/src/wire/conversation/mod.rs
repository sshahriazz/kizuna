//! Conversation on the wire: a workspace's channels and categories
//! (slice 5.1) here; a channel's settings, joining, details, the channels
//! two people share and search (5.2–5.4, 3.4, 12.1: `channels`), DMs and
//! groups (9.1, 9.2: `dms`), threads (9.3, 9.4: `threads`) and forums
//! (9.5: `forums`) in their own files. This file routes each command,
//! answer and push to its file.

mod channels;
mod dms;
mod forums;
mod threads;

use kizuna_client_core::backend::{
    Category, Channel, ChannelKind, ChannelList, ConversationCommand, ConversationReply, IdError,
    Push, WorkspaceChannels,
};
use kizuna_contract_conversation::{self as conversation, group_dms, joining, settings};
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::{all, id, maybe_id, optional_id, to_wire};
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
            members,
        } => Request::new(
            conversation::CREATE_CHANNEL,
            &conversation::CreateChannel {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
                kind: kind.to_wire().into(),
                category_id: optional_id(*category),
                private: *private,
                topic: topic.clone(),
                // A private channel's first people (5.2, C20).
                member_ids: to_wire(members),
            },
        ),
        ConversationCommand::CreateCategory { workspace, name } => Request::new(
            conversation::CREATE_CATEGORY,
            &conversation::CreateCategory {
                workspace_id: workspace.to_wire(),
                name: name.clone(),
            },
        ),
        ConversationCommand::UpdateChannel(change) => channels::update(change),
        ConversationCommand::ArchiveChannel { channel } => channels::archive(*channel),
        ConversationCommand::BrowseChannels { workspace, query } => {
            channels::browse(*workspace, query)
        }
        ConversationCommand::JoinChannel { channel } => channels::join(*channel),
        ConversationCommand::LeaveChannel { channel } => channels::leave(*channel),
        ConversationCommand::HideChannel { channel, hidden } => channels::hide(*channel, *hidden),
        ConversationCommand::FetchChannelDetails { channel } => channels::details(*channel),
        ConversationCommand::FetchCommonChannels { workspace, person } => {
            channels::common(*workspace, *person)
        }
        ConversationCommand::SearchChannels {
            query,
            workspace,
            limit,
        } => channels::search(query, *workspace, *limit),
        ConversationCommand::OpenDm { people } => dms::open(people),
        ConversationCommand::FetchDms(query) => dms::fetch(query),
        ConversationCommand::AddToGroupDm { channel, people } => dms::add(*channel, people),
        ConversationCommand::RenameGroupDm { channel, name } => dms::rename(*channel, name),
        ConversationCommand::LeaveGroupDm { channel } => dms::leave(*channel),
        ConversationCommand::CreateThread { channel, message } => {
            threads::create(*channel, *message)
        }
        ConversationCommand::SetThreadFollowing { thread, following } => {
            threads::follow(*thread, *following)
        }
        ConversationCommand::FetchFollowedThreads(query) => threads::fetch(query),
        ConversationCommand::FetchThreads { threads } => threads::by_id(threads),
        ConversationCommand::FetchForumPosts(query) => forums::fetch(query),
        ConversationCommand::SetForumTags { forum, tags } => forums::set_tags(*forum, tags),
        ConversationCommand::UpdateForumPost(change) => forums::update(change),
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
        ConversationCommand::UpdateChannel(_) => channels::updated(any)?,
        ConversationCommand::ArchiveChannel { .. } => channels::archived(any)?,
        ConversationCommand::BrowseChannels { .. } => channels::browsed(any)?,
        ConversationCommand::JoinChannel { .. }
        | ConversationCommand::LeaveChannel { .. }
        | ConversationCommand::HideChannel { .. } => {
            let now: conversation::Channel = decode(any, conversation::CHANNEL_TYPE)?;
            ConversationReply::Membership(channel(now)?)
        }
        ConversationCommand::FetchChannelDetails { .. } => channels::detailed(any)?,
        ConversationCommand::FetchCommonChannels { .. } => channels::shared(any)?,
        ConversationCommand::SearchChannels { .. } => channels::found(any)?,
        ConversationCommand::OpenDm { .. }
        | ConversationCommand::AddToGroupDm { .. }
        | ConversationCommand::RenameGroupDm { .. } => dms::one(any)?,
        ConversationCommand::FetchDms(_) => dms::page(any)?,
        // An empty yes (`google.protobuf.Empty`, not a contract message):
        // any yes will do, as for a ping.
        ConversationCommand::LeaveGroupDm { channel } => {
            ConversationReply::LeftDm { channel: *channel }
        }
        ConversationCommand::CreateThread { .. } => threads::made(any)?,
        ConversationCommand::SetThreadFollowing { .. } => threads::followed(any)?,
        ConversationCommand::FetchFollowedThreads(_) => threads::inbox(any)?,
        ConversationCommand::FetchThreads { .. } => threads::found(any)?,
        ConversationCommand::FetchForumPosts(_) => forums::page(any)?,
        ConversationCommand::SetForumTags { .. } => forums::tags(any)?,
        ConversationCommand::UpdateForumPost(_) => forums::updated(any)?,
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
        settings::CHANNEL_UPDATED
        | settings::CHANNEL_ARCHIVED
        | joining::CHANNEL_MEMBER_ADDED
        | joining::CHANNEL_MEMBER_REMOVED
        | joining::CHANNEL_HIDDEN => channels::push(kind, payload)?,
        group_dms::DM_UPDATED | group_dms::DM_LEFT => dms::push(kind, payload)?,
        kizuna_contract_conversation::threads::CHANNEL_MEMBER_UPDATED => threads::push(payload)?,
        _ => forums::push(kind, payload)?,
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
        can_mention_everyone: c.can_mention_everyone,
        joined: c.joined,
        hidden: c.hidden,
        slowmode_seconds: c.slowmode_seconds,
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
