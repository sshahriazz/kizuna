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
