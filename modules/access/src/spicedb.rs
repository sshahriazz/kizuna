//! SpiceDB itself (ADR 028), every call through the kernel's circuit breaker
//! and timed. [`Sink`] (where the relay writes) and [`Checker`] (what the
//! authorizer asks) are ports so tests can make SpiceDB fail on cue.
//!
//! **Reads take turns.** Checks, lookups and relationship reads wait for one
//! of [`READS_IN_FLIGHT`] places before they go to SpiceDB, first come first
//! served. SpiceDB doesn't queue: when its connection pool or memory budget
//! runs out it refuses at once (`ResourceExhausted`), and a call cut off by
//! the breaker's timeout has already cost it the work. Unpaced, 5,000
//! sessions connecting at once sent ~14,500 checks together; 45 were
//! answered (Loadgen, 2026-12-06). Paced, SpiceDB works through them at the
//! rate it can. A read that waits longer than [`READ_WAIT`] is answered
//! "busy": not an outage (SpiceDB is working), so not counted by the
//! breaker, and not cached. Writes (the relay, the schema) and Watch's
//! revision don't wait: they are few and must not queue behind a burst.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use kizuna_contract_authz::spicedb::{
    self, CheckBulkPermissionsRequest, CheckBulkPermissionsRequestItem, CheckPermissionRequest,
    LookupPermissionship, LookupResourcesRequest, ReadRelationshipsRequest, RelationshipFilter,
    RelationshipUpdate, WriteRelationshipsRequest, WriteSchemaRequest,
    check_bulk_permissions_pair::Response, check_permission_response::Permissionship,
};
use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_authz::{
    Bearer, Capability, ChannelPermission, Clients, SCHEMA, at_least_as_fresh, fully_consistent,
    object, subject,
};
use kizuna_kernel::Breaker;
use tokio::sync::Semaphore;
use tonic::transport::{ClientTlsConfig, Endpoint};
use uuid::Uuid;

use crate::{Resource, metrics};

/// Where the relay writes relationship changes.
pub trait Sink: Send + Sync + 'static {
    /// Applies `updates` atomically; returns SpiceDB's revision after them.
    fn write(&self, updates: Vec<RelationshipUpdate>) -> BoxFuture<'_, Result<String, String>>;
}

/// What the authorizer asks.
pub trait Checker: Send + Sync + 'static {
    /// Which permissions `principal` has on `resource`: bit `i` for
    /// [`Capability::ALL`]`[i]` (a workspace) or [`ChannelPermission::ALL`]`[i]`
    /// (a channel). Reads at least as fresh as `token` when given.
    fn permissions(
        &self,
        principal: Uuid,
        resource: Resource,
        token: Option<String>,
    ) -> BoxFuture<'_, Result<u16, String>>;
}

/// How many reads go to SpiceDB at once: twice its read connection pool
/// (4 on dev and prod, `deploy/dokploy/kizuna-authz.compose.yml`), so each
/// connection has the next request ready while it answers one.
pub const READS_IN_FLIGHT: usize = 8;

/// How long a read waits for its turn before it is answered "busy". Short
/// enough that the person is still there; long enough to ride out a burst.
pub const READ_WAIT: Duration = Duration::from_secs(2);

/// SpiceDB over gRPC with the preshared key.
#[derive(Clone)]
pub struct SpiceDb {
    clients: Clients,
    breaker: Breaker,
    reads: Turns,
}

/// Places in line to SpiceDB, first come first served (module doc).
#[derive(Clone)]
struct Turns {
    places: Arc<Semaphore>,
    wait: Duration,
}

impl Turns {
    fn new(places: usize, wait: Duration) -> Self {
        Self {
            places: Arc::new(Semaphore::new(places)),
            wait,
        }
    }

    /// Runs `work` once a place is free, holding it until `work` is done;
    /// `None` if no place frees up within the wait.
    async fn take<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let Ok(Ok(_place)) = tokio::time::timeout(self.wait, self.places.acquire()).await else {
            return None;
        };
        Some(work.await)
    }
}

