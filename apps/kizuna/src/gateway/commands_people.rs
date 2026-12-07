//! Who is in a workspace (slice 7.4: the `@` picker; 4.3: the member
//! list, ordered by presence as the asker sees it): its members found by
//! name, and its roles; 4.4: the rail's order; 4.5: leaving and kicks.
//! Split from [`super`] to keep it small.

use kizuna_contract_access as roles;
use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `directory.fetch_members`: a page of members matching a name.
pub(super) async fn fetch_members(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::FetchMembers::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let me = caller.principal;
    match commands
        .workspaces
        .fetch_members_seen(me, &asked, |ids| commands.presence.ranks(me, ids))
        .await
    {
        Ok(found) => ok(directory::MEMBERS_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `access.fetch_roles`: the workspace's roles.
pub(super) async fn fetch_roles(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = roles::FetchRoles::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_roles(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(roles::ROLES_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.reorder_workspaces` (4.4): the rail's order, the person's
/// own; their other sessions hear `directory.workspaces_reordered` when it
/// changed (never the one that asked: it has the reply).
pub(super) async fn reorder_workspaces(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::ReorderWorkspaces::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands.workspaces.reorder(caller.principal, &asked).await {
        Ok((order, changed)) => {
            let payload = order.encode_to_vec();
            if changed {
                let push = Push::new(directory::WORKSPACES_REORDERED, payload.clone());
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            ok(directory::WORKSPACE_ORDER_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `directory.leave_workspace` (4.5): the caller's other sessions hear
/// `directory.member_left` (the rail drops the workspace).
pub(super) async fn leave_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::LeaveWorkspace::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands.workspaces.leave(caller.principal, &asked).await {
        Ok(done) => told(commands, caller.principal, caller.session, done),
        Err(err) => refused(&err),
    }
}

/// `directory.kick_member` (4.5): every session of the person kicked hears
/// `directory.member_left`, and drops the workspace.
pub(super) async fn kick_member(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::KickMember::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands.workspaces.kick(caller.principal, &asked).await {
        Ok(done) => match uuid::Uuid::from_slice(&done.left.principal_id) {
            Ok(kicked) => {
                if let (true, Ok(ws)) = (
                    done.changed,
                    uuid::Uuid::from_slice(&done.left.workspace_id),
                ) {
                    let affected = workspaces::Affected::one(ws, kicked);
                    super::permissions::permissions_changed(commands, Some(affected));
                }
                told(commands, kicked, uuid::Uuid::nil(), done)
            }
            Err(_) => invalid(workspaces::MALFORMED),
        },
        Err(err) => refused(&err),
    }
}

/// Tells `who`'s sessions but `except` that they left, if they did; the
/// answer to the one who asked.
fn told(
    commands: &Commands,
    who: uuid::Uuid,
    except: uuid::Uuid,
    done: workspaces::Departed,
) -> reply::Result {
    let payload = done.left.encode_to_vec();
    if done.changed {
        let push = Push::new(directory::MEMBER_LEFT, payload.clone());
        commands.sessions.push_to(who, except, &push);
        super::presence::recheck_presence(commands, who);
    }
    ok(directory::MEMBER_LEFT_TYPE, payload)
}
