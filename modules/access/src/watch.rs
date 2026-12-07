//! SpiceDB's Watch stream (docs/03 §5.3 step 5): every relationship change
//! SpiceDB applies drops the decisions cached here that it may affect, so
//! changes this node didn't commit (another node, the reconcile, the
//! rebuild) reach its cache too.
//!
//! - A change drops the decisions of its workspace only: a role's from
//!   `access.roles`, a channel's from its `workspace` relationship or its
//!   access rows (cached: neither ever moves). Anything else (a DM, a
//!   thread, an id it can't place) drops everything. Reads after it are at
//!   least as fresh as the change.
//! - A relationship with an end is noted (`Live::ends_at`): SpiceDB
//!   stops counting it then without any event. The ends already stored
//!   are loaded from Postgres each time it opens.
//! - Each checkpoint tells `Live` it's caught up, so decisions are kept
//!   without asking SpiceDB again (`CacheConfig::settled` is the safety
//!   net), but only once the ends are loaded. SpiceDB's Postgres datastore
//!   sends one every 5 s while nothing changes (measured 2026-12-06); its
//!   in-memory one sends none, so with it decisions keep the `fresh` rule.
//! - The first time it opens from the saved revision
//!   (`access.authz_sync_state.watch_revision`; if none, SpiceDB's revision
//!   then); after that from where this process got to, so reopening never
//!   skips a change (the saved one is shared by every node).
//! - If SpiceDB has collected that revision, it can't resume: every cached
//!   decision is dropped and it watches from now.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_authz::spicedb::{
    RelationshipUpdate, WatchKind, WatchRequest, WatchResponse, ZedToken,
};
use kizuna_contract_authz::tuple;
use kizuna_kernel::{LongLived, Pace};
use moka::sync::Cache;
use sqlx::PgPool;
use tonic::Streaming;
use uuid::Uuid;

use crate::live::Live;
use crate::metrics;
use crate::spicedb::SpiceDb;

/// How long one step waits (to open, or for an event) before giving the
/// supervisor a turn.
const IDLE: Duration = Duration::from_secs(5);

/// Roles and channels whose workspace is known (they never move).
const PLACES_KEPT: u64 = 100_000;

pub struct Watcher {
    pool: PgPool,
    spicedb: SpiceDb,
    live: Arc<Live>,
    stream: Option<Streaming<WatchResponse>>,
    /// Where this process got to (reopening resumes here).
    at: Option<String>,
    /// The stored ends are loaded since the stream last opened.
    ends_loaded: bool,
    /// Role or channel → its workspace.
    places: Cache<Uuid, Uuid>,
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
            at: None,
            ends_loaded: false,
            places: Cache::new(PLACES_KEPT),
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