fn minimize_latency() -> spicedb::Consistency {
    spicedb::Consistency {
        requirement: Some(spicedb::consistency::Requirement::MinimizeLatency(true)),
    }
}

/// SpiceDB unreachable, overloaded or failing, rather than answering.
fn is_outage(s: &tonic::Status) -> bool {
    use tonic::Code;
    matches!(
        s.code(),
        Code::Unavailable
            | Code::DeadlineExceeded
            | Code::Unknown
            | Code::Internal
            | Code::ResourceExhausted
            | Code::Aborted
            | Code::Cancelled
            | Code::DataLoss
    )
}

fn status(s: &tonic::Status) -> String {
    format!("{:?}: {}", s.code(), s.message())
}

impl SpiceDb {
    #[must_use]
    pub fn new(clients: Clients, breaker: Breaker) -> Self {
        Self {
            clients,
            breaker,
            reads: Turns::new(READS_IN_FLIGHT, READ_WAIT),
        }
    }

    /// The same client with `in_flight` reads at once, each waiting at most
    /// `wait` for its turn (tests; the defaults fit dev and prod).
    #[must_use]
    pub fn with_reads(mut self, in_flight: usize, wait: Duration) -> Self {
        self.reads = Turns::new(in_flight, wait);
        self
    }

    /// Connects lazily to `endpoint` (`http://` or `https://`): building it
    /// never waits for SpiceDB.
    ///
    /// # Errors
    /// A bad endpoint or key.
    pub fn connect(endpoint: &str, preshared_key: &str, breaker: Breaker) -> Result<Self, String> {
        let mut e = Endpoint::from_shared(endpoint.to_owned())
            .map_err(|e| format!("[spicedb] endpoint: {e}"))?
            .connect_timeout(Duration::from_secs(2));
        if endpoint.starts_with("https://") {
            e = e
                .tls_config(ClientTlsConfig::new().with_webpki_roots())
                .map_err(|e| format!("[spicedb] TLS: {e}"))?;
        }
        Ok(Self::new(
            Clients::new(e.connect_lazy(), Bearer::new(preshared_key)?),
            breaker,
        ))
    }

    /// The clients (the Watch loop streams; streams don't go through the
    /// breaker).
    #[must_use]
    pub fn clients(&self) -> &Clients {
        &self.clients
    }

