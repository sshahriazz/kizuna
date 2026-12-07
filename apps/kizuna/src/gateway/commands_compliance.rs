//! A person's requests about their data (slice 14.1): export my data and
//! the list of requests. The export's progress reaches their sessions as
//! `compliance.data_request_updated` from its job. Split from [`super`]
//! to keep it small.

use kizuna_contract_compliance::{self as compliance, Message as _};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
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
