//! Profiles (slices 6.1 and 3.4): read by id, your own changed (your
//! custom status too, slice 8.4), and the channels you have in common
//! with someone. Split from [`super`] to keep
//! it small.

use kizuna_contract_conversation as conversation;
use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_identity::profiles::{self, Message as _};
use kizuna_contract_identity::status;

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::{Caller, Push};
use crate::workspaces;

/// `identity.fetch_profiles`: the profiles of the people asked for who
/// share a workspace with the caller (and the caller's own).
pub(super) async fn fetch_profiles(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = profiles::FetchProfiles::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_profiles(caller.principal, &asked.principal_ids)
        .await
    {
        Ok(found) => ok(profiles::PROFILES_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `identity.update_profile`: kept, answered with the profile now; the
/// caller's other sessions and the connections watching them (member
/// lists, DMs, profile cards: `identity.subscribe_presence`, which checked
/// they may see the person) hear `identity.profile_updated`.
pub(super) async fn update_profile(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = profiles::UpdateProfile::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let now = commands
        .workspaces
        .update_profile(caller.principal, &asked)
        .await;
    tell_profile(commands, caller, now)
}

/// `identity.set_status`: your custom status kept (empty clears it),
/// answered and told as [`update_profile`].
pub(super) async fn set_status(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = status::SetStatus::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let now = commands
        .workspaces
        .set_status(caller.principal, &asked)
        .await;
    tell_profile(commands, caller, now)
}

/// The caller's profile as it is `now`, answered; their other sessions and
/// the connections watching them hear `identity.profile_updated`.
fn tell_profile(
    commands: &Commands,
    caller: Caller,
    now: Result<profiles::Profile, workspaces::Error>,
) -> reply::Result {
    match now {
        Ok(now) => {
            let push = Push::new(
                profiles::PROFILE_UPDATED,
                profiles::ProfileUpdated {
                    profile: Some(now.clone()),
                }
                .encode_to_vec(),
            );
            commands
                .sessions
                .push_to(caller.principal, caller.session, &push);
            let watching = commands.presence.watchers_of(caller.principal);
            commands.sessions.push_to_connections(&watching, &push);
            ok(profiles::PROFILE_TYPE, now.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_common_channels` (a member): the channels of the
/// workspace both the caller and the person asked about can see.
pub(super) async fn fetch_common_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::FetchCommonChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_common_channels(caller.principal, &asked)
        .await
    {
        Ok(common) => ok(conversation::COMMON_CHANNELS_TYPE, common.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