    /// One call through the breaker. Only SpiceDB being unreachable or
    /// failing counts against it; a refusal (no schema yet, an invalid
    /// request, a wrong key) is an answer. Counting refusals once kept the
    /// breaker open on a SpiceDB without its schema, so the rebuild's own
    /// `write_schema` was refused too (2026-12-06 restore drill).
    async fn call<T, F>(&self, name: &'static str, call: F) -> Result<T, String>
    where
        F: Future<Output = Result<T, tonic::Status>>,
    {
        let started = Instant::now();
        let answer = self
            .breaker
            .call(async {
                match call.await {
                    Ok(v) => Ok(Ok(v)),
                    Err(s) if is_outage(&s) => Err(status(&s)),
                    Err(s) => Ok(Err(status(&s))),
                }
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|answered| answered);
        metrics::spicedb_call(name, started.elapsed());
        answer
    }

    /// A read: waits its turn (module doc), then [`Self::call`]. The
    /// breaker's timeout starts only once it goes to SpiceDB.
    async fn read_call<T, F>(&self, name: &'static str, call: F) -> Result<T, String>
    where
        F: Future<Output = Result<T, tonic::Status>>,
    {
        if let Some(answer) = self.reads.take(self.call(name, call)).await {
            return answer;
        }
        metrics::spicedb_busy(name);
        Err(format!(
            "busy: waited {} ms for a turn to ask SpiceDB",
            self.reads.wait.as_millis()
        ))
    }

    /// Loads `schema.zed` (at `kizuna migrate`, and the rebuild).
    ///
    /// # Errors
    /// SpiceDB refused it or is unreachable.
    pub async fn write_schema(&self) -> Result<(), String> {
        let mut c = self.clients.schema.clone();
        self.call("write_schema", async move {
            c.write_schema(WriteSchemaRequest {
                schema: SCHEMA.to_owned(),
            })
            .await
        })
        .await
        .map(drop)
    }

    /// SpiceDB's revision now (where a new Watch starts).
    ///
    /// # Errors
    /// SpiceDB failed or is unreachable.
    pub async fn revision(&self) -> Result<String, String> {
        let mut c = self.clients.permissions.clone();
        let nil = Uuid::nil().to_string();
        let answer = self
            .call("revision", async move {
                c.check_permission(CheckPermissionRequest {
                    consistency: Some(fully_consistent()),
                    resource: Some(object(tuple::WORKSPACE, &nil)),
                    permission: Capability::ManageWorkspace.name().to_owned(),
                    subject: Some(subject(tuple::USER, &nil, "")),
                    ..Default::default()
                })
                .await
            })
            .await?;
        answer
            .into_inner()
            .checked_at
            .map(|t| t.token)
            .ok_or_else(|| "SpiceDB gave no revision".to_owned())
    }

    /// Every relationship matching `filter`, fully consistent (reconcile).
    ///
    /// # Errors
    /// SpiceDB failed or is unreachable.
    pub async fn read(&self, filter: RelationshipFilter) -> Result<Vec<Tuple>, String> {
        let mut c = self.clients.permissions.clone();
        self.read_call("read", async move {
            let mut stream = c
                .read_relationships(ReadRelationshipsRequest {
                    consistency: Some(fully_consistent()),
                    relationship_filter: Some(filter),
                    ..Default::default()
                })
                .await?
                .into_inner();
            let mut out = Vec::new();
            while let Some(r) = stream.message().await? {
                // Anything kizuna doesn't write is left alone.
                if let Some(t) = r.relationship.as_ref().and_then(Tuple::from_relationship) {
                    out.push(t);
                }
            }
            Ok(out)
        })
        .await
    }

    /// The channels `principal` can `permission` (search's filter, 12.2),
    /// at least as fresh as `token` when given.
    ///
    /// # Errors
    /// SpiceDB failed or is unreachable.
    pub async fn channels(
        &self,
        principal: Uuid,
        permission: ChannelPermission,
        token: Option<String>,
    ) -> Result<Vec<Uuid>, String> {
        let mut c = self.clients.permissions.clone();
        self.read_call("lookup", async move {
            let mut stream = c
                .lookup_resources(LookupResourcesRequest {
                    consistency: Some(
                        token
                            .as_deref()
                            .map_or_else(minimize_latency, at_least_as_fresh),
                    ),
                    resource_object_type: tuple::CHANNEL.to_owned(),
                    permission: permission.name().to_owned(),
                    subject: Some(subject(tuple::USER, &principal.to_string(), "")),
                    ..Default::default()
                })
                .await?
                .into_inner();
            let mut out = Vec::new();
            while let Some(r) = stream.message().await? {
                if r.permissionship == LookupPermissionship::HasPermission as i32
                    && let Ok(id) = r.resource_object_id.parse()
                {
                    out.push(id);
                }
            }
            Ok(out)
        })
        .await
    }
}

impl Sink for SpiceDb {
    fn write(&self, updates: Vec<RelationshipUpdate>) -> BoxFuture<'_, Result<String, String>> {
        let mut c = self.clients.permissions.clone();
        Box::pin(async move {
            let answer = self
                .call("write", async move {
                    c.write_relationships(WriteRelationshipsRequest {
                        updates,
                        ..Default::default()
                    })
                    .await
                })
                .await?;
            Ok(answer
                .into_inner()
                .written_at
                .map(|t| t.token)
                .unwrap_or_default())
        })
    }
}

impl Checker for SpiceDb {
    fn permissions(
        &self,
        principal: Uuid,
        resource: Resource,
        token: Option<String>,
    ) -> BoxFuture<'_, Result<u16, String>> {
        let mut c = self.clients.permissions.clone();
        Box::pin(async move {
            let (kind, id, names): (&str, Uuid, Vec<&str>) = match resource {
                Resource::Workspace(ws) => (
                    tuple::WORKSPACE,
                    ws,
                    Capability::ALL.iter().map(|c| c.name()).collect(),
                ),
                Resource::Channel { channel, .. } => (
                    tuple::CHANNEL,
                    channel,
                    ChannelPermission::ALL.iter().map(|p| p.name()).collect(),
                ),
            };
            let (resource, who) = (
                object(kind, &id.to_string()),
                subject(tuple::USER, &principal.to_string(), ""),
            );
            let request = CheckBulkPermissionsRequest {
                consistency: Some(
                    token
                        .as_deref()
                        .map_or_else(minimize_latency, at_least_as_fresh),
                ),
                items: names
                    .iter()
                    .map(|p| CheckBulkPermissionsRequestItem {
                        resource: Some(resource.clone()),
                        permission: (*p).to_owned(),
                        subject: Some(who.clone()),
                        context: None,
                    })
                    .collect(),
                with_tracing: false,
            };
            let answer = self
                .read_call(
                    "check",
                    async move { c.check_bulk_permissions(request).await },
                )
                .await?
                .into_inner();
            if answer.pairs.len() != names.len() {
                return Err(format!(
                    "{} answers to {} checks",
                    answer.pairs.len(),
                    names.len()
                ));
            }
            let mut bits = 0u16;
            for (i, pair) in answer.pairs.into_iter().enumerate() {
                match pair.response {
                    Some(Response::Item(item))
                        if item.permissionship == Permissionship::HasPermission as i32 =>
                    {
                        bits |= 1 << i;
                    }
                    Some(Response::Item(_)) => {}
                    Some(Response::Error(e)) => return Err(e.message),
                    None => return Err("no answer".to_owned()),
                }
            }
            Ok(bits)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Work that takes `ms` and records the most running at once.
    async fn work(open: &AtomicUsize, most: &AtomicUsize, ms: u64) {
        let now = open.fetch_add(1, Ordering::SeqCst) + 1;
        most.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(ms)).await;
        open.fetch_sub(1, Ordering::SeqCst);
    }

    #[tokio::test]
    async fn a_burst_takes_turns_and_every_call_gets_through() {
        let turns = Turns::new(4, Duration::from_secs(5));
        let (open, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let started = Instant::now();
        let done =
            futures_util::future::join_all((0..40).map(|_| turns.take(work(&open, &most, 20))))
                .await;
        assert!(done.iter().all(Option::is_some), "every call had its turn");
        assert_eq!(most.load(Ordering::SeqCst), 4, "never more than 4 at once");
        // 40 calls of 20 ms, 4 at a time: ten rounds.
        assert!(started.elapsed() >= Duration::from_millis(200));
    }

    #[tokio::test]
    async fn a_call_that_waits_too_long_for_its_turn_is_turned_away_unstarted() {
        let turns = Turns::new(1, Duration::from_millis(50));
        let (open, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let started = AtomicUsize::new(0);
        let late = async {
            started.fetch_add(1, Ordering::SeqCst);
        };
        let (first, second) = tokio::join!(turns.take(work(&open, &most, 300)), async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            turns.take(late).await
        });
        assert!(first.is_some());
        assert!(second.is_none(), "no place freed up within 50 ms");
        assert_eq!(started.load(Ordering::SeqCst), 0, "it never ran");
        // The place is free again afterwards.
        assert!(turns.take(async {}).await.is_some());
    }
}
