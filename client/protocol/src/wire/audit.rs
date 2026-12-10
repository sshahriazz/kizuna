//! The audit log on the wire (C25; slices 3.5 and 10.5): a page of the
//! person's own security activity or of a workspace's log, and an entry
//! pushed as it is written. A kind this build doesn't know reads as no
//! kind (never a guessed one); a bad id is not understood, whole.

use kizuna_client_core::backend::audit::{
    AuditChange, AuditEntry, AuditPage, AuditQuery, AuditScope, AuditSource, AuditTarget,
    SecurityKind,
};
use kizuna_client_core::backend::{
    AuditCommand, AuditEntryId, AuditReply, CompliancePush, IdError, Push,
};
use kizuna_contract_audit as audit;
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::{all, id, maybe_id, optional_id};
use super::{Fault, Request, decode};

pub(super) fn request(command: &AuditCommand) -> Request {
    match command {
        AuditCommand::FetchAuditEvents(query) => {
            Request::new(audit::FETCH_AUDIT_EVENTS, &fetch(query))
        }
    }
}

pub(super) fn reply(command: &AuditCommand, any: &Any) -> Result<AuditReply, Fault> {
    Ok(match command {
        AuditCommand::FetchAuditEvents(_) => {
            let page: audit::AuditEvents = decode(any, audit::AUDIT_EVENTS_TYPE)?;
            AuditReply::Events(AuditPage {
                entries: all(page.events, entry)?,
                more: page.more,
                total: page.total,
            })
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    if kind != audit::EVENT_RECORDED {
        return Ok(None);
    }
    let recorded = audit::EventRecorded::decode(payload)
        .ok()
        .and_then(|r| r.event)
        .map(entry)
        .transpose()?;
    Ok(recorded.map(|e| Push::Compliance(CompliancePush::AuditRecorded(Box::new(e)))))
}

/// `query` as the server takes it: a workspace's filters, or one's own
/// kinds; the cursor's two halves together, or neither.
fn fetch(query: &AuditQuery) -> audit::FetchAuditEvents {
    let mut asked = audit::FetchAuditEvents {
        before_ms: query.before.map_or(0, |c| c.occurred_at_ms),
        before_id: optional_id(query.before.map(|c| c.id)),
        limit: query.limit,
        ..audit::FetchAuditEvents::default()
    };
    match &query.scope {
        AuditScope::Mine { kinds } => {
            asked.kinds = kinds.iter().map(|k| i32::from(to_wire(*k))).collect();
        }
        AuditScope::Workspace(filter) => {
            asked.workspace_id = filter.workspace.to_wire();
            asked.actor_id = optional_id(filter.actor);
            asked.actions.clone_from(&filter.actions);
            asked.since_ms = filter.since_ms.unwrap_or(0);
            asked.until_ms = filter.until_ms.unwrap_or(0);
        }
    }
    asked
}

/// A kind as the contract has it.
fn to_wire(kind: SecurityKind) -> audit::SecurityKind {
    match kind {
        SecurityKind::SignIn => audit::SecurityKind::SignIn,
        SecurityKind::FailedSignIn => audit::SecurityKind::FailedSignIn,
        SecurityKind::MethodChange => audit::SecurityKind::MethodChange,
        SecurityKind::NewDevice => audit::SecurityKind::NewDevice,
        SecurityKind::EndedSession => audit::SecurityKind::EndedSession,
        SecurityKind::DataRequest => audit::SecurityKind::DataRequest,
    }
}

/// A kind as the app keeps it (`None`: a workspace's entry, or a kind
/// this build doesn't know).
fn kind(kind: audit::SecurityKind) -> Option<SecurityKind> {
    match kind {
        audit::SecurityKind::Unspecified => None,
        audit::SecurityKind::SignIn => Some(SecurityKind::SignIn),
        audit::SecurityKind::FailedSignIn => Some(SecurityKind::FailedSignIn),
        audit::SecurityKind::MethodChange => Some(SecurityKind::MethodChange),
        audit::SecurityKind::NewDevice => Some(SecurityKind::NewDevice),
        audit::SecurityKind::EndedSession => Some(SecurityKind::EndedSession),
        audit::SecurityKind::DataRequest => Some(SecurityKind::DataRequest),
    }
}

/// An entry as the app keeps it.
fn entry(e: audit::AuditEvent) -> Result<AuditEntry, IdError> {
    let id: AuditEntryId = id(&e.id)?;
    let target_id: Option<AuditEntryId> = maybe_id(&e.target_id)?;
    let target = target_id.and_then(|t| AuditTarget::of(&e.target_kind, *t.as_bytes()));
    Ok(AuditEntry {
        id,
        kind: kind(e.kind()),
        source: match e.source() {
            audit::Source::Idp => AuditSource::Idp,
            audit::Source::Kizuna | audit::Source::Unspecified => AuditSource::Kizuna,
        },
        occurred_at_ms: e.occurred_at_ms,
        action: e.action,
        count: e.count.max(1),
        device: e.device,
        detail: e.detail,
        session: maybe_id(&e.session_id)?,
        place: e.place,
        actor: maybe_id(&e.actor_id)?,
        target,
        target_label: e.target_label,
        changes: e
            .changes
            .into_iter()
            .map(|c| AuditChange {
                field: c.field,
                before: c.before,
                after: c.after,
            })
            .collect(),
        reason: e.reason,
        chain_verified: e.chain_verified,
    })
}
