//! Edit and delete (slice 7.1): the commands, and revisions. Split from
//! [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::{self as messaging, Message as _, edits as e};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::workspaces;

/// `messaging.edit_message`: committed, answered `Edited`, then the
/// channel's subscribers who may see it (this connection included) hear
/// `messaging.message_edited`. The same words again are answered
/// unchanged and nobody hears.
pub(super) async fn edit_message(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::EditMessage::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .edit_message(caller.principal, &asked)
        .await
    {
        Ok((edited, changed)) => {
            if let Some(changed) = changed {
                channels::deliver_change(commands.here(), &changed).await;
            }
            ok(e::EDITED_TYPE, edited.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.delete_message`: committed, answered `Deleted`, then the
/// channel's subscribers who may see it hear `messaging.message_deleted`,
/// and those whose inbox or counts it changed are told. Deleting again is
/// answered unchanged and nobody hears.
pub(super) async fn delete_message(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::DeleteMessage::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .delete_message(caller.principal, &asked)
        .await
    {
        Ok((deleted, changed)) => {
            if let Some(changed) = changed {
                channels::deliver_change(commands.here(), &changed).await;
            }
            ok(e::DELETED_TYPE, deleted.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_revisions` (see): a message's earlier words.
pub(super) async fn fetch_revisions(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchRevisions::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_revisions(caller.principal, &asked)
        .await
    {
        Ok(revisions) => ok(e::REVISIONS_TYPE, revisions.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
