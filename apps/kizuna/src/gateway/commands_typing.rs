//! Typing (slice 8.2): `messaging.start_typing` answered at once, and
//! passed on (at most once per throttle window) to the channel's
//! subscribers here who can see it. Split from [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::Message as _;
use kizuna_contract_messaging::typing::{StartTyping, TYPING_STARTED};

use super::{Commands, EMPTY_TYPE_URL, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `messaging.start_typing` (post): Empty; listeners hear
/// `messaging.typing_started`.
pub(super) async fn start_typing(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = StartTyping::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .start_typing(caller.principal, &asked)
        .await
    {
        Ok(Some(typing)) => {
            let subscribers = commands.sessions.subscribers(typing.channel);
            let listeners = commands
                .workspaces
                .typing_listeners(&typing, subscribers)
                .await;
            commands.sessions.publish_to_subscribed(
                typing.channel,
                &listeners,
                &Push::new(TYPING_STARTED, typing.event.encode_to_vec()),
            );
            ok(EMPTY_TYPE_URL, Vec::new())
        }
        Ok(None) => ok(EMPTY_TYPE_URL, Vec::new()),
        Err(err) => refused(&err),
    }
}
