//! The audit log and data-subject requests (C25): security activity and
//! a workspace's log read as the server reads them, exports and erasures
//! asked for, undone and downloaded as it answers them.

use super::*;
use crate::backend::audit::{
    AuditPage, AuditQuery, AuditTarget, SecurityKind, WorkspaceLogFilter, limits as audit_limits,
};
use crate::backend::compliance::{
    DataRequestKind, DataRequestStatus, ExportFailure, limits as compliance_limits,
};
use crate::backend::messaging::limits::MALFORMED;
use crate::backend::{
    AuditCommand, AuditReply, ChannelChange, ComplianceCommand, CompliancePush, ComplianceReply,
    DataRequest, Push,
};
use crate::mock::ME_ID;
use crate::mock_backend::MOCK_EPOCH_MS;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn at(ms: u64) -> Moment {
    Moment::ZERO + Duration::from_millis(ms)
}

fn audit(b: &mut MockBackend, query: AuditQuery, t: u64) -> Result<AuditPage, BackendError> {
    ask(b, AuditCommand::FetchAuditEvents(query), at(t)).map(|r| match r {
        Reply::Audit(AuditReply::Events(page)) => page,
        other => panic!("a page, got {other:?}"),
    })
}

fn comply(
    b: &mut MockBackend,
    command: ComplianceCommand,
    t: u64,
) -> Result<ComplianceReply, BackendError> {
    ask(b, command, at(t)).map(|r| match r {
        Reply::Compliance(reply) => reply,
        other => panic!("compliance's answer, got {other:?}"),
    })
}

fn request(b: &mut MockBackend, command: ComplianceCommand, t: u64) -> DataRequest {
    match comply(b, command, t) {
        Ok(ComplianceReply::Request(r)) => r,
        other => panic!("a request, got {other:?}"),
    }
}

fn erase(words: &str) -> ComplianceCommand {
    ComplianceCommand::RequestAccountErasure {
        confirm: words.into(),
    }
}

fn code_of<T: std::fmt::Debug>(result: Result<T, BackendError>) -> (ErrorCode, String) {
    match result {
        Err(BackendError::Api(e)) => (e.code.known().expect("a known code"), e.message),
        other => panic!("refused, got {other:?}"),
    }
}

/// What was pushed about the audit log and requests up to `t`.
fn heard(b: &mut MockBackend, t: u64) -> Vec<CompliancePush> {
    b.poll(at(t))
        .into_iter()
        .filter_map(|e| match e {
            Event::Pushed(Push::Compliance(p)) => Some(p),
            _ => None,
        })
        .collect()
}

/// Changes a channel at `t`: what was pushed about the audit log with its
/// answer.
fn change_heard(b: &mut MockBackend, change: ChannelChange, t: u64) -> Vec<CompliancePush> {
    let id = b.send(ConversationCommand::UpdateChannel(change).into(), at(t));
    let mut pushed = Vec::new();
    for event in b.poll(at(t) + BASE_RTT) {
        match event {
            Event::Reply(got, result) if got == id => assert!(result.is_ok(), "{result:?}"),
            Event::Pushed(Push::Compliance(p)) => pushed.push(p),
            _ => {}
        }
    }
    pushed
}

#[test]
fn security_activity_reads_newest_first_a_page_at_a_time() {
    let mut b = MockBackend::connected();
    let all = audit(&mut b, AuditQuery::mine(Vec::new()), 0).unwrap();
    assert!(!all.entries.is_empty(), "a sign-in on each device");
    assert_eq!(all.total as usize, all.entries.len());
    assert!(!all.more);
    let times: Vec<i64> = all.entries.iter().map(|e| e.occurred_at_ms).collect();
    assert!(times.is_sorted_by(|a, b| a >= b), "newest first: {times:?}");
    assert!(
        all.entries
            .iter()
            .all(|e| e.kind == Some(SecurityKind::SignIn))
    );

    // Signing in elsewhere (later) is heard here, and read first.
    ask(&mut b, Command::Ping, at(5)).unwrap();
    let signed = b.sign_in_elsewhere().expect("another device");
    let pushed = heard(&mut b, 10);
    assert_eq!(
        pushed,
        [CompliancePush::AuditRecorded(Box::new(signed.clone()))]
    );
    let mut first = AuditQuery::mine(vec![SecurityKind::SignIn]);
    first.limit = 1;
    let page = audit(&mut b, first.clone(), 20).unwrap();
    assert_eq!(page.entries, std::slice::from_ref(&signed));
    assert!(page.more);
    assert_eq!(page.total, all.total + 1);
    let next = audit(&mut b, first.next(&signed), 30).unwrap();
    assert_eq!(next.entries.len(), 1);
    assert_ne!(next.entries[0].id, signed.id);

    // Another kind: none of these.
    let other = audit(
        &mut b,
        AuditQuery::mine(vec![SecurityKind::FailedSignIn]),
        40,
    )
    .unwrap();
    assert_eq!(other, AuditPage::default());

    // Half a cursor (no time) is malformed.
    let mut bad = first.next(&signed);
    if let Some(c) = bad.before.as_mut() {
        c.occurred_at_ms = 0;
    }
    assert_eq!(
        code_of(audit(&mut b, bad, 50)),
        (ErrorCode::Invalid, MALFORMED.to_owned())
    );
}

