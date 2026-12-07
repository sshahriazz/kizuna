//! Search: the quick switcher's `conversation.search_channels` (slice
//! 12.1), the channels matching what the person types; and
//! `messaging.search_messages` (12.2). Nothing is told to anyone. Split
//! from [`super`] to keep it small.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::search::{CHANNEL_MATCHES_TYPE, SearchChannels};
use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::search::{MESSAGE_MATCHES_TYPE, SearchMessages};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// `conversation.search_channels`: the channels the caller can see that
/// match, best first.
pub(super) async fn search_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = SearchChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .search_channels(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(CHANNEL_MATCHES_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `messaging.search_messages`: the messages the caller can read that
/// match, best first.
pub(super) async fn search_messages(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = SearchMessages::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .search_messages(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(MESSAGE_MATCHES_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
