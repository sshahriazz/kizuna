//! Settings → Roles (slice 10.1): the role editor, the order, who can do
//! what and the roles a member holds. Everyone in the workspace hears each
//! change (not the session that made it: it has the reply); those whose
//! permissions it may have changed hear `access.permissions_changed` (10.3).
//! Split from [`super`] to keep it small.

use kizuna_contract_access::{self as access, Message, roles};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, Announced, Workspaces};

/// Tells the audience each event; answers with the value.
pub(super) fn told<T: Message>(
    commands: &Commands,
    caller: Caller,
    type_url: &str,
    done: Result<Announced<T>, workspaces::Error>,
) -> reply::Result {
    match done {
        Ok(done) => {
            for (kind, payload) in done.events {
                let push = Push::new(kind, payload);
                commands
                    .sessions
                    .push_to_each(&done.audience, caller.session, &push);
            }
            super::permissions::permissions_changed(commands, done.affected);
            ok(type_url, done.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// Decodes `M`, runs `run` as the signed-in caller, and tells.
async fn run<M, T, F>(
    command: &Command,
    commands: &Commands,
    type_url: &str,
    run: F,
) -> reply::Result
where
    M: Message + Default,
    T: Message,
    F: AsyncFnOnce(&Workspaces, uuid::Uuid, &M) -> Result<Announced<T>, workspaces::Error>,
{
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = M::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = run(&commands.workspaces, caller.principal, &asked).await;
    told(commands, caller, type_url, done)
}

/// `access.create_role` (manage_roles): the new role.
pub(super) async fn create_role(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::ROLE_TYPE,
        async |w, p, a: &roles::CreateRole| w.create_role(p, a).await,
    )
    .await
}

/// `access.update_role` (manage_roles, a role below): the role now.
pub(super) async fn update_role(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::ROLE_TYPE,
        async |w, p, a: &roles::UpdateRole| w.update_role(p, a).await,
    )
    .await
}

/// `access.reorder_roles` (manage_roles): every role now.
pub(super) async fn reorder_roles(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        access::ROLES_TYPE,
        async |w, p, a: &roles::ReorderRoles| w.reorder_roles(p, a).await,
    )
    .await
}

/// `access.delete_role` (manage_roles, a role below).
pub(super) async fn delete_role(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::ROLE_DELETED_TYPE,
        async |w, p, a: &roles::DeleteRole| w.delete_role(p, a).await,
    )
    .await
}

/// `access.set_member_roles` (manage_roles; roles and person below).
pub(super) async fn set_member_roles(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::MEMBER_ROLES_TYPE,
        async |w, p, a: &roles::SetMemberRoles| w.set_member_roles(p, a).await,
    )
    .await
}

/// `access.grant` (manage_roles; a role or person below; one's own).
pub(super) async fn grant(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::WORKSPACE_GRANT_TYPE,
        async |w, p, a: &roles::Grant| w.grant(p, a).await,
    )
    .await
}

/// `access.revoke` (as `access.grant`).
pub(super) async fn revoke(command: &Command, commands: &Commands) -> reply::Result {
    run(
        command,
        commands,
        roles::WORKSPACE_GRANT_TYPE,
        async |w, p, a: &roles::Revoke| w.revoke(p, a).await,
    )
    .await
}
