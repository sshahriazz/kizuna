//! A channel's access and mutes (slices 5.2 and 10.2): the access editor,
//! its read, and muting. Split from [`super`] to keep it small.
//!
//! - A person whose access changed hears it on all their sessions:
//!   someone new to a private channel `conversation.channel_created`,
//!   someone in it already their new level, someone taken out so. A role's
//!   change goes to the caller's other sessions.
//! - A mute or unmute reaches the person and the caller's other sessions.
//! - Whoever's permissions changed (the person; for a role, everyone in the
//!   workspace) hears `access.permissions_changed` (10.3).

use kizuna_contract_access::{self as access, channel_access as editor};
use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, AccessChange, MuteChange};

fn told_access(
    commands: &Commands,
    caller: Caller,
    done: Result<AccessChange, workspaces::Error>,
    event: &'static str,
) -> reply::Result {
    match done {
        Ok(access) => {
            let payload = access.change.encode_to_vec();
            if access.changed {
                match access.person {
                    Some(person) => {
                        let push = match access.appeared {
                            Some(channel) => Push::new(
                                conv::CHANNEL_CREATED,
                                conv::ChannelCreated {
                                    channel: Some(channel),
                                }
                                .encode_to_vec(),
                            ),
                            None => Push::new(event, payload.clone()),
                        };
                        commands.sessions.push_to(person, uuid::Uuid::nil(), &push);
                    }
                    None => commands.sessions.push_to(
                        caller.principal,
                        caller.session,
                        &Push::new(event, payload.clone()),
                    ),
                }
            }
            super::permissions::permissions_changed(commands, access.affected);
            ok(access::CHANNEL_ACCESS_CHANGED_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

fn told_mute(
    commands: &Commands,
    caller: Caller,
    done: Result<MuteChange, workspaces::Error>,
    event: &'static str,
) -> reply::Result {
    match done {
        Ok(mute) => {
            let payload = mute.value.encode_to_vec();
            if mute.changed {
                let push = Push::new(event, payload.clone());
                commands
                    .sessions
                    .push_to(mute.person, uuid::Uuid::nil(), &push);
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            super::permissions::permissions_changed(commands, mute.affected);
            ok(editor::CHANNEL_MUTE_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `access.set_channel_access` (manage the channel).
pub(super) async fn set_channel_access(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = access::SetChannelAccess::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .set_channel_access(caller.principal, &asked)
        .await;
    told_access(commands, caller, done, access::CHANNEL_ACCESS_SET)
}

/// `access.remove_channel_access` (manage the channel).
pub(super) async fn remove_channel_access(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = access::RemoveChannelAccess::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .remove_channel_access(caller.principal, &asked)
        .await;
    told_access(commands, caller, done, access::CHANNEL_ACCESS_REMOVED)
}

/// `access.fetch_channel_access` (manage, or mute, in the channel).
pub(super) async fn fetch_channel_access(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = editor::FetchChannelAccess::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channel_access(caller.principal, &asked)
        .await
    {
        Ok(list) => ok(editor::CHANNEL_ACCESS_LIST_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `access.mute_member` (mute in the channel; the person below).
pub(super) async fn mute_member(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = editor::MuteMember::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .mute_member(caller.principal, &asked)
        .await;
    told_mute(commands, caller, done, editor::MEMBER_MUTED)
}

/// `access.unmute_member` (as `access.mute_member`).
pub(super) async fn unmute_member(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = editor::UnmuteMember::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .unmute_member(caller.principal, &asked)
        .await;
    told_mute(commands, caller, done, editor::MEMBER_UNMUTED)
}
