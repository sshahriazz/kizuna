//! The person's requests about their data (C25; slices 14.1 and 14.2): an
//! export, asked for once, made ready (the server's job) and downloaded
//! whole from the export endpoint; their requests, newest first; deleting
//! their account once the workspaces others are in are handed on, and
//! undoing it. Each is in their own activity.

use kizuna_client_core::backend::audit::SecurityKind;
use kizuna_client_core::backend::compliance::{
    DataRequestKind, DataRequestStatus, ExportFailure, check_confirm,
};
use kizuna_client_core::backend::{
    ComplianceCommand, CompliancePush, ComplianceReply, DataRequest, DirectoryCommand,
    DirectoryReply, ErrorCode, Push, Reply, WorkspaceKind,
};
use kizuna_contract_audit as audit;
use kizuna_contract_compliance as compliance;

use super::audit::own_actions;
use super::{why, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "request_data_export",
        covers: &[compliance::REQUEST_DATA_EXPORT],
        run: request_data_export,
    },
    Scenario {
        name: "fetch_data_requests",
        covers: &[compliance::FETCH_DATA_REQUESTS],
        run: fetch_data_requests,
    },
    Scenario {
        name: "request_account_erasure",
        covers: &[compliance::REQUEST_ACCOUNT_ERASURE],
        run: request_account_erasure,
    },
    Scenario {
        name: "cancel_account_erasure",
        covers: &[compliance::CANCEL_ACCOUNT_ERASURE],
        run: cancel_account_erasure,
    },
];

/// A day, in ms.
const DAY_MS: i64 = 86_400_000;
/// An hour, in ms: the server counts days in its database's time zone, so
/// a span of days may be an hour off across a clock change.
const HOUR_MS: i64 = 3_600_000;

/// Whether `to` is `days` days after `from` (give or take a clock change).
fn days_after(from: i64, to: i64, days: i64) -> bool {
    (to - from - days * DAY_MS).abs() <= HOUR_MS
}

/// The request `command` answers with.
fn request(w: &mut dyn World, command: ComplianceCommand) -> Result<DataRequest, Failure> {
    let answered = w.me().ask(command)?;
    Ok(want!(answered, Ok(Reply::Compliance(ComplianceReply::Request(r))) => r))
}

/// The person's requests, newest first.
fn requests(w: &mut dyn World) -> Result<Vec<DataRequest>, Failure> {
    let answered = w.me().ask(ComplianceCommand::FetchDataRequests)?;
    Ok(want!(answered, Ok(Reply::Compliance(ComplianceReply::Requests(all))) => all))
}

/// Delete the account, `confirm` typed.
fn erase(confirm: &str) -> ComplianceCommand {
    ComplianceCommand::RequestAccountErasure {
        confirm: confirm.into(),
    }
}

/// Whether `push` is an update to one of the person's requests.
fn updated(push: &Push) -> bool {
    matches!(
        push,
        Push::Compliance(CompliancePush::DataRequestUpdated(_))
    )
}

fn request_data_export(w: &mut dyn World) -> Result<(), Failure> {
    let asked = request(w, ComplianceCommand::RequestDataExport)?;
    same!(
        (asked.kind, asked.status, asked.size_bytes),
        (DataRequestKind::Export, DataRequestStatus::Preparing, 0),
        "an export being prepared"
    );
    ensure!(
        days_after(asked.requested_at_ms, asked.due_at_ms, compliance::DUE_DAYS),
        "due in {} days: {asked:?}",
        compliance::DUE_DAYS
    );
    let again = request(w, ComplianceCommand::RequestDataExport)?;
    same!(again, asked, "asked again: the one being prepared");
    same!(
        w.download_export(asked.id, 0),
        Err::<Vec<u8>, _>(ExportFailure::NotAvailable),
        "downloaded before it's ready"
    );

    w.export_ready(asked.id)?;
    let ready = w.me().expect_push("the export ready", |p| match p {
        Push::Compliance(CompliancePush::DataRequestUpdated(r)) if r.id == asked.id => {
            Some(r.clone())
        }
        _ => None,
    })?;
    same!(ready.status, DataRequestStatus::Ready, "ready: {ready:?}");
    ensure!(ready.size_bytes > 0, "its archive's size: {ready:?}");
    let (done, until) = (
        ready.completed_at_ms.unwrap_or(0),
        ready.download_expires_at_ms.unwrap_or(0),
    );
    ensure!(
        days_after(done, until, compliance::EXPORT_DAYS),
        "downloadable for {} days: {ready:?}",
        compliance::EXPORT_DAYS
    );
    let archive = w
        .download_export(ready.id, ready.size_bytes)
        .map_err(|e| Failure::new(format!("downloading {}: {e:?}", ready.id)))?;
    same!(
        u64::try_from(archive.len()).unwrap_or(u64::MAX),
        ready.size_bytes,
        "the archive, whole"
    );
    ensure!(archive.starts_with(b"PK"), "a zip archive");
    same!(
        own_actions(w, SecurityKind::DataRequest)?,
        [audit::EXPORT_DOWNLOADED, audit::EXPORT_REQUESTED],
        "asked for once and downloaded, in their activity"
    );
    Ok(())
}

