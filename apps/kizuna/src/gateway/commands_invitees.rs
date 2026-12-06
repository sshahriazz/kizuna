//! Invite by username (slice 4.7): finding people on the server, personal
//! invites to them, and your own invites. Split from [`super`] to keep it
//! small.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_identity::people;
use uuid::Uuid;

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `identity.search_people`: people on the server by @username or name.
pub(super) async fn search_people(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = people::SearchPeople::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .search_people(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(people::PEOPLE_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.invite_members`: personal invites; each invitee's sessions
/// hear `directory.invite_received`.
pub(super) async fn invite_members(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::InviteMembers::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .invite_members(caller.principal, &asked)
        .await
    {
        Ok(invited) => {
            for (invitee, invite) in &invited.told {
                let push = Push::new(directory::INVITE_RECEIVED, invite.encode_to_vec());
                commands.sessions.push_to(*invitee, Uuid::nil(), &push);
            }
            ok(directory::INVITES_SENT_TYPE, invited.sent.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.fetch_my_invites`: the invites to you that still work.
pub(super) async fn fetch_my_invites(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if directory::FetchMyInvites::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands.workspaces.my_invites(caller.principal).await {
        Ok(mine) => ok(directory::MY_INVITES_TYPE, mine.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.decline_invite`: turns one down; the answer is what's left.
pub(super) async fn decline_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::DeclineInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .decline_invite(caller.principal, &asked.code)
        .await
    {
        Ok(mine) => ok(directory::MY_INVITES_TYPE, mine.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
