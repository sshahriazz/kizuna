//! Who is in a workspace (slice 7.4: the `@` picker; 4.3: the member
//! list, ordered by presence as the asker sees it): its members found by
//! name, and its roles. Split from [`super`] to keep it small.

use kizuna_contract_access as roles;
use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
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