#[test]
fn a_workspace_s_log_is_its_admins_checked_in_the_server_s_order() {
    let mut b = MockBackend::connected();
    let (team, _, random) = {
        let w = make(&mut b, "Studio", WorkspaceKind::Team);
        let list = fetch(&mut b, w.id);
        let id = |n: &str| list.channels.iter().find(|c| c.name == n).unwrap().id;
        (w.id, id("general"), id("random"))
    };
    let theirs = WorkspaceLogFilter::all(foreign_id(7));
    assert_eq!(
        code_of(audit(&mut b, AuditQuery::workspace(theirs.clone()), 0)),
        (ErrorCode::Forbidden, audit_limits::NO_AUDIT_LOG.to_owned())
    );
    // The filters are checked before who may read it.
    let unknown = WorkspaceLogFilter {
        actions: vec!["auth.signed_in".into()],
        ..theirs.clone()
    };
    assert_eq!(
        code_of(audit(&mut b, AuditQuery::workspace(unknown), 10)),
        (ErrorCode::Invalid, audit_limits::UNKNOWN_ACTION.to_owned())
    );
    let backwards = WorkspaceLogFilter {
        since_ms: Some(MOCK_EPOCH_MS),
        until_ms: Some(MOCK_EPOCH_MS - 1),
        ..theirs
    };
    assert_eq!(
        code_of(audit(&mut b, AuditQuery::workspace(backwards), 20)),
        (ErrorCode::Invalid, audit_limits::BAD_RANGE.to_owned())
    );

    let renamed = WorkspaceLogFilter {
        actions: vec![kizuna_contract_audit::CHANNEL_UPDATED.into()],
        ..WorkspaceLogFilter::all(team)
    };
    let empty = audit(&mut b, AuditQuery::workspace(renamed.clone()), 30).unwrap();
    assert_eq!(empty, AuditPage::default());

    // Read, the log is watched: the rename and the slow mode are heard.
    let change = ChannelChange {
        name: Some("lounge".into()),
        slowmode_seconds: Some(30),
        ..ChannelChange::of(random)
    };
    let pushed = change_heard(&mut b, change, 40);
    let [
        CompliancePush::AuditRecorded(rename),
        CompliancePush::AuditRecorded(slowed),
    ] = &pushed[..]
    else {
        panic!("two entries, got {pushed:?}")
    };
    assert_eq!(rename.action, kizuna_contract_audit::CHANNEL_UPDATED);
    assert_eq!(slowed.action, kizuna_contract_audit::SLOW_MODE_CHANGED);
    assert_eq!(rename.actor, Some(ME_ID));
    assert_eq!(rename.target, Some(AuditTarget::Channel(random)));
    assert_eq!(rename.target_label, "lounge");
    let fields: Vec<_> = rename
        .changes
        .iter()
        .map(|c| (&*c.field, &*c.before, &*c.after))
        .collect();
    assert_eq!(
        fields,
        [("name", "random", "lounge")],
        "the topic didn't change"
    );
    assert!(rename.kind.is_none() && rename.chain_verified);

    let page = audit(&mut b, AuditQuery::workspace(renamed), 70).unwrap();
    assert_eq!(page.entries, [(**rename).clone()]);
    assert_eq!(page.total, 1);
    // Reading one's own activity stops watching it.
    audit(&mut b, AuditQuery::mine(Vec::new()), 80).unwrap();
    let topic = ChannelChange {
        topic: Some("Off topic".into()),
        ..ChannelChange::of(random)
    };
    assert!(change_heard(&mut b, topic, 90).is_empty());
}

