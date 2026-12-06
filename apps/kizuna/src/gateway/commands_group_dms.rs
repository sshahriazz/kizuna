//! Group DMs (slice 9.2): adding people, naming the group and leaving it.
//! Everyone in the group afterwards hears `conversation.dm_updated` with
//! the group as they see it (the caller's other sessions too); a leaver's
//! other sessions hear `conversation.dm_left`. Split from [`super`] to
//! keep it small.

use kizuna_contract_conversation::group_dms::{
    AddToGroupDm, DM_LEFT, DM_UPDATED, DmLeft, DmUpdated, LeaveGroupDm, RenameGroupDm,
};
use kizuna_contract_conversation::{self as conversation, Dm, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};
use uuid::Uuid;

use super::{Commands, EMPTY_TYPE_URL, invalid, ok, refused, signed_in};
use crate::gateway::registry::{Caller, Push};
use crate::workspaces::{self, GroupChange};

/// Tells each of `told` their view of the group (not the caller's own
/// session); answers with `value`.
fn tell(commands: &Commands, caller: Caller, told: &[(Uuid, Dm)]) {
    for (person, dm) in told {
        let push = Push::new(
            DM_UPDATED,
            DmUpdated {
                dm: Some(dm.clone()),
            }
            .encode_to_vec(),
        );
        commands.sessions.push_to(*person, caller.session, &push);
    }
}

fn answer(
    commands: &Commands,
    caller: Caller,
    done: Result<GroupChange, workspaces::Error>,
) -> reply::Result {
    match done {
        Ok(change) => {
            tell(commands, caller, &change.told);
            ok(conversation::DM_TYPE, change.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.add_to_group_dm` (in the group): the group now.
pub(super) async fn add_to_group_dm(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = AddToGroupDm::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .add_to_group_dm(caller.principal, &asked)
        .await;
    answer(commands, caller, done)
}

/// `conversation.rename_group_dm` (in the group): the group now.
pub(super) async fn rename_group_dm(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = RenameGroupDm::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let done = commands
        .workspaces
        .rename_group_dm(caller.principal, &asked)
        .await;
    answer(commands, caller, done)
}

/// `conversation.leave_group_dm`: Empty; those left hear `dm_updated`, the
/// caller's other sessions `dm_left`.
pub(super) async fn leave_group_dm(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = LeaveGroupDm::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .leave_group_dm(caller.principal, &asked)
        .await
    {
        Ok(left) => {
            if left.left {
                tell(commands, caller, &left.told);
                let push = Push::new(
                    DM_LEFT,
                    DmLeft {
                        channel_id: asked.channel_id,
                    }
                    .encode_to_vec(),
                );
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            ok(EMPTY_TYPE_URL, Vec::new())
        }
        Err(err) => refused(&err),
    }
}
