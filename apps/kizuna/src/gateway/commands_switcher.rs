//! The quick switcher (slice 12.1): `conversation.search_channels`, the
//! channels matching what the person types. Nothing is told to anyone.
//! Split from [`super`] to keep it small.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::search::{CHANNEL_MATCHES_TYPE, SearchChannels};
use kizuna_contract_envelope::{Command, v1::reply};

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
