//! Carrying out an account erasure (slice 14.2; docs/02 §9.53, docs/03
//! §11.4): the `compliance.erase_account` job, once the grace period is
//! over. Every step is safe to repeat; a failure is retried.
//!
//! 1. **The identity server:** their account is deleted there through
//!    kizuna's service user ([`kizuna_module_identity::Identity::delete_accounts`]).
//!    Refused (a read-only service user) the erasure goes on and the
//!    evidence says the account was kept; unreachable, it is tried again
//!    (on the last attempt it goes on without).
//! 0. **Ownership, again** (owner decision 2026-12-08): asking was
//!    refused while they owned a workspace someone else is in, but that
//!    may have changed in the grace period. If it has, nothing is erased:
//!    the request fails, the person's sessions hear it, and the audit log
//!    says why (`privacy.erasure_refused`, naming the workspaces).
//! 2. **Workspaces:** those they own and are alone in are deleted
//!    (`deleted_at`, with their membership); they leave every other one,
//!    as leaving does (memberships, roles and channel access through the
//!    access outbox). One they own that someone joined since the check
//!    stays, with them as its owner, a "Deleted user" (`workspaces_kept`).
//! 3. **One transaction:** their data keys are destroyed (crypto-shred:
//!    what they wrote can't be opened again, from this database or any
//!    copy of it) with the erasure ledger's entry; the identity shell
//!    ("Deleted user", sessions, devices, sign-in identities and
//!    preferences gone); every upload deleted; their saved items,
//!    drafts, scheduled messages, read state and notifications gone; and
//!    the `author_erased` event that takes their messages out of search.
//! 4. **After it commits:** the keys leave this node's cache, their
//!    connections close, the files' and export archives' bytes are
//!    deleted (the sweeps finish what fails), and the ledger entry is
//!    copied to object storage.
//! 5. **Evidence:** the request is completed with the SHA-256 of what was
//!    done, which also goes to the audit log (kept with its retention).
//!
//! **The notice:** their address is asked for before step 1 (held in
//! memory for this attempt only) and the "your account was deleted" email
//! goes before step 5 ([`super::erasure_notice`]); what became of it is in
//! the evidence.
//!
//! What stays: their messages' rows (unreadable, "Deleted user"), their
//! reactions and pins, and the audit log. A deleted workspace's rows stay
//! too, out of every read (no path removes a workspace's data yet); what
//! they wrote there is unreadable with their keys.

use kizuna_contract_audit as audit_contract;
use kizuna_contract_compliance::DataRequest;
use kizuna_contract_directory::LeaveWorkspace;
use kizuna_module_compliance::{Compliance, LedgerEntry, USER_ERASURE};
use kizuna_module_crypto::Keys;
use kizuna_module_directory::Directory;
use kizuna_module_identity::{AccountGone, Store};
use kizuna_module_media::Attachments;
use kizuna_module_messaging::Messaging;
use kizuna_module_readstate::ReadStates;
use uuid::Uuid;

use super::erasure_ledger::{mirror, subject_ref};
use super::export::described;
use super::{Error, Workspaces, search_events, unavailable};

/// What an erasure did, as its evidence says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erased {
    pub principal: Uuid,
    pub keys_destroyed: usize,
    pub files_deleted: usize,
    pub workspaces_left: usize,
    /// Those they owned alone, deleted with them.
    pub workspaces_deleted: usize,
    /// Those they owned that someone joined after the check (kept, a
    /// "Deleted user" as owner).
    pub workspaces_kept: usize,
    /// At the identity server: `deleted`, `not_allowed`, `unreachable`
    /// or `none` (no account there, or none set up).
    pub idp_account: &'static str,
    /// The email telling them: `sent`, `no_mail`, `no_address`,
    /// `unreachable` or `failed` ([`super::erasure_notice`]).
    pub notice: &'static str,
}

