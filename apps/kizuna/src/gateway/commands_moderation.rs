//! Moderation (slice 10.4): bans, timeouts, automod's rules and the held
//! messages. Split from [`super`] to keep it small.
//!
//! - A ban: the banned person's sessions hear `directory.member_left`
//!   (departure banned) and drop the workspace, and presence watches they
//!   no longer share a workspace for end; the messages it deleted
//!   reach their channels as `messaging.message_deleted`; the caller's
//!   other sessions hear `access.member_banned`.
//! - A timeout (or its end) reaches the person and the caller's other
//!   sessions.
//! - Whoever's permissions changed hears `access.permissions_changed`.
//! - A held message reviewed reaches its author and the caller's other
//!   sessions; approved, it reaches its channel as any message does.

use kizuna_contract_access::{Message as _, moderation as m};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::held as h;

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, Sanctioned};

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

/// `access.ban_member` (ban_members; the person below).
pub(super) async fn ban_member(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::BanMember>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .ban_member(caller.principal, &asked)
        .await
    {
        Ok(banned) => {
            let payload = banned.ban.encode_to_vec();
            if banned.affected.is_some() {
                if let (Some(left), Ok(person)) = (
                    &banned.left,
                    uuid::Uuid::from_slice(&banned.ban.principal_id),
                ) {
                    let push = Push::new(directory::MEMBER_LEFT, left.encode_to_vec());
                    commands.sessions.push_to(person, uuid::Uuid::nil(), &push);
                    super::presence::recheck_presence(commands, person);
                }
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(m::MEMBER_BANNED, payload.clone()),
                );
                for changed in &banned.deleted {
                    channels::deliver_change(commands.here(), changed).await;
                }
            }
            super::permissions::permissions_changed(commands, banned.affected);
            ok(m::BAN_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// Answers a sanction; if it changed anything, `event` to `person` (if
/// any) and the caller's other sessions, and the permissions hint.
fn told<T: prost::Message>(
    commands: &Commands,
    caller: Caller,
    done: Result<Sanctioned<T>, workspaces::Error>,
    (event, type_url): (&'static str, &'static str),
    person: Option<&[u8]>,
) -> reply::Result {
    match done {
        Ok(done) => {
            let payload = done.value.encode_to_vec();
            if done.changed {
                let push = Push::new(event, payload.clone());
                if let Some(Ok(person)) = person.map(uuid::Uuid::from_slice) {
                    commands.sessions.push_to(person, uuid::Uuid::nil(), &push);
                }
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            super::permissions::permissions_changed(commands, done.affected);
            ok(type_url, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `access.unban_member` (ban_members).
pub(super) async fn unban_member(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::UnbanMember>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let done = commands
        .workspaces
        .unban_member(caller.principal, &asked)
        .await;
    told(
        commands,
        caller,
        done,
        (m::MEMBER_UNBANNED, m::BAN_TYPE),
        None,
    )
}

/// `access.timeout_member` (timeout_members; the person below).
pub(super) async fn timeout_member(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::TimeoutMember>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let done = commands
        .workspaces
        .timeout_member(caller.principal, &asked)
        .await;
    let event = (m::MEMBER_TIMED_OUT, m::TIMEOUT_TYPE);
    told(commands, caller, done, event, Some(&asked.principal_id))
}

/// `access.end_timeout` (as a timeout).
pub(super) async fn end_timeout(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::EndTimeout>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let done = commands
        .workspaces
        .end_timeout(caller.principal, &asked)
        .await;
    let event = (m::TIMEOUT_ENDED, m::TIMEOUT_TYPE);
    told(commands, caller, done, event, Some(&asked.principal_id))
}

/// `access.fetch_bans` (ban_members).
pub(super) async fn fetch_bans(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::FetchBans>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .fetch_bans(caller.principal, &asked)
        .await
    {
        Ok(bans) => ok(m::BANS_TYPE, bans.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `access.fetch_automod_rules` (manage_workspace or manage_messages).
pub(super) async fn fetch_automod_rules(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::FetchAutomodRules>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .fetch_automod_rules(caller.principal, &asked)
        .await
    {
        Ok(rules) => ok(m::AUTOMOD_RULES_TYPE, rules.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `access.update_automod` (manage_workspace): changed, the caller's
/// other sessions hear `access.automod_updated`.
pub(super) async fn update_automod(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<m::UpdateAutomod>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .update_automod(caller.principal, &asked)
        .await
    {
        Ok((rules, changed)) => {
            let payload = rules.encode_to_vec();
            if changed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(m::AUTOMOD_UPDATED, payload.clone()),
                );
            }
            ok(m::AUTOMOD_RULES_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_held_messages` (manage_messages).
pub(super) async fn fetch_held_messages(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<h::FetchHeldMessages>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .fetch_held_messages(caller.principal, &asked)
        .await
    {
        Ok(held) => ok(h::HELD_MESSAGES_TYPE, held.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `messaging.review_held_message` (manage_messages in its channel).
pub(super) async fn review_held_message(command: &Command, commands: &Commands) -> reply::Result {
    let (caller, asked) = match asked::<h::ReviewHeldMessage>(command, commands) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .review_held_message(caller.principal, &asked)
        .await
    {
        Ok(reviewed) => {
            let payload = reviewed.held.encode_to_vec();
            let push = Push::new(h::HELD_MESSAGE_UPDATED, payload.clone());
            commands
                .sessions
                .push_to(reviewed.author, uuid::Uuid::nil(), &push);
            commands
                .sessions
                .push_to(caller.principal, caller.session, &push);
            if let Some(posted) = &reviewed.posted {
                channels::deliver(commands.here(), posted).await;
            }
            ok(h::HELD_MESSAGE_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}
