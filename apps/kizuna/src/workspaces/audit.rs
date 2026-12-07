//! Security activity (slice 3.5): a person's own audit events, newest
//! first, a page at a time. The audit log is written by
//! [`crate::audit`] (sign-ins, sessions ending, the identity server's
//! events); this reads it back the way the Security page shows it.

use kizuna_contract_audit as contract;
use kizuna_module_audit::{Cursor, Row};
use uuid::Uuid;

use super::{Error, Workspaces, unavailable};

/// The facts an event keeps as JSON: the device, and a short detail.
#[derive(serde::Deserialize, Default)]
struct Facts {
    #[serde(default)]
    device: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    place: String,
}

/// `row` as the contract shows it.
#[must_use]
pub fn event_of(row: &Row) -> contract::AuditEvent {
    let facts: Facts = serde_json::from_str(&row.details).unwrap_or_default();
    contract::AuditEvent {
        id: row.id.as_bytes().to_vec(),
        occurred_at_ms: row.occurred_at_ms,
        action: row.action.clone(),
        kind: contract::kind_of(&row.action).into(),
        source: match row.source.as_str() {
            "idp" => contract::Source::Idp,
            _ => contract::Source::Kizuna,
        }
        .into(),
        count: u32::try_from(row.count).unwrap_or(1),
        device: facts.device,
        detail: facts.detail,
        session_id: row
            .target
            .map(|t| t.as_bytes().to_vec())
            .unwrap_or_default(),
        place: facts.place,
        ..contract::AuditEvent::default()
    }
}

impl Workspaces {
    /// `principal`'s own security events of the kinds asked (none: all)
    /// from the last [`contract::SECURITY_DAYS`], newest first; with a
    /// `workspace_id`, that workspace's log (10.5, [`super::audit_log`]).
    ///
    /// # Errors
    /// `Invalid` for an unknown kind or a half cursor; `Unavailable` when
    /// the database fails; a workspace's log as
    /// `Workspaces::workspace_log`.
    pub async fn fetch_audit_events(
        &self,
        principal: Uuid,
        asked: &contract::FetchAuditEvents,
    ) -> Result<contract::AuditEvents, Error> {
        // A workspace's log (10.5).
        if !asked.workspace_id.is_empty() {
            let workspace = Uuid::from_slice(&asked.workspace_id)
                .map_err(|_| Error::Invalid(super::MALFORMED.into()))?;
            return self.workspace_log(principal, workspace, asked).await;
        }
        let mut kinds = Vec::with_capacity(asked.kinds.len());
        for k in &asked.kinds {
            match contract::SecurityKind::try_from(*k) {
                Ok(contract::SecurityKind::Unspecified) | Err(_) => {
                    return Err(Error::Invalid("Unknown kind of security event.".into()));
                }
                Ok(kind) => kinds.push(kind),
            }
        }
        let before = match (asked.before_ms, asked.before_id.as_slice()) {
            (0, []) => None,
            (ms, id) if ms > 0 => Some(Cursor {
                occurred_at_ms: ms,
                id: Uuid::from_slice(id).map_err(|_| Error::Invalid(super::MALFORMED.into()))?,
            }),
            _ => return Err(Error::Invalid(super::MALFORMED.into())),
        };
        let limit = match asked.limit {
            0 => contract::AUDIT_PAGE_DEFAULT,
            n => n.min(contract::AUDIT_PAGE_MAX),
        };
        let (mut rows, total) = self
            .audit
            .own_events(
                principal,
                &contract::actions_of(&kinds),
                contract::SECURITY_DAYS,
                before,
                i64::from(limit) + 1,
                i64::from(contract::AUDIT_TOTAL_CAP),
            )
            .await
            .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        Ok(contract::AuditEvents {
            events: rows.iter().map(event_of).collect(),
            more,
            total: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }

    /// The audit log.
    #[must_use]
    pub fn audit(&self) -> &kizuna_module_audit::Audit {
        &self.audit
    }
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
