use kizuna_contract_compliance as wire;

use super::*;

fn export(status: DataRequestStatus) -> DataRequest {
    DataRequest {
        id: Id::from_u128(0x0192_e0a0_c25c_7000_8000_0000_0000_0001),
        kind: DataRequestKind::Export,
        status,
        requested_at_ms: 1,
        due_at_ms: 2,
        grace_ends_at_ms: None,
        completed_at_ms: None,
        download_expires_at_ms: Some(100),
        size_bytes: 5,
    }
}

#[test]
fn only_the_words_confirm_an_erasure() {
    assert_eq!(check_confirm(limits::CONFIRM_WORDS), Ok(()));
    assert_eq!(check_confirm("  Delete My Account "), Ok(()));
    assert_eq!(check_confirm("delete it"), Err(limits::CONFIRM_FIRST));
    assert_eq!(check_confirm(""), Err(limits::CONFIRM_FIRST));
}

#[test]
fn a_ready_export_downloads_until_it_expires() {
    let ready = export(DataRequestStatus::Ready);
    assert!(ready.downloadable(99));
    assert!(!ready.downloadable(100), "expired at its time");
    assert!(!export(DataRequestStatus::Preparing).downloadable(1));
    assert!(export(DataRequestStatus::Preparing).in_progress());
    assert!(!ready.in_progress());
    let erasure = DataRequest {
        kind: DataRequestKind::Erasure,
        grace_ends_at_ms: Some(50),
        ..export(DataRequestStatus::Scheduled)
    };
    assert!(!erasure.downloadable(1));
    assert!(erasure.undoable(49));
    assert!(!erasure.undoable(50), "its grace is over");
    let undone = DataRequest {
        status: DataRequestStatus::Cancelled,
        ..erasure
    };
    assert!(!undone.undoable(1));
}

#[test]
fn the_export_has_its_endpoints_path_and_failures_their_meaning() {
    let id: DataRequestId = Id::from_u128(0x0192_e0a0_c25c_7000_8000_0000_0000_0001);
    assert_eq!(
        export_path(id),
        "/v1/compliance/exports/0192e0a0-c25c-7000-8000-000000000001"
    );
    assert!(export_path(id).starts_with(wire::EXPORT_PATH.trim_end_matches("{id}")));
    let cases = [
        (401, ExportFailure::SignedOut),
        (404, ExportFailure::NotAvailable),
        (503, ExportFailure::Unavailable),
        (500, ExportFailure::Unreachable),
        (302, ExportFailure::Unreachable),
    ];
    for (status, failure) in cases {
        assert_eq!(ExportFailure::from_status(status), failure, "{status}");
    }
    assert!(ExportFailure::NotAvailable.ask_again());
    assert!(!ExportFailure::Unavailable.ask_again());
    assert_eq!(
        ExportFailure::Unavailable.message(),
        wire::CANT_EXPORT_NOW,
        "the contract's words"
    );
}
