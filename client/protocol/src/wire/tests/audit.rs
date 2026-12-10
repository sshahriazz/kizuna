//! The audit log in and out of the wire (C25): one's own activity and a
//! workspace's log asked for with their filters and cursor, a page back
//! with its entries, and an entry pushed.

use kizuna_client_core::backend::audit::{
    AuditChange, AuditCursor, AuditQuery, AuditSource, AuditTarget, SecurityKind,
    WorkspaceLogFilter,
};
use kizuna_client_core::backend::{
    AuditCommand, AuditReply, BackendError, CompliancePush, IdError,
};
use kizuna_contract_audit as audit;
use kizuna_contract_envelope::Message as _;

use super::*;

const ENTRY: [u8; 16] = [0xae; 16];
const TEAM: [u8; 16] = [0x7e; 16];
const ADA: [u8; 16] = [0xad; 16];
const CHANNEL: [u8; 16] = [0xc1; 16];

fn fetch(query: AuditQuery) -> Command {
    Command::Audit(AuditCommand::FetchAuditEvents(query))
}

fn renamed() -> audit::AuditEvent {
    audit::AuditEvent {
        id: ENTRY.to_vec(),
        occurred_at_ms: 1_700,
        action: audit::CHANNEL_UPDATED.into(),
        source: audit::Source::Kizuna.into(),
        count: 1,
        actor_id: ADA.to_vec(),
        target_kind: "channel".into(),
        target_id: CHANNEL.to_vec(),
        target_label: "banter".into(),
        changes: vec![audit::Change {
            field: "name".into(),
            before: "random".into(),
            after: "banter".into(),
        }],
        chain_verified: true,
        ..audit::AuditEvent::default()
    }
}

#[test]
fn ones_own_activity_goes_with_its_kinds_and_cursor() {
    let first = AuditQuery::mine(vec![SecurityKind::NewDevice, SecurityKind::DataRequest]);
    let got: audit::FetchAuditEvents = sent(&fetch(first.clone()), audit::FETCH_AUDIT_EVENTS);
    assert_eq!(
        got.kinds,
        [
            i32::from(audit::SecurityKind::NewDevice),
            i32::from(audit::SecurityKind::DataRequest)
        ]
    );
    assert_eq!((got.before_ms, got.before_id.len(), got.limit), (0, 0, 0));
    assert!(got.workspace_id.is_empty() && got.actions.is_empty());
    let next = AuditQuery {
        before: Some(AuditCursor {
            occurred_at_ms: 1_700,
            id: id(&ENTRY),
        }),
        limit: 20,
        ..first
    };
    let got: audit::FetchAuditEvents = sent(&fetch(next), audit::FETCH_AUDIT_EVENTS);
    assert_eq!(
        (got.before_ms, got.before_id, got.limit),
        (1_700, ENTRY.to_vec(), 20)
    );
}

#[test]
fn a_workspaces_log_goes_with_its_filters() {
    let filter = WorkspaceLogFilter {
        workspace: id(&TEAM),
        actor: Some(id(&ADA)),
        actions: vec![audit::CHANNEL_UPDATED.into()],
        since_ms: Some(10),
        until_ms: Some(20),
    };
    let got: audit::FetchAuditEvents = sent(
        &fetch(AuditQuery::workspace(filter)),
        audit::FETCH_AUDIT_EVENTS,
    );
    assert_eq!(
        (got.workspace_id, got.actor_id, got.actions),
        (
            TEAM.to_vec(),
            ADA.to_vec(),
            vec![audit::CHANNEL_UPDATED.to_owned()]
        )
    );
    assert_eq!((got.since_ms, got.until_ms), (10, 20));
    assert!(got.kinds.is_empty());
    let whole: audit::FetchAuditEvents = sent(
        &fetch(AuditQuery::workspace(WorkspaceLogFilter::all(id(&TEAM)))),
        audit::FETCH_AUDIT_EVENTS,
    );
    assert_eq!(
        (whole.actor_id.len(), whole.since_ms, whole.until_ms),
        (0, 0, 0)
    );
}

