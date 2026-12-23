//! A channel's access and mutes on the wire (slices 5.2, 10.2). `mod.rs`
//! routes here.

use kizuna_client_core::backend::access::ends;
use kizuna_client_core::backend::{
    AccessLevel, ChannelAccess, ChannelAccessChange, ChannelAccessEntry, ChannelId, ChannelMute,
    IdError, MuteFor, PersonId, Subject,
};
use kizuna_contract_access::{self as access, channel_access as editor};
use kizuna_contract_envelope::Any;

use super::super::ids::{all, id, maybe_id};
use super::super::{Fault, Request, decode};
use super::{subject, who};

pub(super) fn set(
    channel: ChannelId,
    to: Subject,
    level: AccessLevel,
    until_ms: Option<i64>,
    only_add: bool,
) -> Request {
    let (role_id, principal_id) = who(to);
    Request::new(
        access::SET_CHANNEL_ACCESS,
        &access::SetChannelAccess {
            channel_id: channel.to_wire(),
            principal_id,
            level: level.to_wire().into(),
            role_id,
            until_ms: until_ms.unwrap_or(0),
            only_add,
        },
    )
}

pub(super) fn remove(channel: ChannelId, from: Subject) -> Request {
    let (role_id, principal_id) = who(from);
    Request::new(
        access::REMOVE_CHANNEL_ACCESS,
        &access::RemoveChannelAccess {
            channel_id: channel.to_wire(),
            principal_id,
            role_id,
        },
    )
}

pub(super) fn fetch(channel: ChannelId) -> Request {
    Request::new(
        editor::FETCH_CHANNEL_ACCESS,
        &editor::FetchChannelAccess {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn mute(
    channel: ChannelId,
    person: PersonId,
    duration: MuteFor,
    reason: &str,
) -> Request {
    Request::new(
        editor::MUTE_MEMBER,
        &editor::MuteMember {
            channel_id: channel.to_wire(),
            principal_id: person.to_wire(),
            duration: duration.to_wire().into(),
            reason: reason.to_owned(),
        },
    )
}

pub(super) fn unmute(channel: ChannelId, person: PersonId) -> Request {
    Request::new(
        editor::UNMUTE_MEMBER,
        &editor::UnmuteMember {
            channel_id: channel.to_wire(),
            principal_id: person.to_wire(),
        },
    )
}

pub(super) fn changed(any: &Any) -> Result<ChannelAccessChange, Fault> {
    let c: access::ChannelAccessChanged = decode(any, access::CHANNEL_ACCESS_CHANGED_TYPE)?;
    Ok(change(c)?)
}

pub(super) fn list(any: &Any) -> Result<ChannelAccess, Fault> {
    let l: editor::ChannelAccessList = decode(any, editor::CHANNEL_ACCESS_LIST_TYPE)?;
    Ok(ChannelAccess {
        workspace: id(&l.workspace_id)?,
        channel: id(&l.channel_id)?,
        is_private: l.is_private,
        entries: all(l.entries, entry)?,
        mutes: all(l.mutes, mute_of)?,
    })
}

pub(super) fn muted(any: &Any) -> Result<ChannelMute, Fault> {
    let m: editor::ChannelMute = decode(any, editor::CHANNEL_MUTE_TYPE)?;
    Ok(mute_of(m)?)
}

/// A change to a channel's access as the app keeps it (no level: taken
/// off the list).
pub(super) fn change(c: access::ChannelAccessChanged) -> Result<ChannelAccessChange, IdError> {
    Ok(ChannelAccessChange {
        workspace: id(&c.workspace_id)?,
        channel: id(&c.channel_id)?,
        who: subject(&c.role_id, &c.principal_id)?,
        level: AccessLevel::from_wire(c.level()),
        member_count: c.member_count,
        until_ms: ends(c.until_ms),
        is_private: c.is_private,
    })
}

/// A line of the list (one without a level reads as seeing it).
fn entry(e: editor::ChannelAccessEntry) -> Result<ChannelAccessEntry, IdError> {
    Ok(ChannelAccessEntry {
        who: subject(&e.role_id, &e.principal_id)?,
        level: AccessLevel::from_wire(e.level()).unwrap_or(AccessLevel::See),
        until_ms: ends(e.until_ms),
    })
}

pub(super) fn mute_of(m: editor::ChannelMute) -> Result<ChannelMute, IdError> {
    Ok(ChannelMute {
        workspace: id(&m.workspace_id)?,
        channel: id(&m.channel_id)?,
        person: id(&m.principal_id)?,
        until_ms: ends(m.until_ms),
        set_by: maybe_id(&m.set_by)?,
        reason: m.reason,
    })
}
