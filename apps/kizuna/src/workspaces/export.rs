//! "Export my data" (slice 14.1; docs/02 §9.52): asked for with a
//! command, built by a durable job, downloaded by its owner for
//! [`EXPORT_DAYS`] days, then deleted.
//!
//! - **Asking** ([`Workspaces::request_data_export`]): one export at a time
//!   per person (the module's partial unique index); asking again answers
//!   with the one being prepared and queues its job again (a no-op while
//!   it is queued), so a request is never left without one. Audited.
//! - **The job** (`compliance.data_export`, args the request's id only):
//!   the archive (`export_build.rs`, `export_content.rs`) streams into
//!   object storage sealed with the person's own key
//!   (`export_store.rs`), then the request is ready and their sessions
//!   hear it. A failure is retried; the last attempt marks it failed (they
//!   can ask again). A repeat after it is ready does nothing.
//! - **Download** ([`Workspaces::download_export`]): only its owner, signed
//!   in, while it hasn't expired; opened as it streams. Audited.
//! - **Expiry** (cron hourly): archives past their time are deleted and the
//!   requests marked expired.

use std::time::Duration;

use futures_util::StreamExt as _;
use futures_util::stream::BoxStream;
use kizuna_contract_audit as audit_contract;
use kizuna_contract_compliance::{
    CANT_EXPORT_NOW, DUE_DAYS, DataRequest, DataRequestKind, DataRequestStatus, DataRequests,
    EXPORT_DAYS, REQUESTS_MAX,
};
use kizuna_module_compliance::{Artifact, Kind as RequestKind, Request, Status};
use kizuna_module_crypto::Owner;
use kizuna_module_jobs::{Cron, Kind, New, enqueue_in};
use kizuna_module_media::blobs;
use kizuna_module_media::pieces::Pieces;
use uuid::Uuid;

use super::export_store::{Archive, Sealer};
use super::{Error, Workspaces, unavailable};

/// One person's export: args `{"request": id}`, unique per request.
pub const DATA_EXPORT: Kind = Kind {
    name: "compliance.data_export",
    queue: "exports",
    max_attempts: 3,
    timeout: Duration::from_secs(30 * 60),
    priority: 0,
};

/// Deletes the archives whose download time is over, and counts the
/// overdue erasures (`kizuna.compliance.erasures.overdue`).
pub const EXPORTS_SWEEP: Kind = Kind {
    name: "compliance.exports_sweep",
    queue: "default",
    max_attempts: 1,
    timeout: Duration::from_secs(120),
    priority: 0,
};

/// Every hour.
pub const EXPORTS_SWEEP_CRON: Cron = Cron {
    name: "compliance.exports_sweep",
    every: Duration::from_secs(3600),
    kind: EXPORTS_SWEEP,
};

/// Archives deleted per sweep (the next takes the rest).
const SWEEP_BATCH: i64 = 100;

/// The request in an export job's arguments.
#[must_use]
pub fn export_job_of(args: &str) -> Option<Uuid> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    v.get("request")?.as_str()?.parse().ok()
}

fn down(e: impl std::fmt::Display) -> Error {
    Error::Down(CANT_EXPORT_NOW, e.to_string())
}

/// A request as the contract carries it.
pub(super) fn described(r: &Request) -> DataRequest {
    let kind = match r.kind {
        RequestKind::Export => DataRequestKind::Export,
        RequestKind::Erasure => DataRequestKind::Erasure,
        RequestKind::Other => DataRequestKind::Unspecified,
    };
    let status = match (r.kind, r.status) {
        // An erasure under way is still the one scheduled, to its owner.
        (RequestKind::Erasure, Status::Received | Status::Running) => DataRequestStatus::Scheduled,
        (_, Status::Received | Status::Running) => DataRequestStatus::Preparing,
        (RequestKind::Export, Status::Completed) => DataRequestStatus::Ready,
        (_, Status::Completed) => DataRequestStatus::Completed,
        (_, Status::Failed) => DataRequestStatus::Failed,
        (_, Status::Expired) => DataRequestStatus::Expired,
        (_, Status::GracePeriod) => DataRequestStatus::Scheduled,
        (_, Status::Cancelled) => DataRequestStatus::Cancelled,
        (_, Status::Other) => DataRequestStatus::Unspecified,
    };
    let ready = status == DataRequestStatus::Ready;
    DataRequest {
        id: r.id.as_bytes().to_vec(),
        kind: kind.into(),
        status: status.into(),
        requested_at_ms: r.requested_at_ms,
        due_at_ms: r.due_at_ms,
        grace_ends_at_ms: r.grace_ends_at_ms.unwrap_or(0),
        completed_at_ms: r.completed_at_ms.unwrap_or(0),
        download_expires_at_ms: if ready {
            r.expires_at_ms.unwrap_or(0)
        } else {
            0
        },
        size_bytes: if ready {
            r.size.and_then(|s| u64::try_from(s).ok()).unwrap_or(0)
        } else {
            0
        },
    }
}

