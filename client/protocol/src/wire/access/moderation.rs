//! Bans, timeouts and automod on the wire (slices 10.4, 10.5). `mod.rs`
//! routes here.

use kizuna_client_core::backend::access::ends;
use kizuna_client_core::backend::{
    AutomodChange, AutomodRules, Ban, Bans, BansQuery, DeleteWindow, IdError, PersonId, Timeout,
    TimeoutFor, WorkspaceId,
};
use kizuna_contract_access::moderation as wire;
use kizuna_contract_envelope::Any;

use super::super::ids::{all, id, maybe_id};
use super::super::{Fault, Request, decode};

pub(super) fn ban(
    workspace: WorkspaceId,
    person: PersonId,
    reason: &str,
    delete_messages: DeleteWindow,
) -> Request {
    Request::new(
        wire::BAN_MEMBER,
        &wire::BanMember {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
            reason: reason.to_owned(),
            delete_messages: delete_messages.to_wire().into(),
        },
    )
}

pub(super) fn unban(workspace: WorkspaceId, person: PersonId) -> Request {
    Request::new(
        wire::UNBAN_MEMBER,
        &wire::UnbanMember {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
        },
    )
}

pub(super) fn time_out(
    workspace: WorkspaceId,
    person: PersonId,
    duration: TimeoutFor,
    reason: &str,
) -> Request {
    Request::new(
        wire::TIMEOUT_MEMBER,
        &wire::TimeoutMember {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
            duration: duration.to_wire().into(),
            reason: reason.to_owned(),
        },
    )
}

pub(super) fn end_timeout(workspace: WorkspaceId, person: PersonId) -> Request {
    Request::new(
        wire::END_TIMEOUT,
        &wire::EndTimeout {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
        },
    )
}

pub(super) fn fetch_bans(query: &BansQuery) -> Request {
    Request::new(
        wire::FETCH_BANS,
        &wire::FetchBans {
            workspace_id: query.workspace.to_wire(),
            before_ms: query.before.map_or(0, |(ms, _)| ms),
            before_id: query
                .before
                .map_or_else(Vec::new, |(_, person)| person.to_wire()),
            limit: query.limit,
        },
    )
}

pub(super) fn fetch_automod(workspace: WorkspaceId) -> Request {
    Request::new(
        wire::FETCH_AUTOMOD_RULES,
        &wire::FetchAutomodRules {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn update_automod(change: &AutomodChange) -> Request {
    Request::new(
        wire::UPDATE_AUTOMOD,
        &wire::UpdateAutomod {
            workspace_id: change.workspace.to_wire(),
            block_links_from_new_members: change.block_links_from_new_members,
            new_member_minutes: change.new_member_minutes,
            word_filter_enabled: change.word_filter_enabled,
            set_words: change.words.is_some(),
            words: change.words.clone().unwrap_or_default(),
        },
    )
}

pub(super) fn banned(any: &Any) -> Result<Ban, Fault> {
    let b: wire::Ban = decode(any, wire::BAN_TYPE)?;
    Ok(ban_of(b)?)
}

pub(super) fn timed_out(any: &Any) -> Result<Timeout, Fault> {
    let t: wire::Timeout = decode(any, wire::TIMEOUT_TYPE)?;
    Ok(timeout_of(t)?)
}

/// `access.fetch_bans` answers with a page of the workspace asked about.
pub(super) fn bans(workspace: WorkspaceId, any: &Any) -> Result<Bans, Fault> {
    let b: wire::Bans = decode(any, wire::BANS_TYPE)?;
    Ok(Bans {
        workspace,
        bans: all(b.bans, ban_of)?,
        more: b.more,
        total: b.total,
        timeouts: all(b.timeouts, timeout_of)?,
    })
}

pub(super) fn automod(any: &Any) -> Result<AutomodRules, Fault> {
    let a: wire::AutomodRules = decode(any, wire::AUTOMOD_RULES_TYPE)?;
    Ok(automod_of(a)?)
}

pub(super) fn ban_of(b: wire::Ban) -> Result<Ban, IdError> {
    Ok(Ban {
        workspace: id(&b.workspace_id)?,
        person: id(&b.principal_id)?,
        banned_by: maybe_id(&b.banned_by)?,
        lifted_at_ms: ends(b.lifted_at_ms),
        banned_at_ms: b.banned_at_ms,
        reason: b.reason,
        username: b.username,
        display_name: b.display_name,
        deleted_messages: b.deleted_messages,
    })
}

pub(super) fn timeout_of(t: wire::Timeout) -> Result<Timeout, IdError> {
    Ok(Timeout {
        workspace: id(&t.workspace_id)?,
        person: id(&t.principal_id)?,
        until_ms: ends(t.until_ms),
        set_by: maybe_id(&t.set_by)?,
        reason: t.reason,
    })
}

pub(super) fn automod_of(a: wire::AutomodRules) -> Result<AutomodRules, IdError> {
    Ok(AutomodRules {
        workspace: id(&a.workspace_id)?,
        block_links_from_new_members: a.block_links_from_new_members,
        new_member_minutes: a.new_member_minutes,
        word_filter_enabled: a.word_filter_enabled,
        words: a.words,
    })
}