    /// Where to start: where this process got to, else the saved revision,
    /// else SpiceDB's now (saved).
    async fn from(&self) -> Result<String, String> {
        if let Some(at) = &self.at {
            return Ok(at.clone());
        }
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
                let now = self.spicedb.revision().await?;
                // Reads from here on are at least as fresh as now.
                self.live.changed_everywhere(Some(now.clone()));
                self.save(&now).await?;
                self.at = Some(now.clone());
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

    /// The ends stored in Postgres (and those just past, for their second
    /// mark), noted in `Live`.
    async fn load_ends(&self) -> Result<usize, String> {
        let ends = sqlx::query!(
            r#"SELECT workspace_id AS "aggregate!", (extract(epoch FROM until) * 1000)::bigint AS "end_ms!"
                 FROM access.member_roles WHERE until > now() - interval '20 seconds'
               UNION ALL
               SELECT workspace_id, (extract(epoch FROM until) * 1000)::bigint
                 FROM access.workspace_grants WHERE until > now() - interval '20 seconds'
               UNION ALL
               SELECT workspace_id, (extract(epoch FROM until) * 1000)::bigint
                 FROM access.channel_access WHERE until > now() - interval '20 seconds'
               UNION ALL
               SELECT workspace_id, (extract(epoch FROM upper(during)) * 1000)::bigint
                 FROM access.timeouts WHERE upper(during) > now() - interval '20 seconds'
               UNION ALL
               SELECT workspace_id, (extract(epoch FROM upper(during)) * 1000)::bigint
                 FROM access.channel_mutes WHERE upper(during) > now() - interval '20 seconds'
               UNION ALL
               SELECT workspace_id, (extract(epoch FROM upper(during)) * 1000)::bigint
                 FROM access.bans WHERE upper(during) > now() - interval '20 seconds'"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        for end in &ends {
            self.live.ends_at(Some(end.aggregate), end.end_ms);
        }
        Ok(ends.len())
    }

    /// The workspace whose decisions `update` may change; `None` if it
    /// can't be placed (then everything is dropped).
    async fn place(&self, update: &RelationshipUpdate) -> Option<Uuid> {
        let r = update.relationship.as_ref()?;
        let resource = r.resource.as_ref()?;
        let id: Uuid = resource.object_id.parse().ok()?;
        match resource.object_type.as_str() {
            tuple::WORKSPACE => Some(id),
            tuple::ROLE => self.workspace_of(id, Kind::Role).await,
            tuple::CHANNEL => {
                // A channel's own `workspace` relationship names it.
                if r.relation == "workspace"
                    && let Some(ws) = r
                        .subject
                        .as_ref()
                        .and_then(|s| s.object.as_ref())
                        .filter(|o| o.object_type == tuple::WORKSPACE)
                        .and_then(|o| o.object_id.parse().ok())
                {
                    self.places.insert(id, ws);
                    return Some(ws);
                }
                // A thread's `parent` (9.3): where its parent is.
                if r.relation == "parent"
                    && let Some(parent) = r
                        .subject
                        .as_ref()
                        .and_then(|s| s.object.as_ref())
                        .filter(|o| o.object_type == tuple::CHANNEL)
                        .and_then(|o| o.object_id.parse().ok())
                {
                    let ws = self.workspace_of(parent, Kind::Channel).await?;
                    self.places.insert(id, ws);
                    return Some(ws);
                }
                self.workspace_of(id, Kind::Channel).await
            }
            _ => None,
        }
    }

    /// A role's or channel's workspace, from Postgres (then remembered).
    async fn workspace_of(&self, id: Uuid, kind: Kind) -> Option<Uuid> {
        if let Some(ws) = self.places.get(&id) {
            return Some(ws);
        }
        let found = match kind {
            Kind::Role => {
                sqlx::query_scalar!("SELECT workspace_id FROM access.roles WHERE id = $1", id)
                    .fetch_optional(&self.pool)
                    .await
            }
            Kind::Channel => {
                sqlx::query_scalar!(
                    r#"SELECT workspace_id AS "workspace_id!" FROM access.channel_access WHERE channel_id = $1
                       UNION ALL
                       SELECT workspace_id FROM access.channel_mutes WHERE channel_id = $1
                       LIMIT 1"#,
                    id
                )
                .fetch_optional(&self.pool)
                .await
            }
        };
        match found {
            Ok(Some(ws)) => {
                self.places.insert(id, ws);
                Some(ws)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!(error = %e, "authz watch: couldn't place a change; dropping every cached decision");
                None
            }
        }
    }

    async fn handle(&self, response: &WatchResponse) {
        let token = response.changes_through.as_ref().map(|t| t.token.clone());
        let mut places = HashSet::new();
        for update in &response.updates {
            let place = self.place(update).await;
            if let Some(end) = update
                .relationship
                .as_ref()
                .and_then(|r| r.optional_expires_at.as_ref())
            {
                let end_ms = end.seconds.saturating_mul(1000) + i64::from(end.nanos / 1_000_000);
                self.live.ends_at(place, end_ms);
            }
            places.insert(place);
        }
        if response.schema_updated {
            places.insert(None);
        }
        if places.contains(&None) {
            self.live.changed_everywhere(token);
        } else {
            for ws in places.into_iter().flatten() {
                self.live.changed(ws, token.clone());
            }
        }
        // After the changes it carries: nothing up to here is still to come.
        if response.is_checkpoint && self.ends_loaded {
            self.live.caught_up();
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Role,
    Channel,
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
                Ok(Ok(())) => self.ends_loaded = false,
            }
        }
        if !self.ends_loaded {
            // After opening: an end stored from now on reaches Watch too.
            match self.load_ends().await {
                Ok(_) => self.ends_loaded = true,
                Err(e) => {
                    tracing::warn!(error = %e, "authz watch: couldn't load when relationships end; will retry")
                }
            }
        }
        self.live.pass_all_ends();
        let Some(stream) = self.stream.as_mut() else {
            return Pace::Now;
        };
        let next = match tokio::time::timeout(IDLE, stream.message()).await {
            Err(_) => return Pace::Now,
            Ok(next) => next,
        };
        match next {
            Ok(Some(response)) => {
                self.handle(&response).await;
                if let Some(at) = response.changes_through.as_ref() {
                    self.at = Some(at.token.clone());
                    if let Err(e) = self.save(&at.token).await {
                        tracing::warn!(error = %e, "authz watch: couldn't save where it is");
                    }
                }
                Pace::Now
            }
            Ok(None) | Err(_) => {
                // The stream ended (SpiceDB restarted, the connection
                // dropped): open it again from where it got to.
                self.stream = None;
                Pace::After(Duration::from_millis(200))
            }
        }
    }
}
