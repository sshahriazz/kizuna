//! Reactions (slice 7.3): adding, removing, and who reacted. Split from
//! [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::{self as messaging, Message as _, reactions as r};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::workspaces;

/// `messaging.add_reaction` / `messaging.remove_reaction` (`add`):
/// committed, answered `Reacted`, then the channel's subscribers who may
/// see it (this connection included) hear `messaging.reaction_added` or
/// `_removed`. Doing it twice is answered unchanged and nobody hears.
pub(super) async fn react(command: &Command, commands: &Commands, add: bool) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let done = if add {
        let Ok(asked) = messaging::AddReaction::decode(command.payload.as_slice()) else {
            return invalid(workspaces::MALFORMED);
        };
        commands
            .workspaces
            .add_reaction(caller.principal, &asked)
            .await
    } else {
        let Ok(asked) = messaging::RemoveReaction::decode(command.payload.as_slice()) else {
            return invalid(workspaces::MALFORMED);
        };
        commands
            .workspaces
            .remove_reaction(caller.principal, &asked)
            .await
    };
    match done {
        Ok((reacted, changed)) => {
            if let Some(changed) = changed {
                channels::deliver_reaction(&commands.sessions, &commands.workspaces, &changed)
                    .await;
            }
            ok(r::REACTED_TYPE, reacted.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_reactions` (see): who reacted with one emoji.
pub(super) async fn fetch_reactions(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchReactions::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_reactions(caller.principal, &asked)
        .await
    {
        Ok(reactors) => ok(r::REACTORS_TYPE, reactors.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
