//! Discover and open join (slice 4.8). Split from [`super`] to keep it
//! small. A join is answered as accepting an invite is ([`joined`]): the
//! joiner's other sessions hear `directory.member_joined`, #general
//! "joined". Joining is limited per account and per address
//! ([`crate::gateway::joins`]) before anything runs.

use std::sync::Arc;

use kizuna_contract_directory::{self as directory, Message as _, discover as d};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, channels, invalid, key_of, ok, refused, replayed, signed_in};
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, Joined};

/// The caller, and the payload decoded; or the refusal.
fn asked<T: prost::Message + Default>(
    command: &Command,
    commands: &Commands,
) -> Result<(Caller, T), reply::Result> {
    let caller = signed_in(commands)?;
    let asked =
        T::decode(command.payload.as_slice()).map_err(|_| invalid(workspaces::MALFORMED))?;
    Ok((caller, asked))
}

/// A join's answer (an invite's or Discover's): the joiner's other
/// sessions hear `directory.member_joined`, then the members who can see
/// #general that it moved on ("joined", slice 6.1).
pub(super) async fn joined(
    command: &Command,
    commands: &Commands,
    caller: Caller,
    done: Result<Joined, workspaces::Error>,
) -> reply::Result {
    match done {
        Ok(Joined {
            workspace,
            joined,
            posted,
            replayed: again,
        }) => {
            replayed(command, again);
            if joined {
                let payload: Arc<[u8]> = directory::MemberJoined {
                    workspace: Some(workspace.clone()),
                }
                .encode_to_vec()
                .into();
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push {
                        kind: directory::MEMBER_JOINED,
                        payload,
                        at: None,
                    },
                );
            }
            // "joined" in #general, after the joiner's own devices hear
            // they're in.
            if let Some(posted) = &posted {
                channels::deliver(commands.here(), posted).await;
            }
            ok(directory::WORKSPACE_TYPE, workspace.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.discover_workspaces` (signed in).
pub(super) async fn discover_workspaces(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<d::DiscoverWorkspaces>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .discover_workspaces(caller.principal, &asked)
        .await
    {
        Ok(list) => ok(d::DISCOVERED_WORKSPACES_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.preview_workspace` (signed in; listed).
pub(super) async fn preview_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<d::PreviewWorkspace>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .preview_workspace(caller.principal, &asked)
        .await
    {
        Ok(preview) => ok(d::WORKSPACE_PREVIEW_TYPE, preview.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.join_workspace` (signed in; listed; not banned), limited
/// per account and per address.
pub(super) async fn join_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<d::JoinWorkspace>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    if let Err(wait) = commands.joins.take(caller.principal, commands.ip) {
        crate::gateway::metrics::rate_limited("joins");
        let after = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
        return refused(&workspaces::Error::Slowed(d::JOINING_TOO_FAST, after));
    }
    let done = commands
        .workspaces
        .join_workspace_once(caller.principal, &asked, key)
        .await;
    joined(command, commands, caller, done).await
}

/// `directory.set_discover_hidden` (a server admin).
pub(super) async fn set_discover_hidden(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<d::SetDiscoverHidden>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .set_discover_hidden(caller.principal, &asked)
        .await
    {
        Ok((hidden, _)) => ok(d::DISCOVER_HIDDEN_TYPE, hidden.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.fetch_discover_hidden` (a server admin).
pub(super) async fn fetch_discover_hidden(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<d::FetchDiscoverHidden>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .fetch_discover_hidden(caller.principal, &asked)
        .await
    {
        Ok(hidden) => ok(d::HIDDEN_WORKSPACES_TYPE, hidden.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
