//! Contract for data-subject requests (slices 14.1–14.2; docs/02 §9.52,
//! §9.53): the
//! protobuf payloads of the compliance commands, the export's download
//! endpoint and the limits, from
//! `proto/kizuna/compliance/v1/compliance.proto` (the op tables are
//! there).

/// Generated from `proto/kizuna/compliance/v1/compliance.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.compliance.v1.rs"));
}

pub use generated::{
    CancelAccountErasure, DataRequest, DataRequestKind, DataRequestStatus, DataRequests,
    FetchDataRequests, RequestAccountErasure, RequestDataExport,
};
pub use prost::Message;

/// `Command.type`: [`RequestDataExport`] → [`DataRequest`] (idempotent:
/// the one being prepared, if any).
pub const REQUEST_DATA_EXPORT: &str = "compliance.request_data_export";
/// `Command.type`: [`FetchDataRequests`] → [`DataRequests`].
pub const FETCH_DATA_REQUESTS: &str = "compliance.fetch_data_requests";
/// `Command.type` (14.2): [`RequestAccountErasure`] → [`DataRequest`]
/// (`SCHEDULED`; idempotent: the one scheduled, if any).
pub const REQUEST_ACCOUNT_ERASURE: &str = "compliance.request_account_erasure";
/// `Command.type` (14.2): [`CancelAccountErasure`] → [`DataRequest`]
/// (`CANCELLED`; idempotent).
pub const CANCEL_ACCOUNT_ERASURE: &str = "compliance.cancel_account_erasure";
/// Event: [`DataRequest`], to the person's sessions, when one changes
/// (an export ready or failed).
pub const DATA_REQUEST_UPDATED: &str = "compliance.data_request_updated";
/// [`DataRequest`] as the reply's `Any`.
pub const DATA_REQUEST_TYPE: &str = "type.googleapis.com/kizuna.compliance.v1.DataRequest";
/// [`DataRequests`] as the reply's `Any`.
pub const DATA_REQUESTS_TYPE: &str = "type.googleapis.com/kizuna.compliance.v1.DataRequests";

/// `GET`: a ready export's archive (`{id}`: the request, hex with
/// dashes), with `Authorization: Bearer` and the session token of the
/// person who asked for it.
pub const EXPORT_PATH: &str = "/v1/compliance/exports/{id}";
/// The archive's type.
pub const EXPORT_CONTENT_TYPE: &str = "application/zip";
/// How long a ready export can be downloaded, in days.
pub const EXPORT_DAYS: i64 = 7;
/// The latest a request is done by, in days (the legal month).
pub const DUE_DAYS: i64 = 30;
/// The most requests [`DataRequests`] lists (newest first).
pub const REQUESTS_MAX: u32 = 20;

/// What the person types to confirm deleting their account (compared
/// without case or surrounding spaces).
pub const CONFIRM_WORDS: &str = "delete my account";
/// Days between asking to delete the account and its erasure, in which
/// it can be undone.
pub const GRACE_DAYS: i64 = 30;

/// Whether `typed` confirms an erasure.
#[must_use]
pub fn confirms(typed: &str) -> bool {
    typed.trim().eq_ignore_ascii_case(CONFIRM_WORDS)
}

/// The confirmation wasn't typed.
pub const CONFIRM_FIRST: &str = "Type \u{201c}delete my account\u{201d} to confirm.";
/// No deletion is scheduled to undo.
pub const NOTHING_TO_UNDO: &str = "There's no account deletion to undo.";
/// The grace period is over: it can't be undone now.
pub const TOO_LATE_TO_UNDO: &str = "Your account is already being deleted.";
/// The start of the answer when the person owns workspaces others are
/// in (owner decision 2026-12-08): the erasure is refused until they hand
/// each over (`directory.transfer_ownership`); [`owner_first`] names them.
/// Workspaces they are alone in are deleted with the account.
pub const OWNER_FIRST: &str = "Workspaces you own need a new owner first:";

/// The answer naming the workspaces to hand over, `names` in order:
/// "Workspaces you own need a new owner first: Studio, Club."
#[must_use]
pub fn owner_first(names: &[&str]) -> String {
    format!("{OWNER_FIRST} {}.", names.join(", "))
}

/// The erasure can't be scheduled or undone now (a module is down).
pub const CANT_ERASE_NOW: &str =
    "Your account deletion can't be changed right now. Try again in a few minutes.";

/// The export can't be asked for or prepared now (a module or storage is
/// down).
pub const CANT_EXPORT_NOW: &str =
    "Your data can't be exported right now. Try again in a few minutes.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_round_trips() {
        let r = DataRequest {
            id: vec![1; 16],
            kind: DataRequestKind::Export.into(),
            status: DataRequestStatus::Ready.into(),
            requested_at_ms: 1,
            due_at_ms: 2,
            completed_at_ms: 3,
            download_expires_at_ms: 4,
            size_bytes: 5,
            ..DataRequest::default()
        };
        let all = DataRequests {
            requests: vec![r.clone()],
        };
        let back = DataRequests::decode(all.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back.requests, vec![r]);
        assert!(EXPORT_PATH.contains("{id}"));
    }

    #[test]
    fn only_the_words_confirm_an_erasure() {
        assert!(confirms("delete my account"));
        assert!(confirms("  Delete My Account "));
        assert!(!confirms("delete my acount"));
        assert!(!confirms(""));
        assert!(CONFIRM_FIRST.contains(CONFIRM_WORDS));
        let asked = RequestAccountErasure {
            confirm: CONFIRM_WORDS.into(),
        };
        let back = RequestAccountErasure::decode(asked.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back, asked);
    }

    #[test]
    fn the_refusal_names_the_workspaces() {
        let said = owner_first(&["Studio", "Club"]);
        assert_eq!(
            said,
            "Workspaces you own need a new owner first: Studio, Club."
        );
        assert!(said.starts_with(OWNER_FIRST));
    }
}