fn fetch_data_requests(w: &mut dyn World) -> Result<(), Failure> {
    same!(requests(w)?, Vec::<DataRequest>::new(), "a new person's");
    let export = request(w, ComplianceCommand::RequestDataExport)?;
    let erasure = request(w, erase(compliance::CONFIRM_WORDS))?;
    same!(requests(w)?, vec![erasure, export], "both, newest first");
    Ok(())
}

fn request_account_erasure(w: &mut dyn World) -> Result<(), Failure> {
    let typo = "delete my acount";
    w.me()
        .refused(erase(typo), ErrorCode::Invalid, why(check_confirm(typo)))?;
    // A workspace someone else is in needs a new owner first (by name).
    let (studio, joiner) = with_member(w, WorkspaceKind::Team)?;
    let owned = compliance::owner_first(&[studio.name.as_str()]);
    w.me()
        .refused(erase(compliance::CONFIRM_WORDS), ErrorCode::Invalid, &owned)?;
    let kicked = w.me().directory(DirectoryCommand::KickMember {
        workspace: studio.id,
        person: joiner.id,
        reason: String::new(),
    })?;
    want!(kicked, DirectoryReply::Left(_) => ());

    // Alone in it, it goes with the account.
    let scheduled = request(w, erase(compliance::CONFIRM_WORDS))?;
    same!(
        (scheduled.kind, scheduled.status),
        (DataRequestKind::Erasure, DataRequestStatus::Scheduled),
        "scheduled"
    );
    let grace = scheduled.grace_ends_at_ms.unwrap_or(0);
    ensure!(
        days_after(scheduled.requested_at_ms, grace, compliance::GRACE_DAYS),
        "undoable for {} days: {scheduled:?}",
        compliance::GRACE_DAYS
    );
    let again = request(w, erase(compliance::CONFIRM_WORDS))?;
    same!(again, scheduled, "asked again: the one scheduled");
    // Told to the person's other sessions, not the one that asked.
    w.me().expect_quiet("its own request pushed", updated)?;
    same!(
        own_actions(w, SecurityKind::DataRequest)?,
        [audit::ERASURE_REQUESTED],
        "asked for once, in their activity"
    );
    Ok(())
}

fn cancel_account_erasure(w: &mut dyn World) -> Result<(), Failure> {
    let undo = ComplianceCommand::CancelAccountErasure;
    w.me().refused(
        undo.clone(),
        ErrorCode::NotFound,
        compliance::NOTHING_TO_UNDO,
    )?;
    let scheduled = request(w, erase(compliance::CONFIRM_WORDS))?;
    let undone = request(w, undo.clone())?;
    same!(
        (undone.id, undone.kind, undone.status),
        (
            scheduled.id,
            DataRequestKind::Erasure,
            DataRequestStatus::Cancelled
        ),
        "undone"
    );
    ensure!(undone.completed_at_ms.is_some(), "when: {undone:?}");
    let again = request(w, undo)?;
    same!(again, undone, "undone again: the same");
    w.me().expect_quiet("its own undo pushed", updated)?;
    same!(
        own_actions(w, SecurityKind::DataRequest)?,
        [audit::ERASURE_CANCELLED, audit::ERASURE_REQUESTED],
        "asked for and undone, in their activity"
    );
    Ok(())
}
