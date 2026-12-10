//! A channel's settings (slice 5.3), joining, leaving and hiding (5.2),
//! its details (5.4), the channels two people share (3.4) and the
//! switcher's search (12.1) on the wire.

use kizuna_client_core::backend::{
    ChannelChange, ChannelDetails, ChannelGone, ChannelId, ChannelUpdate, ConversationReply,
    IdError, PersonId, PlacedChannel, Push, WorkspaceId,
};
use kizuna_contract_conversation::{self as conversation, details, joining, search, settings};
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{all, id, ids, maybe_id, optional_id};
use super::super::{Fault, Request, decode};
use super::channel;

pub(super) fn update(change: &ChannelChange) -> Request {
    Request::new(
        settings::UPDATE_CHANNEL,
        &settings::UpdateChannel {
            channel_id: change.channel.to_wire(),
            name: change.name.clone(),
            topic: change.topic.clone(),
            place: change.place.map(|p| settings::ChannelPlace {
                category_id: optional_id(p.category),
                position: p.position,
            }),
            slowmode_seconds: change.slowmode_seconds,
        },
    )
}

pub(super) fn archive(channel: ChannelId) -> Request {
    Request::new(
        settings::ARCHIVE_CHANNEL,
        &settings::ArchiveChannel {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn browse(workspace: WorkspaceId, query: &str) -> Request {
    Request::new(
        joining::BROWSE_CHANNELS,
        &joining::BrowseChannels {
            workspace_id: workspace.to_wire(),
            query: query.to_owned(),
        },
    )
}

pub(super) fn join(channel: ChannelId) -> Request {
    Request::new(
        joining::JOIN_CHANNEL,
        &joining::JoinChannel {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn leave(channel: ChannelId) -> Request {
    Request::new(
        joining::LEAVE_CHANNEL,
        &joining::LeaveChannel {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn hide(channel: ChannelId, hidden: bool) -> Request {
    Request::new(
        joining::HIDE_CHANNEL,
        &joining::HideChannel {
            channel_id: channel.to_wire(),
            hidden,
        },
    )
}

pub(super) fn details(channel: ChannelId) -> Request {
    Request::new(
        details::FETCH_CHANNEL_DETAILS,
        &details::FetchChannelDetails {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn common(workspace: WorkspaceId, person: PersonId) -> Request {
    Request::new(
        conversation::FETCH_COMMON_CHANNELS,
        &conversation::FetchCommonChannels {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
        },
    )
}

pub(super) fn search(query: &str, workspace: Option<WorkspaceId>, limit: u32) -> Request {
    Request::new(
        search::SEARCH_CHANNELS,
        &search::SearchChannels {
            query: query.to_owned(),
            workspace_id: optional_id(workspace),
            limit,
        },
    )
}

pub(super) fn updated(any: &Any) -> Result<ConversationReply, Fault> {
    let now: settings::ChannelUpdated = decode(any, settings::CHANNEL_UPDATED_TYPE)?;
    Ok(ConversationReply::ChannelUpdated(update_of(now)?))
}

pub(super) fn archived(any: &Any) -> Result<ConversationReply, Fault> {
    let gone: settings::ChannelArchived = decode(any, settings::CHANNEL_ARCHIVED_TYPE)?;
    Ok(ConversationReply::ChannelArchived(gone_of(&gone)?))
}

pub(super) fn browsed(any: &Any) -> Result<ConversationReply, Fault> {
    let list: joining::BrowsedChannels = decode(any, joining::BROWSED_CHANNELS_TYPE)?;
    Ok(ConversationReply::Browsed {
        workspace: id(&list.workspace_id)?,
        channels: all(list.channels, channel)?,
    })
}

pub(super) fn detailed(any: &Any) -> Result<ConversationReply, Fault> {
    let d: details::ChannelDetails = decode(any, details::CHANNEL_DETAILS_TYPE)?;
    // Details without their channel aren't details.
    let Some(about) = d.channel else {
        return Err(Fault::NotUnderstood);
    };
    Ok(ConversationReply::Details(Box::new(ChannelDetails {
        channel: channel(about)?,
        created_by_name: d.created_by_name,
        can_manage: d.can_manage,
        everyone: d.everyone,
        members: ids(&d.member_ids)?,
        next_post_at_ms: (d.next_post_at_ms != 0).then_some(d.next_post_at_ms),
    })))
}

pub(super) fn shared(any: &Any) -> Result<ConversationReply, Fault> {
    let common: conversation::CommonChannels = decode(any, conversation::COMMON_CHANNELS_TYPE)?;
    Ok(ConversationReply::CommonChannels(ids(&common.channel_ids)?))
}

pub(super) fn found(any: &Any) -> Result<ConversationReply, Fault> {
    let matches: search::ChannelMatches = decode(any, search::CHANNEL_MATCHES_TYPE)?;
    Ok(ConversationReply::ChannelMatches(all(
        matches.channels,
        channel,
    )?))
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        settings::CHANNEL_UPDATED => settings::ChannelUpdated::decode(payload)
            .ok()
            .map(update_of)
            .transpose()?
            .map(Push::ChannelUpdated),
        settings::CHANNEL_ARCHIVED => settings::ChannelArchived::decode(payload)
            .ok()
            .map(|g| gone_of(&g))
            .transpose()?
            .map(Push::ChannelArchived),
        joining::CHANNEL_MEMBER_ADDED
        | joining::CHANNEL_MEMBER_REMOVED
        | joining::CHANNEL_HIDDEN => {
            let Ok(c) = conversation::Channel::decode(payload) else {
                return Ok(None);
            };
            let c = channel(c)?;
            Some(match kind {
                joining::CHANNEL_MEMBER_ADDED => Push::ChannelJoined(c),
                joining::CHANNEL_MEMBER_REMOVED => Push::ChannelLeft(c),
                _ => Push::ChannelHidden(c),
            })
        }
        _ => None,
    })
}

/// A settings change as the app keeps it.
fn update_of(u: settings::ChannelUpdated) -> Result<ChannelUpdate, IdError> {
    Ok(ChannelUpdate {
        workspace: id(&u.workspace_id)?,
        channel: id(&u.channel_id)?,
        name: u.name,
        topic: u.topic,
        places: all(u.places, |p| {
            Ok(PlacedChannel {
                channel: id(&p.channel_id)?,
                category: maybe_id(&p.category_id)?,
                position: p.position,
            })
        })?,
        slowmode_seconds: u.slowmode_seconds,
    })
}

fn gone_of(g: &settings::ChannelArchived) -> Result<ChannelGone, IdError> {
    Ok(ChannelGone {
        workspace: id(&g.workspace_id)?,
        channel: id(&g.channel_id)?,
    })
}
