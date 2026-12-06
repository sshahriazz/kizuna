//! Drafts (slice 6.4): saved, listed and read, and relayed to the
//! person's other devices. Split from [`super`] to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_messaging::{self as messaging, Message as _, drafts as d};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `messaging.update_draft`: committed, answered `DraftSaved`, then the
/// person's other sessions hear `messaging.draft_updated` (this one
/// doesn't: it wrote it). Clearing an empty draft is answered and nobody
/// hears.
pub(super) async fn update_draft(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::UpdateDraft::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .update_draft(caller.principal, &asked)
        .await
    {
        Ok((saved, changed)) => {
            if let Some(changed) = changed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(d::DRAFT_UPDATED, changed.encode_to_vec()),
                );
            }
            ok(d::DRAFT_SAVED_TYPE, saved.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_drafts`: your drafts' heads.
pub(super) async fn fetch_drafts(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if messaging::FetchDrafts::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands.workspaces.fetch_drafts(caller.principal).await {
        Ok(drafts) => ok(d::DRAFTS_TYPE, drafts.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `messaging.fetch_draft`: one draft's updates after a number.
pub(super) async fn fetch_draft(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchDraft::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_draft(caller.principal, &asked)
        .await
    {
        Ok(draft) => ok(d::DRAFT_TYPE, draft.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
