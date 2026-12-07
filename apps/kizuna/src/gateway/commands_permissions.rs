//! Effective permissions (slice 10.3): `access.fetch_effective_permissions`
//! and the `access.permissions_changed` hint. Split from [`super`] to keep
//! it small.
//!
//! The hint goes to each person a change may have changed things for, on
//! all their sessions, once the relay has written the change to SpiceDB
//! (so what they fetch next has it), or after [`SETTLE_MAX`] if it hasn't:
//! off the command's path, the reply doesn't wait.

use std::time::Duration;

use kizuna_contract_access::{Message as _, permissions as p};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces::{self, Affected};

/// The longest a hint waits for SpiceDB to have the change.
const SETTLE_MAX: Duration = Duration::from_secs(2);

/// `access.fetch_effective_permissions` (a member).
pub(super) async fn fetch_effective_permissions(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = p::FetchEffectivePermissions::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .effective_permissions(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(p::EFFECTIVE_PERMISSIONS_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// Tells `affected` their permissions may have changed, once SpiceDB has
/// the change.
pub(super) fn permissions_changed(commands: &Commands, affected: Option<Affected>) {
    let Some(affected) = affected.filter(|a| !a.people.is_empty()) else {
        return;
    };
    let access = commands.workspaces.access().clone();
    let sessions = commands.sessions.clone();
    tokio::spawn(async move {
        if !access.settled(affected.workspace, SETTLE_MAX).await {
            tracing::debug!(workspace = %affected.workspace, "permissions_changed before the relay");
        }
        let push = Push::new(
            p::PERMISSIONS_CHANGED,
            p::PermissionsChanged {
                workspace_id: affected.workspace.as_bytes().to_vec(),
            }
            .encode_to_vec(),
        );
        sessions.push_to_each(&affected.people, uuid::Uuid::nil(), &push);
    });
}
