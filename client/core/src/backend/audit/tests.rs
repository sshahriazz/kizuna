use kizuna_contract_audit as audit;

use super::*;

fn ws() -> WorkspaceId {
    Id::from_u128(7)
}

fn workspace_entry(action: &str, at: i64, actor: u128) -> AuditEntry {
    AuditEntry {
        actor: Some(Id::from_u128(actor)),
        ..AuditEntry::new(Id::from_u128(1), at, action)
    }
}

fn mine(kind: SecurityKind) -> AuditEntry {
    AuditEntry {
        kind: Some(kind),
        ..AuditEntry::new(Id::from_u128(2), 5, audit::SIGNED_IN)
    }
}

/// The server's order: the actions first, then the range.
#[test]
fn a_workspace_filter_is_checked_as_the_server_checks_it() {
    let mut f = WorkspaceLogFilter::all(ws());
    assert_eq!(f.check(), Ok(()));
    f.actions = vec![audit::CHANNEL_UPDATED.into(), audit::MEMBER_KICKED.into()];
    assert_eq!(f.check(), Ok(()));
    f.actions.push(audit::SIGNED_IN.into());
    assert_eq!(f.check(), Err(limits::UNKNOWN_ACTION), "not a workspace's");
    f.actions = vec![audit::CHANNEL_UPDATED.into(); limits::ACTIONS_FILTER_MAX + 1];
    assert_eq!(f.check(), Err(limits::UNKNOWN_ACTION), "too many");
    f.actions = vec!["role.unknown".into()];
    f.since_ms = Some(10);
    f.until_ms = Some(10);
    assert_eq!(f.check(), Err(limits::UNKNOWN_ACTION), "actions first");
    f.actions.clear();
    assert_eq!(f.check(), Err(limits::BAD_RANGE), "ends as it starts");
    f.until_ms = Some(11);
    assert_eq!(f.check(), Ok(()));
    // Either end alone, or 0 (none), is no range.
    f.since_ms = Some(0);
    f.until_ms = Some(1);
    assert_eq!(f.check(), Ok(()));
    let q = AuditQuery::workspace(f);
    assert_eq!(q.check(), Ok(()));
    assert_eq!(AuditQuery::mine(Vec::new()).check(), Ok(()));
}

#[test]
fn pages_follow_the_servers_cursor() {
    let q = AuditQuery::mine(vec![SecurityKind::NewDevice]);
    assert_eq!((q.before, q.limit), (None, 0));
    let last = mine(SecurityKind::NewDevice);
    let next = q.next(&last);
    assert_eq!(
        next.before,
        Some(AuditCursor {
            occurred_at_ms: 5,
            id: Id::from_u128(2)
        })
    );
    assert_eq!(next.scope, q.scope);
    assert_eq!(q.workspace_of(), None);
    let w = AuditQuery::workspace(WorkspaceLogFilter::all(ws()));
    assert_eq!(w.workspace_of(), Some(ws()));
}

/// A pushed entry shows where it belongs: one's own of the kinds shown in
/// security activity, a workspace's through its filters.
#[test]
fn a_pushed_entry_is_admitted_by_its_log_and_filters() {
    let any = AuditQuery::mine(Vec::new());
    let new_devices = AuditQuery::mine(vec![SecurityKind::NewDevice]);
    assert!(any.admits(&mine(SecurityKind::SignIn)));
    assert!(!new_devices.admits(&mine(SecurityKind::SignIn)));
    assert!(new_devices.admits(&mine(SecurityKind::NewDevice)));
    let renamed = workspace_entry(audit::CHANNEL_UPDATED, 100, 3);
    assert!(renamed.is_workspace_entry());
    assert!(!any.admits(&renamed), "not security activity");

    let mut f = WorkspaceLogFilter::all(ws());
    assert!(AuditQuery::workspace(f.clone()).admits(&renamed));
    assert!(
        !AuditQuery::workspace(f.clone()).admits(&mine(SecurityKind::SignIn)),
        "not a workspace's"
    );
    f.actor = Some(Id::from_u128(4));
    assert!(!f.admits(&renamed), "someone else did it");
    f.actor = Some(Id::from_u128(3));
    f.actions = vec![audit::MEMBER_KICKED.into()];
    assert!(!f.admits(&renamed), "another action");
    f.actions = vec![audit::CHANNEL_UPDATED.into()];
    f.since_ms = Some(101);
    assert!(!f.admits(&renamed), "before the range");
    f.since_ms = Some(100);
    f.until_ms = Some(100);
    assert!(!f.admits(&renamed), "at its end");
    f.until_ms = Some(101);
    assert!(f.admits(&renamed));
}

#[test]
fn targets_are_typed_by_the_servers_kind() {
    let bytes = [9; 16];
    let person = AuditTarget::of(target_kinds::PERSON, bytes);
    assert_eq!(person, Some(AuditTarget::Person(Id::from_bytes(bytes))));
    let channel = AuditTarget::of(target_kinds::CHANNEL, bytes);
    assert_eq!(channel, Some(AuditTarget::Channel(Id::from_bytes(bytes))));
    for kind in [
        target_kinds::PERSON,
        target_kinds::ROLE,
        target_kinds::CHANNEL,
        target_kinds::WORKSPACE,
    ] {
        let t = AuditTarget::of(kind, bytes);
        assert_eq!(t.as_ref().map(AuditTarget::kind), Some(kind));
        assert_eq!(t.and_then(|t| t.bytes()), Some(bytes));
    }
    let newer = AuditTarget::of("agent", bytes);
    assert_eq!(newer, Some(AuditTarget::Other("agent".into())));
    assert_eq!(newer.and_then(|t| t.bytes()), None);
    assert_eq!(AuditTarget::of("", bytes), None);
}

#[test]
fn a_total_at_the_cap_reads_as_more() {
    let page = AuditPage {
        total: limits::AUDIT_TOTAL_CAP,
        ..AuditPage::default()
    };
    assert!(page.total_capped());
    assert!(!AuditPage::default().total_capped());
}
