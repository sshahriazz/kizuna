//! The audit log and data requests (C25), scripted: security activity
//! and a workspace's log a page at a time, entries pushed in, the
//! requests asked for, undone and pushed, and an export's download handed
//! to the host (how far it is said as it goes). Each intent sends the command spelled out here, checked
//! first by the contract's rules; each answer marks exactly the topics
//! whose state it changed.

use kizuna_client_core::backend::audit::{
    AuditCursor, AuditPage, AuditQuery, SecurityKind, WorkspaceLogFilter, limits as audit_limits,
};
use kizuna_client_core::backend::compliance::{
    DataRequestKind, DataRequestStatus, ExportFailure, NOT_AVAILABLE, limits,
};
use kizuna_client_core::backend::{
    AuditCommand, AuditEntry, AuditReply, BackendError, ComplianceCommand, CompliancePush,
    ComplianceReply, DataRequest, Push, Refusal, Reply,
};
use kizuna_client_engine::{ComplianceIntent, Effect, Intent, Outcome, Topic};
use kizuna_client_store::ExportDownload;

use crate::support::*;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn compliance(intent: ComplianceIntent) -> Intent {
    Intent::Compliance(intent)
}

fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

fn signed(name: &str, at: i64) -> AuditEntry {
    let mut e = AuditEntry::new(id(name), at, "auth.signed_in");
    e.kind = Some(SecurityKind::SignIn);
    e
}

fn events(entries: Vec<AuditEntry>, more: bool, total: u32) -> Result<Reply, BackendError> {
    Ok(Reply::Audit(AuditReply::Events(AuditPage {
        entries,
        more,
        total,
    })))
}

fn export(status: DataRequestStatus) -> DataRequest {
    let ready = status == DataRequestStatus::Ready;
    DataRequest {
        id: id("export"),
        kind: DataRequestKind::Export,
        status,
        requested_at_ms: 1_000,
        due_at_ms: 1_000 + limits::DUE_DAYS * DAY_MS,
        grace_ends_at_ms: None,
        completed_at_ms: ready.then_some(2_000),
        download_expires_at_ms: ready.then_some(2_000 + limits::EXPORT_DAYS * DAY_MS),
        size_bytes: if ready { 22 } else { 0 },
    }
}

fn request(r: DataRequest) -> Result<Reply, BackendError> {
    Ok(Reply::Compliance(ComplianceReply::Request(r)))
}

#[test]
fn security_activity_and_a_workspace_s_log_come_a_page_at_a_time() {
    let (mut e, script) = signed_in();
    let mine = AuditQuery::mine(vec![SecurityKind::SignIn]);
    let fetch = compliance(ComplianceIntent::FetchSecurityActivity {
        kinds: vec![SecurityKind::SignIn],
    });
    let Outcome::Sent(first) = e.handle(fetch, at(1)) else {
        panic!("sent")
    };
    let asked = Command::Audit(AuditCommand::FetchAuditEvents(mine.clone()));
    assert_eq!(sent_one(&script), (first, asked.clone()));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::AuditLog]);
    let more = compliance(ComplianceIntent::FetchMoreAudit);
    assert_eq!(
        e.handle(more.clone(), at(1)),
        Outcome::Unchanged,
        "none yet"
    );

    script.say(Event::Reply(first, events(vec![signed("b", 20)], true, 2)));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::AuditLog]);
    assert_eq!(e.audit_log().entries().len(), 1);
    // Signed in elsewhere: on top, counted.
    let pushed = Push::Compliance(CompliancePush::AuditRecorded(Box::new(signed("c", 30))));
    script.say(Event::Pushed(pushed));
    assert_eq!(e.poll(at(3)).topics, [Topic::AuditLog]);
    assert_eq!(e.audit_log().total(), 3);
    assert!(matches!(e.handle(more, at(4)), Outcome::Sent(_)));
    let (_, next) = sent_one(&script);
    let cursor = AuditCursor {
        occurred_at_ms: 20,
        id: id("b"),
    };
    let Command::Audit(AuditCommand::FetchAuditEvents(next)) = next else {
        panic!("the next page, got {next:?}")
    };
    assert_eq!(next.before, Some(cursor));

    // Shown again on reconnecting.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(5));
    let again: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(again.contains(&asked), "{again:?}");

    // A workspace's filters are checked first.
    let bad = WorkspaceLogFilter {
        actions: vec!["auth.signed_in".into()],
        ..WorkspaceLogFilter::all(id("team"))
    };
    let log = compliance(ComplianceIntent::FetchAuditLog { filter: bad });
    assert_eq!(e.handle(log, at(6)), refused(audit_limits::UNKNOWN_ACTION));
    assert!(script.take_sent().is_empty());
    let team = WorkspaceLogFilter::all(id("team"));
    let log = compliance(ComplianceIntent::FetchAuditLog {
        filter: team.clone(),
    });
    assert!(matches!(e.handle(log, at(6)), Outcome::Sent(_)));
    assert_eq!(
        sent_one(&script).1,
        Command::Audit(AuditCommand::FetchAuditEvents(AuditQuery::workspace(team)))
    );
    assert!(
        e.audit_log().entries().is_empty(),
        "another log starts over"
    );
    e.poll(at(6));

    let close = compliance(ComplianceIntent::CloseAuditLog);
    assert_eq!(e.handle(close.clone(), at(7)), Outcome::Done);
    assert_eq!(e.poll(at(7)).topics, [Topic::AuditLog]);
    assert_eq!(e.handle(close, at(7)), Outcome::Unchanged);
}