#[test]
fn a_page_comes_back_with_its_entries() {
    let signed_in = audit::AuditEvent {
        id: [0xaf; 16].to_vec(),
        occurred_at_ms: 1_600,
        action: audit::SIGNED_IN_NEW_DEVICE.into(),
        kind: audit::SecurityKind::NewDevice.into(),
        source: audit::Source::Idp.into(),
        count: 0,
        device: "Ada's MacBook".into(),
        session_id: [0x5e; 16].to_vec(),
        place: "Lagos, Nigeria".into(),
        ..audit::AuditEvent::default()
    };
    let page = audit::AuditEvents {
        events: vec![renamed(), signed_in],
        more: true,
        total: 12,
    };
    let command = fetch(AuditQuery::mine(Vec::new()));
    let got = result(&command, yes(audit::AUDIT_EVENTS_TYPE, &page));
    let Ok(Reply::Audit(AuditReply::Events(page))) = got else {
        panic!("a page, got {got:?}")
    };
    assert!(page.more);
    assert_eq!(page.total, 12);
    let [ws, own] = &page.entries[..] else {
        panic!("two entries")
    };
    assert_eq!(ws.kind, None);
    assert!(ws.is_workspace_entry());
    assert_eq!(ws.actor, Some(id(&ADA)));
    assert_eq!(ws.target, Some(AuditTarget::Channel(id(&CHANNEL))));
    assert_eq!(ws.target_label, "banter");
    assert_eq!(
        ws.changes,
        [AuditChange {
            field: "name".into(),
            before: "random".into(),
            after: "banter".into()
        }]
    );
    assert!(ws.chain_verified);
    assert_eq!(own.kind, Some(SecurityKind::NewDevice));
    assert_eq!(own.source, AuditSource::Idp);
    assert_eq!(own.count, 1, "never fewer than one");
    assert_eq!(own.session, Some(id(&[0x5e; 16])));
    assert_eq!(
        (own.device.as_str(), own.place.as_str()),
        ("Ada's MacBook", "Lagos, Nigeria")
    );
    assert_eq!((own.actor, &own.target), (None, &None));
}

#[test]
fn a_wrong_answer_or_a_bad_id_is_not_understood() {
    let command = fetch(AuditQuery::mine(Vec::new()));
    let wrong = result(
        &command,
        yes("type.googleapis.com/x", &audit::AuditEvents::default()),
    );
    assert_eq!(wrong, Err(BackendError::NotUnderstood));
    let bad = audit::AuditEvents {
        events: vec![audit::AuditEvent {
            id: vec![1, 2],
            ..renamed()
        }],
        ..audit::AuditEvents::default()
    };
    let got = super::super::reply(&command, yes(audit::AUDIT_EVENTS_TYPE, &bad));
    assert!(matches!(
        got,
        Err(super::super::Unread::BadId {
            error: IdError::Length(2),
            ..
        })
    ));
}

#[test]
fn an_entry_written_is_pushed() {
    let recorded = audit::EventRecorded {
        event: Some(renamed()),
    };
    let got = pushed(audit::EVENT_RECORDED, &recorded.encode_to_vec());
    let Some(Push::Compliance(CompliancePush::AuditRecorded(e))) = got else {
        panic!("an entry, got {got:?}")
    };
    assert_eq!(
        (e.id, e.action.as_str()),
        (id(&ENTRY), audit::CHANNEL_UPDATED)
    );
    assert_eq!(pushed(audit::EVENT_RECORDED, &[0xff]), None, "undecodable");
    let empty = audit::EventRecorded { event: None };
    assert_eq!(pushed(audit::EVENT_RECORDED, &empty.encode_to_vec()), None);
    assert_eq!(pushed("audit.something_newer", &[]), None);
    let bad = audit::EventRecorded {
        event: Some(audit::AuditEvent {
            actor_id: vec![0; 16],
            ..renamed()
        }),
    };
    assert_eq!(
        pushed(audit::EVENT_RECORDED, &bad.encode_to_vec()),
        None,
        "a nil id"
    );
}
