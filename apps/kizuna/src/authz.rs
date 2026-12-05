//! Permissions in the running server (slice 2.9; ADR 028): SpiceDB's schema
//! at `kizuna migrate`, and the operators' commands.
//!
//! - `kizuna migrate` loads `contracts/authz/schema.zed` into SpiceDB after
//!   the database migrations.
//! - On the admin listener (loopback only; every call logged):
//!   `GET /opsz/authz` (where the relay and reconcile stand),
//!   `POST /opsz/authz/check` (one decision, through the node's own cache,
//!   saying where it came from), `POST /opsz/authz/reconcile` and
//!   `POST /opsz/authz/rebuild`. `kizuna authz status | check | reconcile |
//!   rebuild` call them.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use kizuna_config::SpiceDbConfig;
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_kernel::{BreakerConfig, Kernel};
use kizuna_module_access::{Access, FactSource, Resource, SpiceDb};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How long `kizuna migrate` keeps trying to reach SpiceDB.
const SCHEMA_CONNECT_FOR: Duration = Duration::from_secs(60);
/// How often the reconcile runs in the background.
pub const RECONCILE_EVERY: Duration = Duration::from_secs(6 * 3600);

/// SpiceDB for the access module, behind the `spicedb` breaker.
pub fn spicedb(cfg: &SpiceDbConfig, kernel: &Kernel) -> Result<SpiceDb> {
    let breaker = kernel.breaker(
        "spicedb",
        BreakerConfig {
            failures_to_open: 3,
            open_for: Duration::from_secs(1),
            call_timeout: Duration::from_millis(500),
        },
    );
    SpiceDb::connect(&cfg.endpoint, cfg.preshared_key.expose(), breaker).map_err(anyhow::Error::msg)
}

