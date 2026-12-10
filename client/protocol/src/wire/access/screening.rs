//! Effective permissions (slice 10.3) and rules screening (10.6) on the
//! wire. `mod.rs` routes here.

use kizuna_client_core::backend::access::ends;
use kizuna_client_core::backend::{
    Because, ChannelPermissions, Denied, EffectivePermissions, IdError, RulesScreening,
    ScreeningChange, WorkspaceId,
};
use kizuna_contract_access::{permissions as p, screening as wire};
use kizuna_contract_envelope::Any;

use super::super::ids::{all, id, maybe_id, optional_id};
use super::super::{Fault, Request, decode};

pub(super) fn fetch_permissions(workspace: WorkspaceId) -> Request {
    Request::new(
        p::FETCH_EFFECTIVE_PERMISSIONS,
        &p::FetchEffectivePermissions {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn fetch(workspace: WorkspaceId) -> Request {
    Request::new(
        wire::FETCH_RULES_SCREENING,
        &wire::FetchRulesScreening {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn update(change: &ScreeningChange) -> Request {
    Request::new(
        wire::UPDATE_RULES_SCREENING,
        &wire::UpdateRulesScreening {
            workspace_id: change.workspace.to_wire(),
            enabled: change.enabled,
            // Empty: no rules channel; left out: as it is.
            rules_channel_id: change.rules_channel.map(optional_id),
        },
    )
}

pub(super) fn agree(workspace: WorkspaceId) -> Request {
    Request::new(
        wire::AGREE_TO_RULES,
        &wire::AgreeToRules {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn permissions(any: &Any) -> Result<EffectivePermissions, Fault> {
    let e: p::EffectivePermissions = decode(any, p::EFFECTIVE_PERMISSIONS_TYPE)?;
    Ok(EffectivePermissions {
        workspace: id(&e.workspace_id)?,
        owner: e.owner,
        my_position: e.my_position,
        capabilities: e.capabilities,
        denied: e.denied.into_iter().map(denied).collect(),
        channels: all(e.channels, |c| {
            Ok(ChannelPermissions {
                channel: id(&c.channel_id)?,
                allowed: c.allowed,
                denied: c.denied.into_iter().map(denied).collect(),
            })
        })?,
    })
}

pub(super) fn screening(any: &Any) -> Result<RulesScreening, Fault> {
    let s: wire::RulesScreening = decode(any, wire::RULES_SCREENING_TYPE)?;
    Ok(screening_of(s)?)
}

/// Why not, as the app keeps it (no reason given: not granted).
fn denied(d: p::Denied) -> Denied {
    Denied {
        because: Because::from_wire(d.because()),
        until_ms: ends(d.until_ms),
        name: d.name,
    }
}

pub(super) fn screening_of(s: wire::RulesScreening) -> Result<RulesScreening, IdError> {
    Ok(RulesScreening {
        workspace: id(&s.workspace_id)?,
        enabled: s.enabled,
        rules_channel: maybe_id(&s.rules_channel_id)?,
        awaiting: s.awaiting,
        agreed_at_ms: ends(s.agreed_at_ms),
    })
}