#[test]
fn requests_are_asked_for_checked_and_kept() {
    let (mut e, script) = signed_in();
    let fetch = compliance(ComplianceIntent::FetchDataRequests);
    let Outcome::Sent(listed) = e.handle(fetch, at(1)) else {
        panic!("sent")
    };
    let list = Command::Compliance(ComplianceCommand::FetchDataRequests);
    assert_eq!(sent_one(&script), (listed, list.clone()));
    e.poll(at(1));
    let all = ComplianceReply::Requests(Vec::new());
    script.say(Event::Reply(listed, Ok(Reply::Compliance(all))));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::DataRequests]);

    let ask = compliance(ComplianceIntent::RequestDataExport);
    let Outcome::Sent(asked) = e.handle(ask, at(3)) else {
        panic!("sent")
    };
    let wanted = Command::Compliance(ComplianceCommand::RequestDataExport);
    assert_eq!(sent_one(&script), (asked, wanted));
    script.say(Event::Reply(
        asked,
        request(export(DataRequestStatus::Preparing)),
    ));
    assert_eq!(e.poll(at(3)).topics, [Topic::Outbox, Topic::DataRequests]);
    assert_eq!(e.data_requests().requests().len(), 1);

    // Deleting the account: the words first.
    let typo = compliance(ComplianceIntent::RequestAccountErasure {
        confirm: "delete my acount".into(),
    });
    assert_eq!(e.handle(typo, at(4)), refused(limits::CONFIRM_FIRST));
    assert!(script.take_sent().is_empty());
    let erase = compliance(ComplianceIntent::RequestAccountErasure {
        confirm: " Delete my account".into(),
    });
    assert!(matches!(e.handle(erase, at(4)), Outcome::Sent(_)));
    assert_eq!(
        sent_one(&script).1,
        Command::Compliance(ComplianceCommand::RequestAccountErasure {
            confirm: " Delete my account".into()
        })
    );
    let undo = compliance(ComplianceIntent::CancelAccountErasure);
    assert!(matches!(e.handle(undo, at(5)), Outcome::Sent(_)));
    assert_eq!(
        sent_one(&script).1,
        Command::Compliance(ComplianceCommand::CancelAccountErasure)
    );
    e.poll(at(5));

    // The export is ready: pushed in place; asked for again on reconnecting.
    let ready = export(DataRequestStatus::Ready);
    let pushed = Push::Compliance(CompliancePush::DataRequestUpdated(ready.clone()));
    script.say(Event::Pushed(pushed));
    assert_eq!(e.poll(at(6)).topics, [Topic::DataRequests]);
    assert_eq!(e.data_requests().requests(), [ready]);
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(7));
    let again: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(again.contains(&list), "{again:?}");
}

