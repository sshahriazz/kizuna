//! The audit log (C25; slices 3.5 and 10.5): the person's own security
//! activity, newest first a page at a time, signing in elsewhere heard as
//! it happens; and a workspace's log, its filters checked before who may
//! read it, a channel renamed in it.

use kizuna_client_core::backend::audit::{
    AuditChange, AuditPage, AuditQuery, AuditTarget, SecurityKind, WorkspaceLogFilter, limits,
};
use kizuna_client_core::backend::{
    AuditCommand, AuditReply, ChannelChange, Command, CompliancePush, ConversationCommand,
    ConversationReply, ErrorCode, Push, Reply, WorkspaceKind,
};
use kizuna_contract_audit as audit;

use super::{channel_named, channels, create, why};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[Scenario {
    name: "fetch_audit_events",
    covers: &[audit::FETCH_AUDIT_EVENTS],
    run: fetch_audit_events,
}];

/// A page of the audit log.
pub(super) fn page(w: &mut dyn World, query: AuditQuery) -> Result<AuditPage, Failure> {
    let read = w.me().ask(AuditCommand::FetchAuditEvents(query))?;
    Ok(want!(read, Ok(Reply::Audit(AuditReply::Events(page))) => page))
}

/// The actions in the person's own activity of `kind`, newest first.
pub(super) fn own_actions(w: &mut dyn World, kind: SecurityKind) -> Result<Vec<String>, Failure> {
    let read = page(w, AuditQuery::mine(vec![kind]))?;
    Ok(read.entries.into_iter().map(|e| e.action).collect())
}

fn fetch_audit_events(w: &mut dyn World) -> Result<(), Failure> {
    security_activity(w)?;
    workspace_log(w)
}

/// Signing in shows as these.
const SIGN_INS: [SecurityKind; 2] = [SecurityKind::SignIn, SecurityKind::NewDevice];

/// The person's own: signing in elsewhere is heard here, then read first,
/// a page at a time.
fn security_activity(w: &mut dyn World) -> Result<(), Failure> {
    let before = page(w, AuditQuery::mine(Vec::new()))?;
    let times: Vec<i64> = before.entries.iter().map(|e| e.occurred_at_ms).collect();
    ensure!(times.is_sorted_by(|a, b| a >= b), "newest first: {times:?}");
    // Time moves on: the next sign-in is the newest.
    w.me().reply(Command::Ping)?;
    w.sign_in_elsewhere()?;
    let heard = w.me().expect_push("the sign-in elsewhere", |p| match p {
        Push::Compliance(CompliancePush::AuditRecorded(e)) => Some((**e).clone()),
        _ => None,
    })?;
    ensure!(
        [audit::SIGNED_IN, audit::SIGNED_IN_NEW_DEVICE].contains(&heard.action.as_str())
            && heard.kind.is_some_and(|k| SIGN_INS.contains(&k)),
        "a sign-in: {heard:?}"
    );
    let mut first = AuditQuery::mine(SIGN_INS.to_vec());
    first.limit = 1;
    let newest = page(w, first.clone())?;
    let top = want!(newest.entries.as_slice(), [one] => one.clone());
    same!(top.id, heard.id, "the sign-in heard, read first");
    ensure!(
        newest.more && newest.total >= 2,
        "a page of one of every sign-in (this device's too): {newest:?}"
    );
    let next = page(w, first.next(&top))?;
    let older = want!(next.entries.as_slice(), [one] => one.clone());
    ensure!(
        older.id != top.id && older.occurred_at_ms <= top.occurred_at_ms,
        "the next page, older: {older:?} after {top:?}"
    );
    Ok(())
}

/// A workspace's: someone else's isn't the person's to read, its filters
/// checked first; their own team's shows a channel renamed.
fn workspace_log(w: &mut dyn World) -> Result<(), Failure> {
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    let read = |filter| AuditCommand::FetchAuditEvents(AuditQuery::workspace(filter));
    let all = WorkspaceLogFilter::all(theirs.workspace);
    w.me().refused(
        read(all.clone()),
        ErrorCode::Forbidden,
        limits::NO_AUDIT_LOG,
    )?;
    let unknown = WorkspaceLogFilter {
        actions: vec![audit::SIGNED_IN.into()],
        ..all.clone()
    };
    let words = why(unknown.check());
    w.me().refused(read(unknown), ErrorCode::Invalid, words)?;
    let backwards = WorkspaceLogFilter {
        since_ms: Some(2_000),
        until_ms: Some(1_000),
        ..all
    };
    let words = why(backwards.check());
    w.me().refused(read(backwards), ErrorCode::Invalid, words)?;

    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    let mut rename = ChannelChange::of(random);
    rename.name = Some("chat".into());
    let renamed = w
        .me()
        .conversation(ConversationCommand::UpdateChannel(rename))?;
    want!(renamed, ConversationReply::ChannelUpdated(_) => ());
    let renames = WorkspaceLogFilter {
        actions: vec![audit::CHANNEL_UPDATED.into()],
        ..WorkspaceLogFilter::all(team.id)
    };
    let log = page(w, AuditQuery::workspace(renames))?;
    same!((log.total, log.more), (1, false), "one rename: {log:?}");
    let entry = want!(log.entries.as_slice(), [one] => one.clone());
    same!(
        (
            entry.action.as_str(),
            entry.actor,
            entry.target.clone(),
            entry.target_label.as_str(),
            entry.kind
        ),
        (
            audit::CHANNEL_UPDATED,
            Some(w.my_id()),
            Some(AuditTarget::Channel(random)),
            "chat",
            None
        ),
        "#random renamed by the person"
    );
    let name = AuditChange {
        field: "name".into(),
        before: "random".into(),
        after: "chat".into(),
    };
    same!(entry.changes, vec![name], "only its name changed");
    ensure!(entry.chain_verified, "in an unbroken chain: {entry:?}");
    Ok(())
}
