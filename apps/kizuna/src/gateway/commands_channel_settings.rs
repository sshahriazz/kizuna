//! A channel's details (slice 5.4) and settings (5.3): renaming, its
//! topic, moving it, archiving it. Those who can see it hear what changed, on every
//! connection but the caller's own (which has the reply). Split from
//! [`super`] to keep it small.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::details;
use kizuna_contract_conversation::settings as contract;
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, key_of, ok, refused, replayed, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `conversation.update_channel`: each member who can see it hears
/// `conversation.channel_updated` as they may see it.
pub(super) async fn update_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::UpdateChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .update_channel(caller.principal, &asked)
        .await
    {
        Ok(change) => {
            for (event, who) in &change.told {
                commands.sessions.push_to_each(
                    who,
                    caller.session,
                    &Push::new(contract::CHANNEL_UPDATED, event.encode_to_vec()),
                );
            }
            ok(contract::CHANNEL_UPDATED_TYPE, change.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.archive_channel`: those who could see it hear
/// `conversation.channel_archived`. Once per idempotency key.
pub(super) async fn archive_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = contract::ArchiveChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .archive_channel_once(caller.principal, &asked, key)
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            let payload = done.value.encode_to_vec();
            commands.sessions.push_to_each(
                &done.audience,
                caller.session,
                &Push::new(contract::CHANNEL_ARCHIVED, payload.clone()),
            );
            ok(contract::CHANNEL_ARCHIVED_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_channel_details`: a channel the caller can see.
pub(super) async fn fetch_channel_details(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = details::FetchChannelDetails::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channel_details(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(details::CHANNEL_DETAILS_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
