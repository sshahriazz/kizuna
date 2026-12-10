//! Data-subject requests in and out of the wire (C25): each command as the
//! gateway takes it, a request and the list back as the app keeps them,
//! and a request pushed.

use kizuna_client_core::backend::compliance::{DataRequestKind, DataRequestStatus};
use kizuna_client_core::backend::{
    BackendError, ComplianceCommand, CompliancePush, ComplianceReply,
};
use kizuna_contract_compliance as compliance;
use kizuna_contract_envelope::Message as _;

use super::*;

const READY: [u8; 16] = [0xe1; 16];
const ERASURE: [u8; 16] = [0xe2; 16];

fn ready() -> compliance::DataRequest {
    compliance::DataRequest {
        id: READY.to_vec(),
        kind: compliance::DataRequestKind::Export.into(),
        status: compliance::DataRequestStatus::Ready.into(),
        requested_at_ms: 1,
        due_at_ms: 2,
        completed_at_ms: 3,
        download_expires_at_ms: 4,
        size_bytes: 5,
        ..compliance::DataRequest::default()
    }
}

fn scheduled() -> compliance::DataRequest {
    compliance::DataRequest {
        id: ERASURE.to_vec(),
        kind: compliance::DataRequestKind::Erasure.into(),
        status: compliance::DataRequestStatus::Scheduled.into(),
        requested_at_ms: 10,
        due_at_ms: 20,
        grace_ends_at_ms: 20,
        ..compliance::DataRequest::default()
    }
}

#[test]
fn commands_go_as_the_gateway_takes_them() {
    let erase = Command::Compliance(ComplianceCommand::RequestAccountErasure {
        confirm: "delete my account".into(),
    });
    let got: compliance::RequestAccountErasure = sent(&erase, compliance::REQUEST_ACCOUNT_ERASURE);
    assert_eq!(got.confirm, "delete my account");
    let bare = [
        (
            ComplianceCommand::RequestDataExport,
            compliance::REQUEST_DATA_EXPORT,
        ),
        (
            ComplianceCommand::FetchDataRequests,
            compliance::FETCH_DATA_REQUESTS,
        ),
        (
            ComplianceCommand::CancelAccountErasure,
            compliance::CANCEL_ACCOUNT_ERASURE,
        ),
    ];
    for (command, r#type) in bare {
        let request = super::super::request(&Command::Compliance(command));
        assert_eq!((request.r#type, request.payload.len()), (r#type, 0));
    }
}

#[test]
fn a_request_and_the_list_come_back() {
    let export = Command::Compliance(ComplianceCommand::RequestDataExport);
    let got = result(&export, yes(compliance::DATA_REQUEST_TYPE, &ready()));
    let Ok(Reply::Compliance(ComplianceReply::Request(r))) = got else {
        panic!("a request, got {got:?}")
    };
    assert_eq!(
        (r.id, r.kind, r.status),
        (
            id(&READY),
            DataRequestKind::Export,
            DataRequestStatus::Ready
        )
    );
    assert_eq!(
        (r.completed_at_ms, r.download_expires_at_ms, r.size_bytes),
        (Some(3), Some(4), 5)
    );
    assert_eq!(r.grace_ends_at_ms, None, "0 is none");

    let fetch = Command::Compliance(ComplianceCommand::FetchDataRequests);
    let newer = compliance::DataRequest {
        id: [0xe3; 16].to_vec(),
        kind: 9,
        ..ready()
    };
    let all = compliance::DataRequests {
        requests: vec![scheduled(), newer, ready()],
    };
    let got = result(&fetch, yes(compliance::DATA_REQUESTS_TYPE, &all));
    let Ok(Reply::Compliance(ComplianceReply::Requests(list))) = got else {
        panic!("the list, got {got:?}")
    };
    let ids: Vec<_> = list.iter().map(|r| r.id).collect();
    assert_eq!(ids, [id(&ERASURE), id(&READY)], "a newer kind left out");
    assert_eq!(list.first().map(|r| r.grace_ends_at_ms), Some(Some(20)));
}

#[test]
fn a_wrong_or_unknown_answer_is_not_understood() {
    let cancel = Command::Compliance(ComplianceCommand::CancelAccountErasure);
    let unknown = compliance::DataRequest {
        status: 42,
        ..scheduled()
    };
    assert_eq!(
        result(&cancel, yes(compliance::DATA_REQUEST_TYPE, &unknown)),
        Err(BackendError::NotUnderstood)
    );
    assert_eq!(
        result(&cancel, yes(compliance::DATA_REQUESTS_TYPE, &ready())),
        Err(BackendError::NotUnderstood),
        "another type"
    );
    let nil = compliance::DataRequest {
        id: vec![0; 16],
        ..scheduled()
    };
    assert_eq!(
        result(&cancel, yes(compliance::DATA_REQUEST_TYPE, &nil)),
        Err(BackendError::NotUnderstood)
    );
}

#[test]
fn a_changed_request_is_pushed() {
    let got = pushed(compliance::DATA_REQUEST_UPDATED, &ready().encode_to_vec());
    let Some(Push::Compliance(CompliancePush::DataRequestUpdated(r))) = got else {
        panic!("a request, got {got:?}")
    };
    assert_eq!((r.id, r.status), (id(&READY), DataRequestStatus::Ready));
    let unknown = compliance::DataRequest { kind: 0, ..ready() };
    assert_eq!(
        pushed(compliance::DATA_REQUEST_UPDATED, &unknown.encode_to_vec()),
        None
    );
    assert_eq!(pushed(compliance::DATA_REQUEST_UPDATED, &[0xff]), None);
    assert_eq!(pushed("compliance.consent_updated", &[]), None, "not yet");
}