#[test]
fn an_export_is_prepared_once_then_downloaded_until_it_expires() {
    let mut b = MockBackend::connected();
    let asked = request(&mut b, ComplianceCommand::RequestDataExport, 0);
    assert_eq!(asked.kind, DataRequestKind::Export);
    assert_eq!(asked.status, DataRequestStatus::Preparing);
    assert_eq!(
        asked.due_at_ms - asked.requested_at_ms,
        compliance_limits::DUE_DAYS * DAY_MS
    );
    let again = request(&mut b, ComplianceCommand::RequestDataExport, 10);
    assert_eq!(again, asked, "the one being prepared");
    assert_eq!(
        b.download_export(asked.id),
        Err(ExportFailure::NotAvailable)
    );

    let ready = b.export_ready(asked.id).expect("one to prepare");
    assert_eq!(
        heard(&mut b, 20),
        [CompliancePush::DataRequestUpdated(ready.clone())]
    );
    assert_eq!(
        (ready.id, ready.status),
        (asked.id, DataRequestStatus::Ready)
    );
    let (done, until) = (
        ready.completed_at_ms.unwrap(),
        ready.download_expires_at_ms.unwrap(),
    );
    assert_eq!(until - done, compliance_limits::EXPORT_DAYS * DAY_MS);
    let archive = b.download_export(ready.id).unwrap();
    assert_eq!(archive.len() as u64, ready.size_bytes);
    assert_eq!(
        b.download_export(foreign_id(3)),
        Err(ExportFailure::NotAvailable)
    );

    let listed = match comply(&mut b, ComplianceCommand::FetchDataRequests, 30) {
        Ok(ComplianceReply::Requests(all)) => all,
        other => panic!("the requests, got {other:?}"),
    };
    assert_eq!(listed, [ready]);
    let mine = audit(
        &mut b,
        AuditQuery::mine(vec![SecurityKind::DataRequest]),
        40,
    )
    .unwrap();
    let actions: Vec<_> = mine.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            kizuna_contract_audit::EXPORT_DOWNLOADED,
            kizuna_contract_audit::EXPORT_REQUESTED
        ]
    );
}

#[test]
fn an_erasure_waits_for_owned_workspaces_and_can_be_undone_in_its_grace() {
    let mut b = MockBackend::connected();
    assert_eq!(
        code_of(comply(&mut b, erase("delete my acount"), 0)),
        (
            ErrorCode::Invalid,
            compliance_limits::CONFIRM_FIRST.to_owned()
        )
    );
    assert_eq!(
        code_of(comply(&mut b, ComplianceCommand::CancelAccountErasure, 10)),
        (
            ErrorCode::NotFound,
            compliance_limits::NOTHING_TO_UNDO.to_owned()
        )
    );

    // Workspaces others are in need a new owner first (by name); one
    // they're alone in doesn't.
    make(&mut b, "Solo", WorkspaceKind::Team);
    let shared = ["Studio", "Club"].map(|name| make(&mut b, name, WorkspaceKind::Team));
    let mut joined = Vec::new();
    for w in shared {
        let invite = Command::Directory(DirectoryCommand::CreateInvite {
            workspace: w.id,
            expires_in_s: 0,
            max_uses: 0,
        });
        let Ok(Reply::Directory(DirectoryReply::Invite(invite))) = ask(&mut b, invite, at(20))
        else {
            panic!("an invite")
        };
        joined.push((w.id, b.someone_joins(&invite.code).expect("joined")));
    }
    assert_eq!(
        code_of(comply(&mut b, erase(" Delete my account "), 30)),
        (
            ErrorCode::Invalid,
            compliance_limits::owner_first(&["Club", "Studio"])
        )
    );
    // Alone in them again, the erasure is scheduled.
    for (workspace, person) in joined {
        let kick = DirectoryCommand::KickMember {
            workspace,
            person,
            reason: String::new(),
        };
        ask(&mut b, Command::Directory(kick), at(35)).unwrap();
    }

    let scheduled = request(&mut b, erase(compliance_limits::CONFIRM_WORDS), 40);
    assert_eq!(scheduled.kind, DataRequestKind::Erasure);
    assert_eq!(scheduled.status, DataRequestStatus::Scheduled);
    let grace = scheduled.grace_ends_at_ms.unwrap() - scheduled.requested_at_ms;
    assert_eq!(grace, compliance_limits::GRACE_DAYS * DAY_MS);
    assert_eq!(
        request(&mut b, erase(compliance_limits::CONFIRM_WORDS), 50),
        scheduled
    );

    let undone = request(&mut b, ComplianceCommand::CancelAccountErasure, 60);
    assert_eq!(
        (undone.id, undone.status),
        (scheduled.id, DataRequestStatus::Cancelled)
    );
    assert!(undone.completed_at_ms.is_some());
    assert_eq!(
        request(&mut b, ComplianceCommand::CancelAccountErasure, 70),
        undone
    );
    assert!(
        heard(&mut b, 80).is_empty(),
        "this session asked: nothing pushed"
    );

    let mine = audit(
        &mut b,
        AuditQuery::mine(vec![SecurityKind::DataRequest]),
        90,
    )
    .unwrap();
    let actions: Vec<_> = mine.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            kizuna_contract_audit::ERASURE_CANCELLED,
            kizuna_contract_audit::ERASURE_REQUESTED
        ]
    );
}
