//! Browsing, joining, leaving and hiding channels (slice 5.2): what each
//! person's sidebar lists (a channel's access list is
//! `commands_channel_access.rs`). The person's
//! other sessions hear what changed; "joined" reaches those who can see the
//! channel. Split from [`super`] to keep it small.

use kizuna_contract_conversation::joining as contract;
use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, SidebarChange};

/// `conversation.browse_channels`: every channel the caller can see.
pub(super) async fn browse_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::BrowseChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .browse_channels(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(contract::BROWSED_CHANNELS_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// The answer to a join, leave or hide: the person's other sessions hear
/// `event` when something changed; "joined" goes out after.
async fn told(
    commands: &Commands,
    caller: &Caller,
    event: &'static str,
    done: Result<SidebarChange, workspaces::Error>,
) -> reply::Result {
    match done {
        Ok(change) => {
            let payload = change.channel.encode_to_vec();
            if change.changed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(event, payload.clone()),
                );
            }
            if let Some(posted) = &change.posted {
                channels::deliver(commands.here(), posted).await;
            }
            ok(conv::CHANNEL_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.join_channel` (a team's channel).
pub(super) async fn join_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::JoinChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .join_channel(caller.principal, &asked)
        .await;
    told(commands, &caller, contract::CHANNEL_MEMBER_ADDED, done).await
}

/// `conversation.leave_channel` (a team's channel).
pub(super) async fn leave_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::LeaveChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .leave_channel(caller.principal, &asked)
        .await;
    told(commands, &caller, contract::CHANNEL_MEMBER_REMOVED, done).await
}

/// `conversation.hide_channel` (a community's channel).
pub(super) async fn hide_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::HideChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .hide_channel(caller.principal, &asked)
        .await;
    told(commands, &caller, contract::CHANNEL_HIDDEN, done).await
}
