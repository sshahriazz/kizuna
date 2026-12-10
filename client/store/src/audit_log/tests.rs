use kizuna_client_core::backend::audit::{SecurityKind, WorkspaceLogFilter};
use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;
use crate::test_id as id;

fn signed_in(name: &str, at: i64) -> AuditEntry {
    let mut e = AuditEntry::new(id(name), at, "auth.signed_in");
    e.kind = Some(SecurityKind::SignIn);
    e
}

fn renamed(name: &str, at: i64) -> AuditEntry {
    let mut e = AuditEntry::new(id(name), at, "channel.updated");
    e.actor = Some(id("ada"));
    e
}

fn page(entries: Vec<AuditEntry>, more: bool, total: u32) -> Result<Reply, BackendError> {
    Ok(Reply::Audit(AuditReply::Events(AuditPage {
        entries,
        more,
        total,
    })))
}

fn recorded(entry: AuditEntry) -> Push {
    Push::Compliance(CompliancePush::AuditRecorded(Box::new(entry)))
}

fn ids(log: &AuditLog) -> Vec<AuditEntryId> {
    log.entries().iter().map(|e| e.id).collect()
}

#[test]
fn a_log_comes_a_page_at_a_time() {
    let mut log = AuditLog::default();
    let mine = AuditQuery::mine(Vec::new());
    assert!(log.asked(1, &mine));
    assert!(log.fetching() && !log.loaded());
    assert!(log.next_page().is_none(), "nothing loaded");
    let first = vec![signed_in("c", 30), signed_in("b", 20)];
    assert!(log.replied(1, &page(first, true, 3)));
    assert_eq!(ids(&log), [id("c"), id("b")]);
    assert_eq!((log.total(), log.more(), log.loaded()), (3, true, true));
    let next = log.next_page().unwrap_or_else(|| panic!("more"));
    assert_eq!(
        next.before.map(|c| (c.occurred_at_ms, c.id)),
        Some((20, id("b")))
    );
    assert!(log.asked(2, &next));
    assert!(log.next_page().is_none(), "one fetch at a time");
    log.replied(
        2,
        &page(vec![signed_in("b", 20), signed_in("a", 10)], false, 3),
    );
    assert_eq!(ids(&log), [id("c"), id("b"), id("a")], "each once");
    assert_eq!(log.first_page(), Some(mine.clone()));

    // A failed fetch keeps them and says why; answered once.
    log.asked(3, &mine);
    let down: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    assert!(log.replied(3, &down));
    assert_eq!(log.error(), Some("down"));
    assert_eq!(ids(&log).len(), 3);
    assert!(!log.replied(3, &down));

    // Another log starts over; the fetch it superseded is ignored.
    log.asked(4, &mine);
    let team = AuditQuery::workspace(WorkspaceLogFilter::all(id("team")));
    assert!(log.asked(5, &team));
    assert!(log.entries().is_empty() && !log.loaded());
    assert!(!log.replied(4, &page(vec![signed_in("x", 1)], false, 1)));
    assert!(log.clear());
    assert_eq!(log, AuditLog::default());
    assert!(!log.clear());
}

#[test]
fn pushed_entries_go_in_their_place_when_they_belong() {
    let mut log = AuditLog::default();
    let mine = AuditQuery::mine(vec![SecurityKind::SignIn]);
    log.asked(1, &mine);
    // Not loaded yet: left to the page.
    assert!(!log.pushed(&recorded(signed_in("early", 5))));
    log.replied(1, &page(vec![signed_in("b", 20)], false, 1));

    assert!(log.pushed(&recorded(signed_in("c", 30))));
    assert!(!log.pushed(&recorded(signed_in("c", 30))), "once");
    assert!(!log.pushed(&recorded(renamed("w", 40))), "a workspace's");
    let mut failed = signed_in("f", 50);
    failed.kind = Some(SecurityKind::FailedSignIn);
    assert!(!log.pushed(&recorded(failed)), "a kind not shown");
    assert_eq!(ids(&log), [id("c"), id("b")]);
    assert_eq!(log.total(), 2);

    // A workspace's log: its entries only; one older than what is loaded,
    // with more to load, is counted and left to the next page.
    let team = AuditQuery::workspace(WorkspaceLogFilter::all(id("team")));
    log.asked(2, &team);
    log.replied(2, &page(vec![renamed("r", 20)], true, 7));
    assert!(!log.pushed(&recorded(signed_in("s", 60))));
    assert!(log.pushed(&recorded(renamed("old", 10))));
    assert_eq!(ids(&log), [id("r")]);
    assert_eq!(log.total(), 8);
    assert!(log.pushed(&recorded(renamed("new", 70))));
    assert_eq!(ids(&log), [id("new"), id("r")]);

    // At the cap the total stays.
    log.asked(3, &team);
    log.replied(3, &page(Vec::new(), false, limits::AUDIT_TOTAL_CAP));
    assert!(log.total_capped());
    log.pushed(&recorded(renamed("n2", 80)));
    assert_eq!(log.total(), limits::AUDIT_TOTAL_CAP);
}