#[test]
fn a_ready_export_is_downloaded_by_the_host() {
    let (mut e, script) = signed_in();
    let ready = export(DataRequestStatus::Ready);
    let pushed = Push::Compliance(CompliancePush::DataRequestUpdated(ready.clone()));
    script.say(Event::Pushed(pushed));
    e.poll(at(1));
    let until = ready.download_expires_at_ms.unwrap_or_default();
    let download = |now_ms| {
        compliance(ComplianceIntent::DownloadExport {
            request: ready.id,
            into: "/tmp/export.zip".into(),
            now_ms,
        })
    };
    assert_eq!(
        e.handle(download(until), at(2)),
        refused(NOT_AVAILABLE),
        "expired"
    );
    assert_eq!(e.handle(download(until - 1), at(2)), Outcome::Done);
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::DataRequests]);
    assert_eq!(
        update.effects,
        [Effect::DownloadExport {
            request: ready.id,
            into: "/tmp/export.zip".into(),
            size_bytes: 22,
        }]
    );
    assert_eq!(
        e.handle(download(until - 1), at(2)),
        Outcome::Unchanged,
        "under way"
    );
    // How far it is: each step further along redraws the page, once.
    let progress = |received| {
        compliance(ComplianceIntent::ExportProgress {
            request: ready.id,
            received,
        })
    };
    assert_eq!(e.handle(progress(10), at(2)), Outcome::Done);
    assert_eq!(e.poll(at(2)).topics, [Topic::DataRequests]);
    assert_eq!(
        e.data_requests().download(ready.id),
        Some(ExportDownload::Downloading { received: 10 })
    );
    assert_eq!(e.handle(progress(10), at(2)), Outcome::Unchanged, "no news");
    assert_eq!(
        e.handle(progress(4), at(2)),
        Outcome::Unchanged,
        "never back"
    );
    let ended = |result| {
        compliance(ComplianceIntent::ExportDownloaded {
            request: ready.id,
            result,
        })
    };
    assert_eq!(e.handle(ended(Ok(22)), at(3)), Outcome::Done);
    assert_eq!(e.poll(at(3)).topics, [Topic::DataRequests]);
    assert_eq!(
        e.data_requests().download(ready.id),
        Some(ExportDownload::Saved { bytes: 22 })
    );
    assert_eq!(e.handle(ended(Ok(22)), at(3)), Outcome::Unchanged, "once");

    // Not there any more: the list is asked for again.
    e.handle(download(until - 1), at(4));
    e.poll(at(4));
    let gone = ended(Err(ExportFailure::NotAvailable));
    assert_eq!(e.handle(gone, at(5)), Outcome::Done);
    assert_eq!(
        sent_one(&script).1,
        Command::Compliance(ComplianceCommand::FetchDataRequests)
    );

    // Signing out stops a download under way.
    e.handle(download(until - 1), at(6));
    e.poll(at(6));
    e.handle(Intent::SignOut, at(7));
    let update = e.poll(at(7));
    assert!(
        update
            .effects
            .contains(&Effect::StopExport { request: ready.id }),
        "{:?}",
        update.effects
    );
    assert!(e.data_requests().requests().is_empty());

    // Nobody signed in; the simulation, which has no endpoint.
    let (mut out, _) = signed_out();
    assert_eq!(
        out.handle(download(until - 1), at(1)),
        Outcome::Refused(Refusal::NotSignedIn)
    );
    let (mut sample, _) = engine_in(connected(), Mode::Sample);
    assert_eq!(
        sample.handle(download(until - 1), at(1)),
        refused(limits::CANT_EXPORT_NOW)
    );
}

#[test]
fn an_export_asks_for_its_own_pages_and_leaves_the_log_shown_alone() {
    let (mut e, script) = signed_in();
    let team = WorkspaceLogFilter::all(id("team"));
    let shown = compliance(ComplianceIntent::FetchAuditLog {
        filter: team.clone(),
    });
    let Outcome::Sent(first) = e.handle(shown, at(1)) else {
        panic!("sent")
    };
    script.take_sent();
    let entry = |name: &str, at_ms: i64| AuditEntry::new(id(name), at_ms, "role.updated");
    script.say(Event::Reply(first, events(vec![entry("a", 20)], true, 3)));
    e.poll(at(2));

    let query = AuditQuery::workspace(team.clone());
    let export = compliance(ComplianceIntent::FetchAuditExport {
        query: query.clone(),
    });
    let Outcome::Sent(page) = e.handle(export, at(3)) else {
        panic!("sent")
    };
    let (_, asked) = sent_one(&script);
    let want = AuditQuery {
        limit: audit_limits::AUDIT_PAGE_MAX,
        ..query
    };
    assert_eq!(asked, Command::Audit(AuditCommand::FetchAuditEvents(want)));
    script.say(Event::Reply(
        page,
        events(
            vec![entry("a", 20), entry("b", 10), entry("c", 5)],
            false,
            3,
        ),
    ));
    let polled = e.poll(at(4));
    assert!(!polled.topics.contains(&Topic::AuditLog), "{polled:?}");
    assert_eq!(
        e.audit_log().entries().len(),
        1,
        "the log shown is as it was"
    );
    assert!(e.audit_log().more());

    // Checked as the server checks it; a person's own activity isn't exported here.
    let bad = AuditQuery::workspace(WorkspaceLogFilter {
        actions: vec!["auth.signed_in".into()],
        ..team
    });
    let export = compliance(ComplianceIntent::FetchAuditExport { query: bad });
    assert_eq!(
        e.handle(export, at(5)),
        refused(audit_limits::UNKNOWN_ACTION)
    );
    let mine = compliance(ComplianceIntent::FetchAuditExport {
        query: AuditQuery::mine(Vec::new()),
    });
    assert!(matches!(e.handle(mine, at(5)), Outcome::Refused(_)));
    assert!(script.take_sent().is_empty());
}
