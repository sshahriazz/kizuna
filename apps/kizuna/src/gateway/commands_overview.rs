//! Workspace settings → Overview (slice 4.6): changing the settings and
//! handing over ownership (both people hear `access.permissions_changed`,
//! 10.4), and the numbers. Every member hears `directory.workspace_updated`
//! when something changed (not the session that changed it: it has the
//! reply), so a rename shows on every rail live. Split from [`super`] to
//! keep it small.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging as messaging;

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces::{self, Updated};

/// Tells every member but the session that asked, if anything changed; the
/// workspace as the caller sees it.
fn told(commands: &Commands, except: uuid::Uuid, done: Updated) -> reply::Result {
    if done.changed {
        let event = directory::WorkspaceUpdated {
            workspace: Some(directory::Workspace {
                me: None,
                ..done.workspace.clone()
            }),
        };
        let push = Push::new(directory::WORKSPACE_UPDATED, event.encode_to_vec());
        commands
            .sessions
            .push_to_each(&done.audience, except, &push);
    }
    ok(directory::WORKSPACE_TYPE, done.workspace.encode_to_vec())
}

/// `directory.update_workspace` (manage_workspace).
pub(super) async fn update_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::UpdateWorkspace::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .update_workspace(caller.principal, &asked)
        .await
    {
        Ok(done) => told(commands, caller.session, done),
        Err(err) => refused(&err),
    }
}

/// `directory.transfer_ownership` (the owner, to an admin).
pub(super) async fn transfer_ownership(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::TransferOwnership::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .transfer_ownership(caller.principal, &asked)
        .await
    {
        Ok(done) => {
            // Both people's permissions changed (10.4 follow-up).
            if let (true, Ok(ws), Ok(to)) = (
                done.changed,
                uuid::Uuid::from_slice(&asked.workspace_id),
                uuid::Uuid::from_slice(&asked.principal_id),
            ) {
                let affected = workspaces::Affected {
                    workspace: ws,
                    people: vec![caller.principal, to],
                };
                super::permissions::permissions_changed(commands, Some(affected));
            }
            told(commands, caller.session, done)
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_workspace_stats` (manage_workspace): Overview's numbers.
pub(super) async fn fetch_workspace_stats(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchWorkspaceStats::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .workspace_stats(caller.principal, &asked)
        .await
    {
        Ok(stats) => ok(
            messaging::stats::WORKSPACE_STATS_TYPE,
            stats.encode_to_vec(),
        ),
        Err(err) => refused(&err),
    }
}
