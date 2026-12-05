//! SpiceDB's Watch stream (docs/03 §5.3 step 5): every relationship change
//! SpiceDB applies drops the decisions cached here that it may affect, so
//! changes this node didn't commit (another node, the reconcile, the
//! rebuild) reach its cache too.
//!
//! - A change on `workspace:<id>` drops that workspace's decisions; one on
//!   a role or channel (whose workspace the event doesn't name) drops
//!   everything. Permission changes are rare, so this costs little. Reads
//!   after it are at least as fresh as the change.
//! - It always opens from a saved revision
//!   (`access.authz_sync_state.watch_revision`; the first time, SpiceDB's
//!   revision then), so reopening never skips a change. Checkpoints keep
//!   the revision moving while nothing changes.
//! - If SpiceDB has collected that revision, it can't resume: every cached
//!   decision is dropped and it watches from now.

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_authz::spicedb::{WatchKind, WatchRequest, WatchResponse, ZedToken};
use kizuna_contract_authz::tuple;
use kizuna_kernel::{LongLived, Pace};
use sqlx::PgPool;
use tonic::Streaming;
use uuid::Uuid;

use crate::live::Live;
use crate::metrics;
use crate::spicedb::SpiceDb;

/// How long one step waits (to open, or for an event) before giving the
/// supervisor a turn.
const IDLE: Duration = Duration::from_secs(5);

pub struct Watcher {
    pool: PgPool,
    spicedb: SpiceDb,
    live: Arc<Live>,
    stream: Option<Streaming<WatchResponse>>,
}

/// SpiceDB's answer when a revision is too old to resume from.
fn is_gap(status: &tonic::Status) -> bool {
    matches!(
        status.code(),
        tonic::Code::FailedPrecondition | tonic::Code::InvalidArgument | tonic::Code::OutOfRange
    ) && status.message().contains("revision")
}

fn request(from: String) -> WatchRequest {
    WatchRequest {
        optional_object_types: vec![
            tuple::WORKSPACE.to_owned(),
            tuple::ROLE.to_owned(),
            tuple::CHANNEL.to_owned(),
        ],
        optional_start_cursor: Some(ZedToken { token: from }),
        optional_update_kinds: vec![
            WatchKind::IncludeRelationshipUpdates as i32,
            WatchKind::IncludeCheckpoints as i32,
        ],
        ..Default::default()
    }
}

impl Watcher {
    pub(crate) fn new(pool: PgPool, spicedb: SpiceDb, live: Arc<Live>) -> Self {
        Self {
            pool,
            spicedb,
            live,
            stream: None,
        }
    }

    async fn save(&self, revision: &str) -> Result<(), String> {
        sqlx::query!(
            "UPDATE access.authz_sync_state SET watch_revision = $1, updated_at = now()",
            revision
        )
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(|e| e.to_string())
    }

    /// Where to start: the saved revision, else SpiceDB's now (saved).
    async fn from(&self) -> Result<String, String> {
        let saved = sqlx::query_scalar!("SELECT watch_revision FROM access.authz_sync_state")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        if let Some(saved) = saved {
            return Ok(saved);
        }
        let now = self.spicedb.revision().await?;
        self.save(&now).await?;
        Ok(now)
    }

    async fn open(&mut self) -> Result<(), String> {
        let from = self.from().await?;
        let mut client = self.spicedb.clients().watch.clone();
        let opened = match client.watch(request(from)).await {
            Err(s) if is_gap(&s) => {
                tracing::warn!(error = %s.message(), "authz watch: can't resume; dropping every cached decision");
                metrics::watch_gap();
                self.live.changed_everywhere(None);
                let now = self.spicedb.revision().await?;
                self.save(&now).await?;
                client.watch(request(now)).await
            }
            other => other,
        };
        self.stream = Some(
            opened
                .map_err(|s| format!("{:?}: {}", s.code(), s.message()))?
                .into_inner(),
        );
        Ok(())
    }

    fn handle(&self, response: &WatchResponse) {
        let token = response.changes_through.as_ref().map(|t| t.token.clone());
        for update in &response.updates {
            let resource = update
                .relationship
                .as_ref()
                .and_then(|r| r.resource.as_ref());
            match resource {
                Some(r) if r.object_type == tuple::WORKSPACE => match r.object_id.parse::<Uuid>() {
                    Ok(ws) => self.live.changed(ws, token.clone()),
                    Err(_) => self.live.changed_everywhere(token.clone()),
                },
                _ => self.live.changed_everywhere(token.clone()),
            }
        }
    }
}

impl LongLived for Watcher {
    async fn step(&mut self) -> Pace {
        if self.stream.is_none() {
            match tokio::time::timeout(IDLE, self.open()).await {
                // Nothing yet (SpiceDB answers a Watch with its first event):
                // open again from the same revision.
                Err(_) => return Pace::Now,
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "authz watch: will retry");
                    return Pace::After(Duration::from_secs(1));
                }
                Ok(Ok(())) => {}
            }
        }
        let Some(stream) = self.stream.as_mut() else {
            return Pace::Now;
        };
        let next = match tokio::time::timeout(IDLE, stream.message()).await {
            Err(_) => return Pace::Now,
            Ok(next) => next,
        };
        match next {
            Ok(Some(response)) => {
                self.handle(&response);
                if let Some(at) = response.changes_through.as_ref()
                    && let Err(e) = self.save(&at.token).await
                {
                    tracing::warn!(error = %e, "authz watch: couldn't save where it is");
                }
                Pace::Now
            }
            Ok(None) | Err(_) => {
                // The stream ended (SpiceDB restarted, the connection
                // dropped): open it again from the saved revision.
                self.stream = None;
                Pace::After(Duration::from_millis(200))
            }
        }
    }
}
