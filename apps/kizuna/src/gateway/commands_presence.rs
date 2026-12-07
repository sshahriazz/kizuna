//! Presence (slice 8.1): setting one's own, and watching others'. Split
//! from [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_identity::presence::{self, Message as _};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// `identity.set_presence`: the caller's choice, invisible, this device's
/// away; their other sessions and their watchers hear the change.
pub(super) fn set_presence(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = presence::SetPresence::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .presence
        .set(caller.principal, commands.connection, &asked)
    {
        Ok(mine) => ok(presence::PRESENCE_TYPE, mine.encode_to_vec()),
        Err(why) => invalid(why),
    }
}

/// `identity.subscribe_presence`: this connection watches exactly these
/// people (those who share a workspace with the caller; others left out).
pub(super) async fn subscribe_presence(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = presence::SubscribePresence::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .people_seen(
            caller.principal,
            &asked.principal_ids,
            (presence::WATCH_MAX, presence::TOO_MANY_PEOPLE),
        )
        .await
    {
        Ok(seen) => {
            let now = commands
                .presence
                .watch(commands.connection, caller.principal, &seen);
            ok(presence::PRESENCES_TYPE, now.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// After `gone` left a workspace (left, kicked or banned; 10.4 follow-up):
/// their connections stop watching those they no longer share a workspace
/// with, and so do those watching them. Off the command's path.
pub(super) fn recheck_presence(commands: &Commands, gone: uuid::Uuid) {
    let presence = commands.presence.clone();
    let sessions = commands.sessions.clone();
    let workspaces = commands.workspaces.clone();
    tokio::spawn(async move {
        for connection in sessions.live_connections(gone) {
            let watched = presence.watched(connection);
            if watched.is_empty() {
                continue;
            }
            match workspaces.co_members(gone, &watched).await {
                Ok(still) => {
                    let lost: Vec<uuid::Uuid> =
                        watched.into_iter().filter(|p| !still.contains(p)).collect();
                    presence.stop_watching(connection, &lost);
                }
                Err(e) => tracing::warn!(error = %e, "presence not rechecked after a departure"),
            }
        }
        for connection in presence.watchers_of(gone) {
            let Some(watcher) = sessions.principal_of(connection) else {
                continue;
            };
            match workspaces.co_members(watcher, &[gone]).await {
                Ok(still) if still.is_empty() => presence.stop_watching(connection, &[gone]),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "presence not rechecked after a departure"),
            }
        }
    });
}