/// A ready export's bytes, opened as they stream.
pub struct ExportDownload {
    pub size: u64,
    pub body: BoxStream<'static, Result<bytes::Bytes, std::io::Error>>,
}

impl std::fmt::Debug for ExportDownload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportDownload")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Workspaces {
    pub(super) async fn record_own(&self, principal: Uuid, action: &str, request: Uuid) {
        let details = serde_json::json!({ "request": request.to_string() }).to_string();
        let event = kizuna_module_audit::NewEvent::own(principal, action, &details);
        if let Err(e) = self.audit.record_now(&event).await {
            tracing::error!(error = %e, action, "a data request wasn't audited");
        }
    }

    /// `principal` asks for an export of their data: the one being
    /// prepared, or a new one.
    ///
    /// # Errors
    /// `Down` (`CANT_EXPORT_NOW`) without object storage or data keys, or
    /// when the database fails.
    pub async fn request_data_export(&self, principal: Uuid) -> Result<DataRequest, Error> {
        if self.files.is_none() || self.keys.is_none() {
            return Err(down("no object storage or no data keys"));
        }
        let (request, new) = self
            .compliance
            .request_export(principal, i32::try_from(DUE_DAYS).unwrap_or(30))
            .await
            .map_err(down)?;
        let args = serde_json::json!({ "request": request.id.to_string() });
        let job = New::of(DATA_EXPORT)
            .args(args.to_string())
            .unique(format!("export:{}", request.id));
        let mut tx = self.pool.begin().await.map_err(down)?;
        enqueue_in(&mut tx, &job).await.map_err(down)?;
        tx.commit().await.map_err(down)?;
        if new {
            self.record_own(principal, audit_contract::EXPORT_REQUESTED, request.id)
                .await;
        }
        Ok(described(&request))
    }

    /// `principal`'s requests, newest first.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn fetch_data_requests(&self, principal: Uuid) -> Result<DataRequests, Error> {
        let requests = self
            .compliance
            .requests(principal, i64::from(REQUESTS_MAX))
            .await
            .map_err(unavailable)?;
        Ok(DataRequests {
            requests: requests.iter().map(described).collect(),
        })
    }

    /// The export job: builds request `id`'s archive, if it is still
    /// waiting. `last`: this is the job's last attempt (a failure marks it
    /// failed). The answer is whom to tell, and what.
    ///
    /// # Errors
    /// What failed, on an attempt before the last (the job tries again).
    pub async fn make_export(
        &self,
        id: Uuid,
        last: bool,
    ) -> Result<Option<(Uuid, DataRequest)>, Error> {
        let Some(principal) = self
            .compliance
            .start_export(id)
            .await
            .map_err(unavailable)?
        else {
            return Ok(None);
        };
        match self.build_export(id, principal).await {
            Ok(artifact) => {
                let days = i32::try_from(EXPORT_DAYS).unwrap_or(7);
                match self.compliance.export_ready(id, &artifact, days).await {
                    Ok(Some(ready)) => Ok(Some((principal, described(&ready)))),
                    Ok(None) => {
                        self.delete_archive(&artifact.object_key).await;
                        Ok(None)
                    }
                    Err(e) => {
                        self.delete_archive(&artifact.object_key).await;
                        Err(unavailable(e))
                    }
                }
            }
            Err(e) if last => {
                tracing::error!(export = %id, error = %e, "a data export failed for good");
                let failed = self
                    .compliance
                    .export_failed(id)
                    .await
                    .map_err(unavailable)?;
                Ok(failed.map(|r| (principal, described(&r))))
            }
            Err(e) => Err(e),
        }
    }

    async fn delete_archive(&self, object_key: &str) {
        if let Some(files) = &self.files
            && let Err(e) = files.blobs.delete(object_key).await
        {
            tracing::warn!(error = %e, "an export's archive wasn't deleted");
        }
    }

    /// Builds `principal`'s archive for request `id` and stores it.
    async fn build_export(&self, id: Uuid, principal: Uuid) -> Result<Artifact, Error> {
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| down("no object storage"))?;
        let vault = self.keys.as_ref().ok_or_else(|| down("no data keys"))?;
        let prepared = vault
            .prepare(Owner::Personal(principal))
            .await
            .map_err(down)?;
        let mut tx = self.pool.begin().await.map_err(down)?;
        let key = vault.settle(&mut tx, prepared).await.map_err(down)?;
        tx.commit().await.map_err(down)?;
        let random = blobs::object_key().map_err(down)?;
        let object_key = format!(
            "exports/{}",
            random.strip_prefix("files/").unwrap_or(&random)
        );
        // Its size isn't known before: a multipart upload either way.
        let writer = files
            .blobs
            .writer(&object_key, u64::MAX)
            .await
            .map_err(down)?;
        let key_id = key.id();
        let made_at_ms = i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        )
        .unwrap_or(0);
        let mut archive = Archive::new(Sealer::new(writer, key, id), made_at_ms / 1000);
        let built = async {
            let names = self.write_files(&mut archive, principal).await?;
            self.write_messages(&mut archive, principal).await?;
            self.write_documents(&mut archive, principal, &names)
                .await?;
            let unreadable = super::export_content::unreadable_ids(&names);
            Self::write_manifest(&mut archive, (principal, id), made_at_ms, &unreadable).await
        }
        .await;
        if let Err(e) = built {
            archive.abort().await;
            return Err(e);
        }
        let size = archive.finish().await.map_err(down)?;
        Ok(Artifact {
            object_key,
            key_id,
            size: i64::try_from(size).unwrap_or(i64::MAX),
        })
    }

    /// Deletes the archives whose download time is over: whom to tell, and
    /// what.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn sweep_exports(&self) -> Result<Vec<(Uuid, DataRequest)>, Error> {
        let expired = self
            .compliance
            .expired_exports(SWEEP_BATCH)
            .await
            .map_err(unavailable)?;
        let mut told = Vec::new();
        for (id, artifact) in expired {
            if let Some(files) = &self.files {
                // Not deleted (storage down): kept for the next sweep.
                if let Err(e) = files.blobs.delete(&artifact.object_key).await {
                    tracing::warn!(export = %id, error = %e, "an expired export wasn't deleted");
                    continue;
                }
            }
            if let Some(r) = self
                .compliance
                .forget_artifact(id)
                .await
                .map_err(unavailable)?
            {
                told.push((r.principal, described(&r)));
            }
        }
        Ok(told)
    }

    /// Export `id`'s archive for `principal`, its owner, while ready.
    ///
    /// # Errors
    /// `NotFound` for no such export, not theirs, not ready or expired
    /// (one answer); `Down` when storage or the key can't be had.
    pub async fn download_export(
        &self,
        id: Uuid,
        principal: Uuid,
    ) -> Result<ExportDownload, Error> {
        let not_found = || Error::NotFound("This export isn't available.".into());
        let artifact = self
            .compliance
            .download(id, principal)
            .await
            .map_err(down)?
            .ok_or_else(not_found)?;
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| down("no object storage"))?;
        let vault = self.keys.as_ref().ok_or_else(|| down("no data keys"))?;
        let key = vault
            .load(&[artifact.key_id])
            .await
            .map_err(down)?
            .remove(&artifact.key_id)
            .ok_or_else(not_found)?;
        let size = u64::try_from(artifact.size).unwrap_or(0);
        let frames = files.blobs.read(&artifact.object_key).await.map_err(down)?;
        self.record_own(principal, audit_contract::EXPORT_DOWNLOADED, id)
            .await;
        Ok(ExportDownload {
            size,
            body: super::transfer::opened(frames, Pieces::frames(size), key, id).boxed(),
        })
    }
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "export_broken_tests.rs"]
mod broken_tests;