/// What an erasure job did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErasureRun {
    /// Carried out.
    Erased(Erased),
    /// Stopped: they own workspaces others are in (by name); the request
    /// failed, as `request` says (their sessions are told).
    Refused {
        principal: Uuid,
        request: DataRequest,
        workspaces: Vec<String>,
    },
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl Workspaces {
    /// The erasure job: carries out request `id` if it is due. `last`: the
    /// job's last attempt (an identity server that can't be reached is
    /// passed over then). `None`: nothing to do (still in its grace
    /// period, undone, or done).
    ///
    /// # Errors
    /// A step failed; the job tries again.
    pub async fn run_erasure(&self, id: Uuid, last: bool) -> Result<Option<ErasureRun>, Error> {
        let Some(principal) = self
            .compliance
            .start_erasure(id)
            .await
            .map_err(unavailable)?
        else {
            return Ok(None);
        };
        let shared = self
            .directory
            .owned_with_others(principal)
            .await
            .map_err(unavailable)?;
        if !shared.is_empty() {
            return self.refuse_erasure(id, principal, shared).await;
        }
        // Before their account (and with it their address) is deleted.
        let notice_to = self.erasure_notice_to(principal).await;
        let idp_account = self.erase_at_idp(principal, last).await?;
        let (workspaces_left, workspaces_deleted, workspaces_kept) =
            self.leave_all(principal).await?;
        let files_deleted = self.erase_rows(id, principal).await?;
        self.drop_archives(principal).await;
        let entry = self
            .compliance
            .ledger_entry(id)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::Unavailable("the erasure's ledger entry is missing".into()))?;
        if let Some(files) = &self.files
            && let Err(e) = mirror(&files.blobs, &entry).await
        {
            if !last {
                return Err(Error::Unavailable(format!("ledger copy: {e}")));
            }
            // `kizuna migrate` copies it out at the next deploy.
            tracing::error!(error = %e, "an erasure's ledger entry wasn't copied out");
        }
        let notice = self.send_erasure_notice(notice_to).await;
        let erased = Erased {
            principal,
            keys_destroyed: entry.key_ids.len(),
            files_deleted,
            workspaces_left,
            workspaces_deleted,
            workspaces_kept,
            idp_account,
            notice,
        };
        self.complete_erasure(id, &erased).await?;
        Ok(Some(ErasureRun::Erased(erased)))
    }

    /// Step 0 found workspaces they own that others are in: the request
    /// fails, nothing is erased, and the audit log says why.
    async fn refuse_erasure(
        &self,
        id: Uuid,
        principal: Uuid,
        shared: Vec<(Uuid, String)>,
    ) -> Result<Option<ErasureRun>, Error> {
        let Some(failed) = self
            .compliance
            .erasure_refused(id)
            .await
            .map_err(unavailable)?
        else {
            return Ok(None);
        };
        let workspaces: Vec<String> = shared.into_iter().map(|(_, name)| name).collect();
        let details = serde_json::json!({
            "request": id.to_string(),
            "owns": workspaces,
        })
        .to_string();
        let event = kizuna_module_audit::NewEvent::own(
            principal,
            audit_contract::ERASURE_REFUSED,
            &details,
        );
        if let Err(e) = self.audit.record_now(&event).await {
            tracing::error!(error = %e, "a refused erasure wasn't audited");
        }
        tracing::warn!(
            request = %id,
            owns = workspaces.len(),
            "an account erasure was stopped: they own workspaces others are in"
        );
        Ok(Some(ErasureRun::Refused {
            principal,
            request: described(&failed),
            workspaces,
        }))
    }

    /// Step 1: their account at the identity server.
    async fn erase_at_idp(&self, principal: Uuid, last: bool) -> Result<&'static str, Error> {
        let ids = self
            .identity
            .store()
            .sign_in_ids(principal)
            .await
            .map_err(unavailable)?;
        match self.identity.delete_accounts(&ids).await {
            Ok(Some(AccountGone::Deleted)) => Ok("deleted"),
            Ok(Some(AccountGone::NotAllowed)) => {
                tracing::warn!(
                    "an erased person's identity-server account was kept: the service user may not delete accounts"
                );
                Ok("not_allowed")
            }
            Ok(None) => Ok("none"),
            Err(e) if last => {
                tracing::error!(error = %e, "an erased person's identity-server account wasn't deleted");
                Ok("unreachable")
            }
            Err(e) => Err(Error::Unavailable(format!("identity server: {e}"))),
        }
    }

    /// Step 2: the workspaces they own alone are deleted; they leave
    /// every one they don't own. How many they left, how many were
    /// deleted, and how many they still own (kept).
    async fn leave_all(&self, principal: Uuid) -> Result<(usize, usize, usize), Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let deleted = Directory::delete_owned_alone_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        for workspace in &deleted {
            tracing::info!(%workspace, "a workspace was deleted with its owner's account");
        }
        let mine = self
            .directory
            .my_workspaces(principal)
            .await
            .map_err(unavailable)?;
        let (mut left, mut kept) = (0, 0);
        for w in mine {
            if w.owner_id == principal {
                kept += 1;
                continue;
            }
            let asked = LeaveWorkspace {
                workspace_id: w.id.as_bytes().to_vec(),
            };
            if self.leave(principal, &asked).await?.changed {
                left += 1;
            }
        }
        Ok((left, deleted.len(), kept))
    }

    /// Step 3, then what follows its commit; how many files were deleted.
    async fn erase_rows(&self, id: Uuid, principal: Uuid) -> Result<usize, Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let destroyed = Keys::destroy_person_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        let (subject, form) = subject_ref(self.subject_key.as_ref(), principal);
        let entry = LedgerEntry {
            id,
            key_ids: destroyed.clone(),
            reason: USER_ERASURE.into(),
            subject_ref: subject,
            subject_form: form.into(),
            executed_at_ms: now_ms(),
        };
        // A repeat (keys gone already) keeps the first entry.
        Compliance::record_erasure_in(&mut tx, &entry)
            .await
            .map_err(unavailable)?;
        let shell = Store::erase_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        let files = Attachments::erase_uploads_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        Messaging::forget_person_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        ReadStates::forget_person_in(&mut tx, principal)
            .await
            .map_err(unavailable)?;
        search_events::author_erased(&mut tx, principal).await?;
        tx.commit().await.map_err(unavailable)?;
        self.relay.committed();
        if let Some(keys) = &self.keys {
            keys.forget(&destroyed, principal);
        }
        self.identity.revoked(principal, shell.sessions);
        self.drop_files(&files).await;
        tracing::info!(
            keys = destroyed.len(),
            files = files.len(),
            "a person was erased"
        );
        Ok(files.len())
    }

    /// Their export archives' bytes go (sealed with their destroyed key,
    /// unreadable already); what fails goes with the export sweep.
    async fn drop_archives(&self, principal: Uuid) {
        let archives = match self.compliance.archives_of(principal).await {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!(error = %e, "an erased person's exports weren't listed");
                return;
            }
        };
        let Some(files) = &self.files else { return };
        for (request, archive) in archives {
            if let Err(e) = files.blobs.delete(&archive.object_key).await {
                tracing::warn!(export = %request, error = %e, "an erased person's export wasn't deleted");
                continue;
            }
            if let Err(e) = self.compliance.forget_artifact(request).await {
                tracing::warn!(export = %request, error = %e, "a deleted export wasn't recorded gone");
            }
        }
    }

    /// Step 5: the evidence, its hash on the request, and the audit entry.
    async fn complete_erasure(&self, id: Uuid, erased: &Erased) -> Result<(), Error> {
        let details = serde_json::json!({
            "request": id.to_string(),
            "keys_destroyed": erased.keys_destroyed,
            "files_deleted": erased.files_deleted,
            "workspaces_left": erased.workspaces_left,
            "workspaces_deleted": erased.workspaces_deleted,
            "workspaces_kept": erased.workspaces_kept,
            "idp_account": erased.idp_account,
            "notice": erased.notice,
        })
        .to_string();
        let evidence = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, details.as_bytes());
        let done = self
            .compliance
            .erasure_done(id, evidence.as_ref())
            .await
            .map_err(unavailable)?;
        if done.is_some() {
            let event = kizuna_module_audit::NewEvent::own(
                erased.principal,
                audit_contract::ACCOUNT_ERASED,
                &details,
            );
            if let Err(e) = self.audit.record_now(&event).await {
                tracing::error!(error = %e, "an erasure wasn't audited");
            }
        }
        Ok(())
    }
}
