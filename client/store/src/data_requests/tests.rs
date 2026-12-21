use kizuna_client_core::backend::compliance::{DataRequestKind, DataRequestStatus};
use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;
use crate::test_id as id;

fn export(name: &str, at: i64, status: DataRequestStatus) -> DataRequest {
    DataRequest {
        id: id(name),
        kind: DataRequestKind::Export,
        status,
        requested_at_ms: at,
        due_at_ms: at + 1,
        grace_ends_at_ms: None,
        completed_at_ms: None,
        download_expires_at_ms: None,
        size_bytes: 0,
    }
}

fn one(r: DataRequest) -> Result<Reply, BackendError> {
    Ok(Reply::Compliance(ComplianceReply::Request(r)))
}

fn all(rs: Vec<DataRequest>) -> Result<Reply, BackendError> {
    Ok(Reply::Compliance(ComplianceReply::Requests(rs)))
}

fn ids(d: &DataRequests) -> Vec<DataRequestId> {
    d.requests().iter().map(|r| r.id).collect()
}

#[test]
fn requests_are_listed_newest_first_and_replaced_in_place() {
    let mut d = DataRequests::default();
    assert!(!d.wanted());
    assert!(d.asked(1));
    assert!(d.wanted() && d.fetching());
    let older = export("old", 10, DataRequestStatus::Expired);
    let newer = export("new", 20, DataRequestStatus::Preparing);
    assert!(d.replied(1, &all(vec![older.clone(), newer.clone()])));
    assert_eq!(ids(&d), [id("new"), id("old")]);
    assert!(d.loaded() && !d.fetching());

    // A list that isn't the fetch's answer is ignored.
    assert!(!d.replied(2, &all(Vec::new())));
    // A request's answer is put in its place, or added.
    let erasure = DataRequest {
        kind: DataRequestKind::Erasure,
        status: DataRequestStatus::Scheduled,
        ..export("erase", 30, DataRequestStatus::Scheduled)
    };
    assert!(d.replied(3, &one(erasure.clone())));
    assert_eq!(ids(&d), [id("erase"), id("new"), id("old")]);
    let ready = DataRequest {
        status: DataRequestStatus::Ready,
        size_bytes: 22,
        ..newer
    };
    let pushed = Push::Compliance(CompliancePush::DataRequestUpdated(ready.clone()));
    assert!(d.pushed(&pushed));
    assert!(!d.pushed(&pushed), "the same again");
    assert_eq!(d.get(id("new")), Some(&ready));
    assert_eq!(d.requests().len(), 3);

    // A failed fetch keeps them and says why.
    d.asked(4);
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    assert!(d.replied(4, &down));
    assert_eq!(d.error(), Some("down"));
    assert_eq!(d.requests().len(), 3);
    // A refused request is the engine's to show, not the list's.
    assert!(!d.replied(5, &down));
}

#[test]
fn downloads_run_one_at_a_time_and_stop_when_forgotten() {
    let mut d = DataRequests::default();
    let (a, b) = (id("a"), id("b"));
    assert!(d.download_started(a));
    assert!(!d.download_started(a), "under way");
    assert_eq!(
        d.download(a),
        Some(ExportDownload::Downloading { received: 0 })
    );
    // How far it got: only news counts.
    assert!(d.download_progress(a, 10));
    assert!(!d.download_progress(a, 10), "the same");
    assert!(!d.download_progress(a, 4), "never back");
    assert_eq!(
        d.download(a),
        Some(ExportDownload::Downloading { received: 10 })
    );
    assert!(!d.download_progress(b, 3), "not under way");
    assert!(d.download_finished(a, Ok(22)));
    assert!(!d.download_progress(a, 30), "ended");
    assert!(!d.download_finished(a, Ok(22)), "ended once");
    assert_eq!(d.download(a), Some(ExportDownload::Saved { bytes: 22 }));
    assert!(d.download_started(a), "again");
    assert!(d.download_finished(a, Err(ExportFailure::NotAvailable)));
    assert_eq!(
        d.download(a),
        Some(ExportDownload::Failed(ExportFailure::NotAvailable))
    );
    assert!(d.download_started(b));
    assert_eq!(d.clear(), (true, vec![b]));
    assert_eq!(d, DataRequests::default());
    assert_eq!(d.clear(), (false, Vec::new()));
}
