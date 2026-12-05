//! SpiceDB itself (ADR 028), every call through the kernel's circuit breaker
//! and timed. [`Sink`] (where the relay writes) and [`Checker`] (what the
//! authorizer asks) are ports so tests can make SpiceDB fail on cue.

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

/// SpiceDB over gRPC with the preshared key.
#[derive(Clone)]
pub struct SpiceDb {
    clients: Clients,
    breaker: Breaker,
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
        Self { clients, breaker }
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
        self.call("read", async move {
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

    /// The channels `principal` can `permission` (search's filter, 12.2).
    ///
    /// # Errors
    /// SpiceDB failed or is unreachable.
    pub async fn channels(
        &self,
        principal: Uuid,
        permission: ChannelPermission,
    ) -> Result<Vec<Uuid>, String> {
        let mut c = self.clients.permissions.clone();
        self.call("lookup", async move {
            let mut stream = c
                .lookup_resources(LookupResourcesRequest {
                    consistency: Some(minimize_latency()),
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
                .call(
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
