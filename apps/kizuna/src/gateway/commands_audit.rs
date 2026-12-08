//! Security activity (slice 3.5): a person's own audit events. New ones
//! arrive as `audit.event_recorded` ([`crate::audit`]). A workspace's log
//! (10.5) read here is the one the connection has open: its new entries
//! arrive the same way ([`crate::audit_live`]). Split from [`super`] to
//! keep it small.

use kizuna_contract_audit::{self as audit, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// `audit.fetch_audit_events`: the caller's own, newest first.
pub(super) async fn fetch_audit_events(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = audit::FetchAuditEvents::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_audit_events(caller.principal, &asked)
        .await
    {
        Ok(found) => {
            // The log read is the one it has open (follow-up 10.5): a
            // workspace's new entries come to it as they are written.
            let watching = uuid::Uuid::from_slice(&asked.workspace_id).ok();
            commands
                .sessions
                .watch_audit_log(commands.connection, watching);
            ok(audit::AUDIT_EVENTS_TYPE, found.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}
