//! Read state (slice 8.3): marking read, every conversation's position and
//! mention count, and mute; and the inbox (13.1). A mark, a mute change or
//! an inbox read change is told to the person's other sessions, so read on
//! A clears the badge on B. Split from [`super`] to keep it small.

use std::sync::Arc;

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_readstate::{self as readstate, Message as _};

use super::super::registry::{Caller, Push};
use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// Tells `caller`'s other sessions (devices); the one that asked has the
/// reply.
fn tell_others(commands: &Commands, caller: Caller, kind: &'static str, payload: Vec<u8>) {
    let push = Push {
        at: None,
        kind,
        payload: Arc::from(payload),
    };
    commands
        .sessions
        .push_to(caller.principal, caller.session, &push);
}

/// `readstate.mark_read`: positions move forward; the other sessions hear.
pub(super) async fn mark_read(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = readstate::MarkRead::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .mark_read(caller.principal, &asked)
        .await
    {
        Ok(moved) => {
            let bytes = moved.encode_to_vec();
            if !moved.states.is_empty() {
                tell_others(
                    commands,
                    caller,
                    readstate::READ_STATE_UPDATED,
                    bytes.clone(),
                );
            }
            ok(readstate::READ_STATES_TYPE, bytes)
        }
        Err(err) => refused(&err),
    }
}

/// `readstate.fetch_read_states`: every conversation seen.
pub(super) async fn fetch_read_states(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = readstate::FetchReadStates::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_read_states(caller.principal, &asked)
        .await
    {
        Ok(states) => ok(readstate::READ_STATES_TYPE, states.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `readstate.set_notification_prefs`: mute or unmute; the other sessions
/// hear the mutes in force.
pub(super) async fn set_notification_prefs(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = readstate::SetNotificationPrefs::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let set = match commands
        .workspaces
        .set_notification_prefs(caller.principal, &asked)
        .await
    {
        Ok(set) => set,
        Err(err) => return refused(&err),
    };
    // Presence follows a schedule kept (13.3), worked out by its timer.
    if asked.dnd_schedule.is_some() {
        commands.presence.schedule_changed(caller.principal);
    }
    if let Ok(now) = commands
        .workspaces
        .fetch_notification_prefs(caller.principal)
        .await
    {
        tell_others(
            commands,
            caller,
            readstate::NOTIFICATION_PREFS_UPDATED,
            now.encode_to_vec(),
        );
    }
    ok(readstate::NOTIFICATION_PREFS_TYPE, set.encode_to_vec())
}

/// `readstate.fetch_notification_prefs`: the mutes in force.
pub(super) async fn fetch_notification_prefs(
    _command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .fetch_notification_prefs(caller.principal)
        .await
    {
        Ok(prefs) => ok(readstate::NOTIFICATION_PREFS_TYPE, prefs.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `readstate.fetch_notifications` (13.1): a page of the inbox, with the
/// unread counts per tab.
pub(super) async fn fetch_notifications(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = readstate::FetchNotifications::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_notifications(caller.principal, &asked)
        .await
    {
        Ok(page) => ok(readstate::NOTIFICATIONS_TYPE, page.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `readstate.set_notifications_read` (13.1): some, all or one
/// conversation's notifications read or unread; the other sessions hear.
pub(super) async fn set_notifications_read(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = readstate::SetNotificationsRead::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .set_notifications_read(caller.principal, &asked)
        .await
    {
        Ok(updated) => {
            let bytes = updated.encode_to_vec();
            tell_others(
                commands,
                caller,
                readstate::NOTIFICATION_UPDATED,
                bytes.clone(),
            );
            ok(readstate::NOTIFICATIONS_UPDATED_TYPE, bytes)
        }
        Err(err) => refused(&err),
    }
}
