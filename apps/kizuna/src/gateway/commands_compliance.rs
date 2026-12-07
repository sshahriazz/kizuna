//! A person's requests about their data (slice 14.1): export my data and
//! the list of requests. The export's progress reaches their sessions as
//! `compliance.data_request_updated` from its job. Split from [`super`]
//! to keep it small.
//!
//! Slice 14.2 adds deleting the account and undoing it: the answer goes
//! to the session that asked, and `compliance.data_request_updated` to
//! the person's other sessions (pushed last, after every read).

use kizuna_contract_compliance::{self as compliance, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// `compliance.request_data_export`: the export being prepared, or a new
/// one.
pub(super) async fn request_data_export(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if compliance::RequestDataExport::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands
        .workspaces
        .request_data_export(caller.principal)
        .await
    {
        Ok(request) => ok(compliance::DATA_REQUEST_TYPE, request.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `compliance.fetch_data_requests`: the person's requests, newest first.
pub(super) async fn fetch_data_requests(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if compliance::FetchDataRequests::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands
        .workspaces
        .fetch_data_requests(caller.principal)
        .await
    {
        Ok(requests) => ok(compliance::DATA_REQUESTS_TYPE, requests.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// The answer to an erasure command: its request to the caller, and to
/// their other sessions as `compliance.data_request_updated`.
fn answered(
    commands: &Commands,
    (principal, session): (uuid::Uuid, uuid::Uuid),
    request: &compliance::DataRequest,
) -> reply::Result {
    let payload = request.encode_to_vec();
    let push = Push::new(compliance::DATA_REQUEST_UPDATED, payload.clone());
    commands.sessions.push_to(principal, session, &push);
    ok(compliance::DATA_REQUEST_TYPE, payload)
}

/// `compliance.request_account_erasure` (14.2): the words typed, the
/// deletion scheduled (or the one already scheduled).
pub(super) async fn request_account_erasure(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = compliance::RequestAccountErasure::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .request_account_erasure(caller.principal, &asked.confirm)
        .await
    {
        Ok(request) => answered(commands, (caller.principal, caller.session), &request),
        Err(err) => refused(&err),
    }
}

/// `compliance.cancel_account_erasure` (14.2): the Undo.
pub(super) async fn cancel_account_erasure(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if compliance::CancelAccountErasure::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands
        .workspaces
        .cancel_account_erasure(caller.principal)
        .await
    {
        Ok(request) => answered(commands, (caller.principal, caller.session), &request),
        Err(err) => refused(&err),
    }
}
