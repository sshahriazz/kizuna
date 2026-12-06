//! Direct messages (slice 9.1): opening one, and the list. Split from
//! [`super`] to keep it small.

use kizuna_contract_conversation::{self as conv, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// `conversation.open_dm`: the DM with one person, made if there is none.
pub(super) async fn open_dm(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conv::OpenDm::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands.workspaces.open_dm(caller.principal, &asked).await {
        Ok(dm) => ok(conv::DM_TYPE, dm.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_dms`: a page of the caller's DMs.
pub(super) async fn fetch_dms(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conv::FetchDms::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_dms(caller.principal, &asked)
        .await
    {
        Ok(dms) => ok(conv::DMS_TYPE, dms.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
