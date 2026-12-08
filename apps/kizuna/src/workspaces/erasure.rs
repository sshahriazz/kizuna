//! "Delete my account" (slice 14.2; docs/02 §9.53): asked for with the
//! words typed, carried out by a durable job once [`GRACE_DAYS`] have
//! passed, undone until then.
//!
//! - **Asking** ([`Workspaces::request_account_erasure`]): the words
//!   ([`CONFIRM_WORDS`]) or nothing happens; refused, naming them, while
//!   the person owns a workspace someone else is in (owner decision
//!   2026-12-08: they hand it over first). One per person (the module's
//!   partial unique index): asking again answers with the one scheduled.
//!   Its job (`compliance.erase_account`, args the request's id only) is
//!   queued to run when the grace period ends, in the same transaction.
//!   Audited.
//! - **Undo** ([`Workspaces::cancel_account_erasure`]): while it waits,
//!   it is cancelled with its job, in one transaction; asked again, the
//!   same answer. Audited.
//! - **The job** (`erasure_run.rs`): every step is idempotent and the job
//!   is retried until it is done. One that gave up leaves its request
//!   running: the hourly compliance sweep counts those
//!   ([`Workspaces::count_overdue_erasures`]) for an alert.
//!
//! Nothing irreversible happens before the grace period is over.

use std::time::Duration;

use kizuna_contract_audit as audit_contract;
use kizuna_contract_compliance::{
    CANT_ERASE_NOW, CONFIRM_FIRST, DUE_DAYS, DataRequest, GRACE_DAYS, NOTHING_TO_UNDO,
    TOO_LATE_TO_UNDO, confirms, owner_first,
};
use kizuna_module_compliance::{Compliance, Status};
use kizuna_module_jobs::{Kind, New, cancel_in, enqueue_in};
use uuid::Uuid;

use super::export::described;
use super::{Error, Workspaces};

/// One person's erasure: args `{"request": id}`, unique per request, run
/// when its grace period ends. Retried for a long while: every step is
/// safe to repeat, and an erasure must finish.
pub const ERASE_ACCOUNT: Kind = Kind {
    name: "compliance.erase_account",
    queue: "default",
    max_attempts: 20,
    timeout: Duration::from_secs(10 * 60),
    priority: 0,
};

/// The request in an erasure job's arguments.
#[must_use]
pub fn erase_job_of(args: &str) -> Option<Uuid> {
    super::export::export_job_of(args)
}

fn down(e: impl std::fmt::Display) -> Error {
    Error::Down(CANT_ERASE_NOW, e.to_string())
}

/// The job's unique key for request `id`.
fn job_key(id: Uuid) -> String {
    format!("erase:{id}")
}

impl Workspaces {
    /// `principal` asks for their account to be deleted, `confirm` being
    /// what they typed: the erasure scheduled for when the grace period
    /// ends (a new one, or the one already scheduled).
    ///
    /// # Errors
    /// `Invalid` (`CONFIRM_FIRST`) without the words, or naming the
    /// workspaces they own that others are in (`owner_first`); `Down`
    /// (`CANT_ERASE_NOW`) when the database fails.
    pub async fn request_account_erasure(
        &self,
        principal: Uuid,
        confirm: &str,
    ) -> Result<DataRequest, Error> {
        if !confirms(confirm) {
            return Err(Error::Invalid(CONFIRM_FIRST.into()));
        }
        // Workspaces others are in are handed over first (owner decision
        // 2026-12-08); those they are alone in go with the account.
        let shared = self
            .directory
            .owned_with_others(principal)
            .await
            .map_err(down)?;
        if !shared.is_empty() {
            let names: Vec<&str> = shared.iter().map(|(_, n)| n.as_str()).collect();
            return Err(Error::Invalid(owner_first(&names)));
        }
        let days = |d: i64| i32::try_from(d).unwrap_or(30);
        let mut tx = self.pool.begin().await.map_err(down)?;
        let (request, new) =
            Compliance::request_erasure_in(&mut tx, principal, days(GRACE_DAYS), days(DUE_DAYS))
                .await
                .map_err(down)?;
        if new {
            let args = serde_json::json!({ "request": request.id.to_string() });
            let mut job = New::of(ERASE_ACCOUNT)
                .args(args.to_string())
                .unique(job_key(request.id));
            if let Some(at) = request.grace_ends_at_ms {
                job = job.at_ms(at);
            }
            enqueue_in(&mut tx, &job).await.map_err(down)?;
        }
        tx.commit().await.map_err(down)?;
        if new {
            self.record_own(principal, audit_contract::ERASURE_REQUESTED, request.id)
                .await;
            tracing::info!(request = %request.id, "an account erasure was scheduled");
        }
        Ok(described(&request))
    }

    /// `principal` undoes their scheduled erasure: it, cancelled.
    ///
    /// # Errors
    /// `NotFound` (`NOTHING_TO_UNDO`) when none was asked for or it is
    /// done; `Forbidden` (`TOO_LATE_TO_UNDO`) once it runs; `Down` when
    /// the database fails.
    pub async fn cancel_account_erasure(&self, principal: Uuid) -> Result<DataRequest, Error> {
        let mut tx = self.pool.begin().await.map_err(down)?;
        let cancelled = Compliance::cancel_erasure_in(&mut tx, principal)
            .await
            .map_err(down)?;
        if let Some(request) = &cancelled {
            cancel_in(&mut tx, ERASE_ACCOUNT.name, &job_key(request.id))
                .await
                .map_err(down)?;
        }
        tx.commit().await.map_err(down)?;
        if let Some(request) = cancelled {
            self.record_own(principal, audit_contract::ERASURE_CANCELLED, request.id)
                .await;
            return Ok(described(&request));
        }
        // Nothing waiting: undone already (the same answer), running, or
        // never asked.
        let latest = self
            .compliance
            .latest_erasure(principal)
            .await
            .map_err(down)?;
        match latest {
            Some(r) if r.status == Status::Cancelled => Ok(described(&r)),
            Some(r) if r.status == Status::Running => Err(Error::Forbidden(TOO_LATE_TO_UNDO)),
            _ => Err(Error::NotFound(NOTHING_TO_UNDO.into())),
        }
    }

    /// Counts the overdue erasures (their job gave up) for the
    /// `kizuna-erasure-overdue` alert; how many, `None` if the count
    /// failed (logged; the next sweep counts again).
    pub async fn count_overdue_erasures(&self) -> Option<u64> {
        match self.compliance.overdue_erasures().await {
            Ok(n) => {
                kizuna_module_compliance::metrics::erasures_overdue(n);
                if n > 0 {
                    tracing::error!(
                        overdue = n,
                        "account erasures are overdue: retry their jobs (kizuna jobs ls --state discarded)"
                    );
                }
                Some(n)
            }
            Err(e) => {
                tracing::warn!(error = %e, "overdue erasures weren't counted");
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "erasure_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "erasure_owned_tests.rs"]
mod owned_tests;
