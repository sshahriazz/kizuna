//! Contract for data-subject requests (slice 14.1; docs/02 §9.52): the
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
    DataRequest, DataRequestKind, DataRequestStatus, DataRequests, FetchDataRequests,
    RequestDataExport,
};
pub use prost::Message;

/// `Command.type`: [`RequestDataExport`] → [`DataRequest`] (idempotent:
/// the one being prepared, if any).
pub const REQUEST_DATA_EXPORT: &str = "compliance.request_data_export";
/// `Command.type`: [`FetchDataRequests`] → [`DataRequests`].
pub const FETCH_DATA_REQUESTS: &str = "compliance.fetch_data_requests";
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
}
