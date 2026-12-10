//! DMs and groups (slices 9.1, 9.2) on the wire.

use kizuna_client_core::backend::{
    ChannelId, ConversationReply, Dm, DmPage, DmQuery, IdError, LastMessage, PersonId, Push,
};
use kizuna_contract_conversation::{self as conversation, group_dms};
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{all, id, ids, maybe_id, optional_id, to_wire};
use super::super::{Fault, Request, decode};

pub(super) fn open(people: &[PersonId]) -> Request {
    Request::new(
        conversation::OPEN_DM,
        &conversation::OpenDm {
            principal_ids: to_wire(people),
        },
    )
}

pub(super) fn fetch(query: &DmQuery) -> Request {
    let (after_channel, after_activity_ms) = match query.after {
        Some((channel, activity_ms)) => (Some(channel), activity_ms),
        None => (None, 0),
    };
    Request::new(
        conversation::FETCH_DMS,
        &conversation::FetchDms {
            query: query.query.clone(),
            limit: query.limit,
            after_channel_id: optional_id(after_channel),
            after_activity_ms,
        },
    )
}

pub(super) fn add(channel: ChannelId, people: &[PersonId]) -> Request {
    Request::new(
        group_dms::ADD_TO_GROUP_DM,
        &group_dms::AddToGroupDm {
            channel_id: channel.to_wire(),
            principal_ids: to_wire(people),
        },
    )
}

pub(super) fn rename(channel: ChannelId, name: &str) -> Request {
    Request::new(
        group_dms::RENAME_GROUP_DM,
        &group_dms::RenameGroupDm {
            channel_id: channel.to_wire(),
            name: name.to_owned(),
        },
    )
}

pub(super) fn leave(channel: ChannelId) -> Request {
    Request::new(
        group_dms::LEAVE_GROUP_DM,
        &group_dms::LeaveGroupDm {
            channel_id: channel.to_wire(),
        },
    )
}

/// The DM opened, grown or renamed.
pub(super) fn one(any: &Any) -> Result<ConversationReply, Fault> {
    let it: conversation::Dm = decode(any, conversation::DM_TYPE)?;
    Ok(ConversationReply::Dm(dm(it)?))
}

pub(super) fn page(any: &Any) -> Result<ConversationReply, Fault> {
    let page: conversation::Dms = decode(any, conversation::DMS_TYPE)?;
    Ok(ConversationReply::Dms(DmPage {
        dms: all(page.dms, dm)?,
        more: page.more,
    }))
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        group_dms::DM_UPDATED => group_dms::DmUpdated::decode(payload)
            .ok()
            .and_then(|u| u.dm)
            .map(dm)
            .transpose()?
            .map(Push::DmUpdated),
        group_dms::DM_LEFT => match group_dms::DmLeft::decode(payload) {
            Ok(left) => Some(Push::DmLeft {
                channel: id(&left.channel_id)?,
            }),
            Err(_) => None,
        },
        _ => None,
    })
}

/// A DM as the app keeps it.
fn dm(d: conversation::Dm) -> Result<Dm, IdError> {
    Ok(Dm {
        channel: id(&d.channel_id)?,
        participants: ids(&d.participant_ids)?,
        created_by: maybe_id(&d.created_by)?,
        created_at_ms: d.created_at_ms,
        last_seq: d.last_seq,
        last_message: d.last_message.map(last_message).transpose()?,
        activity_ms: d.activity_ms,
        group: d.group,
        name: d.name,
    })
}

/// A conversation's last (or first) message, as a list shows it.
pub(super) fn last_message(m: conversation::LastMessage) -> Result<LastMessage, IdError> {
    Ok(LastMessage {
        id: id(&m.id)?,
        author: id(&m.author_id)?,
        text: m.text,
        created_at_ms: m.created_at_ms,
        unreadable: m.unreadable,
    })
}