/// `kizuna migrate`: loads the schema (safe to run again).
pub async fn load_schema(cfg: &SpiceDbConfig) -> Result<()> {
    let kernel = Kernel::start();
    let spicedb = spicedb(cfg, &kernel)?;
    let started = Instant::now();
    loop {
        match spicedb.write_schema().await {
            Ok(()) => break,
            Err(err) if started.elapsed() < SCHEMA_CONNECT_FOR => {
                tracing::warn!(error = %err, "SpiceDB not reachable yet; retrying");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(err) => bail!("loading the SpiceDB schema: {err}"),
        }
    }
    tracing::info!("SpiceDB schema up to date");
    let _ = kernel.shutdown().run().await;
    Ok(())
}

// ── /opsz/authz ───────────────────────────────────────────────────────────

pub const STATUS_PATH: &str = "/opsz/authz";
const CHECK_PATH: &str = "/opsz/authz/check";
const RECONCILE_PATH: &str = "/opsz/authz/reconcile";
const REBUILD_PATH: &str = "/opsz/authz/rebuild";

#[derive(Debug, Serialize, Deserialize)]
pub struct StatusView {
    pub pending: i64,
    pub oldest_pending_secs: Option<i64>,
    pub last_reconcile_ms: Option<i64>,
    pub last_reconcile_fixed: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckRequest {
    pub principal: String,
    /// A capability (workspace) or channel permission name.
    pub permission: String,
    /// `workspace:<id>` or `channel:<id>`.
    pub resource: String,
    /// A channel's workspace (none for DMs).
    pub workspace: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckAnswer {
    pub allowed: bool,
    /// Where the answer came from: cache, spicedb, stale, revoked, unavailable.
    pub source: String,
    /// Everything the principal may do there.
    pub may: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReportView {
    pub compared: usize,
    pub busy: usize,
    pub expected: usize,
    pub touched: usize,
    pub deleted: usize,
}

impl From<kizuna_module_access::Report> for ReportView {
    fn from(r: kizuna_module_access::Report) -> Self {
        Self {
            compared: r.compared,
            busy: r.busy,
            expected: r.expected,
            touched: r.touched,
            deleted: r.deleted,
        }
    }
}

type Failure = (StatusCode, String);

fn failed(e: &kizuna_module_access::Error) -> Failure {
    (StatusCode::SERVICE_UNAVAILABLE, e.to_string())
}

/// What the permission routes work with: access, and the other modules'
/// relationships for a reconcile or rebuild.
#[derive(Clone)]
pub struct Authz {
    pub access: Access,
    pub facts: std::sync::Arc<dyn FactSource>,
}

/// The admin listener's permission routes.
pub fn router(authz: Authz) -> Router {
    Router::new()
        .route(STATUS_PATH, get(status))
        .route(CHECK_PATH, post(check))
        .route(RECONCILE_PATH, post(reconcile))
        .route(REBUILD_PATH, post(rebuild))
        .with_state(authz)
}

async fn status(
    State(Authz { access, .. }): State<Authz>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<StatusView>, Failure> {
    tracing::debug!(peer = %peer, path = STATUS_PATH, "operator read the permission status");
    let s = access.status().await.map_err(|e| failed(&e))?;
    Ok(Json(StatusView {
        pending: s.pending,
        oldest_pending_secs: s.oldest_pending_secs,
        last_reconcile_ms: s.last_reconcile_ms,
        last_reconcile_fixed: s.last_reconcile_fixed,
    }))
}

/// `workspace:<id>` / `channel:<id>` with the permission's name.
fn question(req: &CheckRequest) -> Result<(Resource, Vec<&'static str>, bool), String> {
    let workspace = req
        .workspace
        .as_deref()
        .map(|w| {
            w.parse::<Uuid>()
                .map_err(|_| format!("{w} is not a workspace id"))
        })
        .transpose()?;
    let (kind, id) = req
        .resource
        .split_once(':')
        .ok_or("the resource is workspace:<id> or channel:<id>")?;
    let id: Uuid = id.parse().map_err(|_| format!("{id} is not an id"))?;
    match kind {
        "workspace" => {
            let cap = Capability::from_name(&req.permission).ok_or_else(|| {
                format!(
                    "{} is not a workspace capability ({})",
                    req.permission,
                    Capability::ALL.map(Capability::name).join(", ")
                )
            })?;
            Ok((Resource::Workspace(id), vec![cap.name()], true))
        }
        "channel" => {
            let p = ChannelPermission::from_name(&req.permission).ok_or_else(|| {
                format!(
                    "{} is not a channel permission ({})",
                    req.permission,
                    ChannelPermission::ALL
                        .map(ChannelPermission::name)
                        .join(", ")
                )
            })?;
            let resource = Resource::Channel {
                workspace,
                channel: id,
            };
            Ok((resource, vec![p.name()], false))
        }
        other => Err(format!("{other} is not workspace or channel")),
    }
}

async fn check(
    State(Authz { access, .. }): State<Authz>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<CheckRequest>,
) -> Result<Json<CheckAnswer>, Failure> {
    let (resource, asked, workspace) = question(&req).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let principal: Uuid = req.principal.parse().map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            format!("{} is not a principal id", req.principal),
        )
    })?;
    let d = access.authorizer().decide(principal, resource).await;
    let may: Vec<String> = if workspace {
        d.capabilities()
            .iter()
            .map(|c| c.name().to_owned())
            .collect()
    } else {
        d.permissions()
            .iter()
            .map(|p| p.name().to_owned())
            .collect()
    };
    let allowed = asked.iter().all(|a| may.iter().any(|m| m == a));
    tracing::info!(peer = %peer, principal = %req.principal, resource = %req.resource,
        permission = %req.permission, allowed, source = d.source.as_str(), "operator checked a permission");
    Ok(Json(CheckAnswer {
        allowed,
        source: d.source.as_str().to_owned(),
        may,
    }))
}

async fn reconcile(
    State(authz): State<Authz>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<ReportView>, Failure> {
    tracing::warn!(peer = %peer, "operator started a reconcile");
    let r = authz
        .access
        .reconcile(authz.facts.as_ref())
        .await
        .map_err(|e| failed(&e))?;
    Ok(Json(r.into()))
}

async fn rebuild(
    State(authz): State<Authz>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<ReportView>, Failure> {
    tracing::warn!(peer = %peer, "operator started a SpiceDB rebuild");
    let r = authz
        .access
        .rebuild(authz.facts.as_ref(), Duration::from_secs(30))
        .await
        .map_err(|e| failed(&e))?;
    Ok(Json(r.into()))
}

// ── kizuna authz … ────────────────────────────────────────────────────────

fn client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(timeout)
        .no_proxy()
        .build()
        .context("building HTTP client")
}

async fn answer<T: for<'de> Deserialize<'de>>(response: reqwest::Response, url: &str) -> Result<T> {
    let status = response.status();
    if !status.is_success() {
        let why = response.text().await.unwrap_or_default();
        bail!("{url} answered {status}: {why}");
    }
    response
        .json()
        .await
        .with_context(|| format!("decoding {url}"))
}

fn unreachable(admin: SocketAddr) -> String {
    format!("no kizuna node at {admin} (is `kizuna serve` running here? set --admin)")
}

/// `kizuna authz status`. `Ok(false)` while changes wait for SpiceDB for
/// over a minute.
pub async fn print_status(admin: SocketAddr) -> Result<bool> {
    let url = format!("http://{admin}{STATUS_PATH}");
    let response = client(Duration::from_secs(5))?
        .get(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?;
    let s: StatusView = answer(response, &url).await?;
    println!("{}", render_status(&s));
    Ok(s.oldest_pending_secs.is_none_or(|secs| secs < 60))
}

fn render_status(s: &StatusView) -> String {
    let relay = match (s.pending, s.oldest_pending_secs) {
        (0, _) => "SpiceDB has every change".to_owned(),
        (n, Some(secs)) => format!("{n} change(s) waiting for SpiceDB, the oldest for {secs} s"),
        (n, None) => format!("{n} change(s) waiting for SpiceDB"),
    };
    let reconcile = match (s.last_reconcile_ms, s.last_reconcile_fixed) {
        (Some(ms), Some(fixed)) => format!("last reconcile at {ms} (Unix ms), {fixed} repaired"),
        _ => "no reconcile yet".to_owned(),
    };
    format!("relay: {relay}\nreconcile: {reconcile}")
}

/// `kizuna authz check`: `Ok(true)` (exit 0) if allowed.
pub async fn check_once(admin: SocketAddr, req: &CheckRequest) -> Result<bool> {
    let url = format!("http://{admin}{CHECK_PATH}");
    let response = client(Duration::from_secs(5))?
        .post(&url)
        .json(req)
        .send()
        .await
        .with_context(|| unreachable(admin))?;
    let a: CheckAnswer = answer(response, &url).await?;
    println!(
        "{} ({})\nmay: {}",
        if a.allowed { "allowed" } else { "denied" },
        a.source,
        if a.may.is_empty() {
            "nothing".to_owned()
        } else {
            a.may.join(", ")
        }
    );
    Ok(a.allowed)
}

/// `kizuna authz reconcile` / `rebuild`: `Ok(true)` if nothing needed repair
/// (reconcile) or it finished (rebuild).
pub async fn repair(admin: SocketAddr, rebuild: bool) -> Result<bool> {
    let path = if rebuild {
        REBUILD_PATH
    } else {
        RECONCILE_PATH
    };
    let url = format!("http://{admin}{path}");
    let response = client(Duration::from_secs(120))?
        .post(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?;
    let r: ReportView = answer(response, &url).await?;
    println!(
        "compared {} aggregate(s) ({} busy, skipped), {} relationship(s) expected: {} written, {} deleted",
        r.compared, r.busy, r.expected, r.touched, r.deleted
    );
    Ok(rebuild || r.touched + r.deleted == 0)
}

/// [`unreachable_access`] with no other facts, for route tests.
#[cfg(test)]
pub fn unreachable_authz() -> Authz {
    Authz {
        access: unreachable_access(),
        facts: std::sync::Arc::new(kizuna_module_access::NoFacts),
    }
}

/// A pool that reaches nothing (Postgres on a closed port), for tests.
#[cfg(test)]
pub fn unreachable_access_pool() -> sqlx::PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://kizuna@127.0.0.1:1/none")
        .expect("a URL")
}

/// An Access that reaches nothing (Postgres and SpiceDB on closed ports),
/// for route tests: every decision is denied.
#[cfg(test)]
pub fn unreachable_access() -> Access {
    access_without_spicedb(unreachable_access_pool())
}

/// An Access on `pool` whose SpiceDB is on a closed port: changes reach the
/// outbox and stay there.
#[cfg(test)]
pub fn access_without_spicedb(pool: sqlx::PgPool) -> Access {
    let kernel = Kernel::start();
    let spicedb = SpiceDb::connect(
        "http://127.0.0.1:1",
        "test",
        kernel.breaker("spicedb", BreakerConfig::default()),
    )
    .expect("an endpoint");
    Access::new(pool, spicedb, kizuna_module_access::CacheConfig::default())
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt as _;

    use super::*;

    #[tokio::test]
    async fn a_check_the_node_cannot_answer_is_denied() {
        let body = serde_json::json!({
            "principal": Uuid::now_v7().to_string(),
            "permission": "ban_members",
            "resource": format!("workspace:{}", Uuid::now_v7()),
        });
        let request = Request::post(CHECK_PATH)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50_000))))
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = router(unreachable_authz()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let answer: CheckAnswer =
            serde_json::from_slice(&to_bytes(response.into_body(), 1 << 16).await.unwrap())
                .unwrap();
        assert!(!answer.allowed);
        assert_eq!(answer.source, "unavailable");
        assert!(answer.may.is_empty());
    }

    fn req(permission: &str, resource: &str) -> CheckRequest {
        CheckRequest {
            principal: Uuid::nil().to_string(),
            permission: permission.into(),
            resource: resource.into(),
            workspace: None,
        }
    }

    #[test]
    fn questions_are_read_as_written() {
        let id = Uuid::now_v7();
        let (r, asked, ws) = question(&req("ban_members", &format!("workspace:{id}"))).unwrap();
        assert_eq!(
            (r, asked, ws),
            (Resource::Workspace(id), vec!["ban_members"], true)
        );
        let (r, _, ws) = question(&req("post", &format!("channel:{id}"))).unwrap();
        assert!(!ws);
        assert_eq!(r.aggregate(), id, "a DM is its own aggregate");
        assert!(question(&req("post", &format!("workspace:{id}"))).is_err());
        assert!(question(&req("ban_members", &format!("channel:{id}"))).is_err());
        assert!(question(&req("post", "channel:nope")).is_err());
        assert!(question(&req("post", "room:x")).is_err());
    }

    #[test]
    fn the_status_reads_plainly() {
        let s = StatusView {
            pending: 3,
            oldest_pending_secs: Some(4),
            last_reconcile_ms: None,
            last_reconcile_fixed: None,
        };
        assert_eq!(
            render_status(&s),
            "relay: 3 change(s) waiting for SpiceDB, the oldest for 4 s\nreconcile: no reconcile yet"
        );
    }
}
