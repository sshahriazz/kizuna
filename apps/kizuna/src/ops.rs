//! The operators' view of a running node (slice 2.1; docs/02 §13):
//! `/opsz` on the admin listener, and `kizuna ops tree`, which reads it.
//!
//! The admin listener is loopback-only (config refuses anything else), so
//! only someone on the machine, or in the container (`docker exec … kizuna
//! ops tree`), can read it; every read is logged. It works while
//! OpenObserve is down: it reads the kernel's in-process state.
//!
//! Slice 2.9 adds permissions: `/opsz/authz…` (`kizuna authz`, see
//! [`crate::authz`]).
//!
//! Slice 2.3 adds the gateway's sessions: `GET /opsz/sessions` (`kizuna ops
//! sessions`) and `POST /opsz/sessions/{id}/close` (`kizuna ops
//! close-session`, which makes that app reconnect).
//!
//! Slice 2.6 adds chaos tooling, served only with `[server] chaos = true`
//! (dev and staging; config refuses it in prod), else not found:
//! `POST /opsz/tasks/{name}/kill` (`kizuna ops kill-task`) fails a
//! long-lived task as a panic would, and `POST /opsz/sessions/{id}/kill`
//! (`kizuna ops kill-session`) drops a session with no close frame. Each is
//! logged as a warning with the caller's address (the audit record until
//! the audit foundation, slice 3.5). `tools/chaos` drives them.
//!
//! `/opsz` is the kernel's [`OpsTree`] as JSON. It is not a public contract:
//! only the `kizuna` binary reads it, and the CLI in the container is the
//! same build as the server in it.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use kizuna_kernel::tree::{BreakerInfo, TaskInfo};
use kizuna_kernel::{BreakerState, OpsTree, TaskState, Tree};

use crate::gateway::registry::{SessionInfo, Sessions};

/// The kernel's live state.
pub const OPS_PATH: &str = "/opsz";

/// The gateway's open sessions.
pub const SESSIONS_PATH: &str = "/opsz/sessions";

#[derive(Clone)]
struct OpsState {
    tree: Tree,
    sessions: Sessions,
}

/// The admin listener's routes (with the permission routes, [`crate::authz`]);
/// the chaos routes only with `chaos` (`[server] chaos`).
pub fn router(tree: Tree, sessions: Sessions, authz: crate::authz::Authz, chaos: bool) -> Router {
    let mut routes = Router::new()
        .route(OPS_PATH, get(ops_tree))
        .route(SESSIONS_PATH, get(list_sessions))
        .route("/opsz/sessions/{id}/close", post(close_session));
    if chaos {
        routes = routes
            .route("/opsz/tasks/{name}/kill", post(kill_task))
            .route("/opsz/sessions/{id}/kill", post(kill_session));
    }
    routes
        .with_state(OpsState { tree, sessions })
        .merge(crate::authz::router(authz))
}

async fn ops_tree(
    State(state): State<OpsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Json<OpsTree> {
    // Debug: the container healthcheck reads it every 30 s.
    tracing::debug!(peer = %peer, path = OPS_PATH, "operator read the ops tree");
    Json(state.tree.snapshot())
}

async fn list_sessions(
    State(state): State<OpsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Json<Vec<SessionInfo>> {
    tracing::info!(peer = %peer, path = SESSIONS_PATH, "operator listed the sessions");
    Json(state.sessions.list())
}

async fn close_session(
    State(state): State<OpsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
) -> StatusCode {
    let Ok(id) = uuid::Uuid::parse_str(&id) else {
        return StatusCode::BAD_REQUEST;
    };
    let closed = state.sessions.close(id);
    tracing::warn!(peer = %peer, session = %id, closed, "operator closed a session");
    if closed {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// Chaos tooling: fails task `name` on purpose; its supervisor restarts it.
async fn kill_task(
    State(state): State<OpsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(name): Path<String>,
) -> StatusCode {
    let killed = state.tree.kill(&name);
    tracing::warn!(peer = %peer, task = %name, killed, "chaos: operator killed a task");
    if killed {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// Chaos tooling: drops session `id` with no close frame.
async fn kill_session(
    State(state): State<OpsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
) -> StatusCode {
    let Ok(id) = uuid::Uuid::parse_str(&id) else {
        return StatusCode::BAD_REQUEST;
    };
    let killed = state.sessions.kill(id);
    tracing::warn!(peer = %peer, session = %id, killed, "chaos: operator dropped a session");
    if killed {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

fn admin_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        // Loopback only: never through a proxy from the environment.
        .no_proxy()
        .build()
        .context("building HTTP client")
}

fn unreachable(admin: SocketAddr) -> String {
    format!("no kizuna node at {admin} (is `kizuna serve` running here? set --admin)")
}

/// `kizuna ops sessions`: the node's open sessions, oldest first.
pub async fn print_sessions(admin: SocketAddr, json: bool) -> Result<bool> {
    let url = format!("http://{admin}{SESSIONS_PATH}");
    let sessions: Vec<SessionInfo> = admin_client()?
        .get(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?
        .error_for_status()
        .with_context(|| format!("reading {url}"))?
        .json()
        .await
        .with_context(|| format!("decoding {url}"))?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&sessions).context("encoding the sessions")?
        );
    } else {
        print!("{}", render_sessions(&sessions));
    }
    Ok(true)
}

/// `kizuna ops close-session <id>`: closes one session (its app reconnects).
pub async fn close(admin: SocketAddr, id: &str) -> Result<bool> {
    let url = format!("http://{admin}/opsz/sessions/{id}/close");
    let status = admin_client()?
        .post(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?
        .status();
    match status {
        reqwest::StatusCode::NO_CONTENT => {
            println!("closed session {id}; its app reconnects");
            Ok(true)
        }
        reqwest::StatusCode::NOT_FOUND => {
            println!("no open session {id}");
            Ok(false)
        }
        reqwest::StatusCode::BAD_REQUEST => anyhow::bail!("{id} is not a session id"),
        other => anyhow::bail!("{url} answered {other}"),
    }
}

/// `kizuna ops kill-task <name>` / `kill-session <id>` (chaos tooling): asks
/// the node to fail a task or drop a session on purpose.
pub async fn chaos(admin: SocketAddr, what: Chaos<'_>) -> Result<bool> {
    let (url, done, missing) = match what {
        Chaos::Task(name) => (
            format!("http://{admin}/opsz/tasks/{name}/kill"),
            format!("killed task {name}; its supervisor restarts it"),
            format!("no running task {name} (see `kizuna ops tree`)"),
        ),
        Chaos::Session(id) => (
            format!("http://{admin}/opsz/sessions/{id}/kill"),
            format!("dropped session {id}; its app reconnects"),
            format!("no open session {id}"),
        ),
    };
    let status = admin_client()?
        .post(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?
        .status();
    match status {
        reqwest::StatusCode::NO_CONTENT => {
            println!("{done}");
            Ok(true)
        }
        // Without `[server] chaos = true` the route isn't there at all.
        reqwest::StatusCode::NOT_FOUND => {
            println!("{missing}, or chaos tooling is off on this node ([server] chaos)");
            Ok(false)
        }
        reqwest::StatusCode::BAD_REQUEST => anyhow::bail!("not a session id"),
        other => anyhow::bail!("{url} answered {other}"),
    }
}

/// What [`chaos`] breaks.
#[derive(Debug, Clone, Copy)]
pub enum Chaos<'a> {
    /// A long-lived task, by name (`kizuna ops tree`).
    Task(&'a str),
    /// A session, by id (`kizuna ops sessions`).
    Session(&'a str),
}

/// The sessions as `kizuna ops sessions` prints them.
#[must_use]
pub fn render_sessions(sessions: &[SessionInfo]) -> String {
    let mut out = format!("{} open session(s)\n", sessions.len());
    for s in sessions {
        let _ = writeln!(
            out,
            "  {}  {:<15} {:<12} {:<8} {:<36} open {}",
            s.id,
            s.ip,
            s.client_version,
            s.platform,
            s.principal.as_deref().unwrap_or("signed out"),
            duration(s.age_ms)
        );
    }
    out
}

/// `kizuna ops tree`: reads `/opsz` from the node at `admin` and prints it.
/// `Ok(false)` (exit 1) when a task is down or a breaker is open.
pub async fn print_tree(admin: SocketAddr, json: bool) -> Result<bool> {
    let tree = fetch(admin).await?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&tree).context("encoding the tree")?
        );
    } else {
        print!("{}", render(&tree));
    }
    Ok(healthy(&tree))
}

async fn fetch(admin: SocketAddr) -> Result<OpsTree> {
    let url = format!("http://{admin}{OPS_PATH}");
    let response = admin_client()?
        .get(&url)
        .send()
        .await
        .with_context(|| unreachable(admin))?;
    let response = response
        .error_for_status()
        .with_context(|| format!("reading {url}"))?;
    response
        .json()
        .await
        .with_context(|| format!("decoding {url}"))
}

/// No task down, no breaker open.
fn healthy(tree: &OpsTree) -> bool {
    tree.down().is_empty() && tree.breakers.iter().all(|b| b.state != BreakerState::Open)
}

fn duration(ms: u64) -> String {
    match ms {
        0..1_000 => format!("{ms} ms"),
        1_000..60_000 => format!("{:.1} s", ms as f64 / 1_000.0),
        60_000..3_600_000 => format!("{} min", ms / 60_000),
        _ => format!("{:.1} h", ms as f64 / 3_600_000.0),
    }
}

fn task_state(state: TaskState) -> &'static str {
    match state {
        TaskState::Starting => "starting",
        TaskState::Running => "running",
        TaskState::Restarting => "restarting",
        TaskState::Down => "DOWN",
        TaskState::Stopped => "stopped",
    }
}

fn task_line(out: &mut String, t: &TaskInfo) {
    let _ = write!(
        out,
        "  {:<24} {:<10} restarts {:<4} for {}",
        t.name,
        task_state(t.state),
        t.restarts,
        duration(t.for_ms)
    );
    if let Some(failure) = &t.last_failure {
        let _ = write!(out, "  last failure: {failure}");
    }
    out.push('\n');
}

fn breaker_line(out: &mut String, b: &BreakerInfo) {
    let state = match b.state {
        BreakerState::Open => "OPEN",
        other => other.as_str(),
    };
    let _ = write!(
        out,
        "  {:<24} {:<10} opened {:<4} failures in a row {}",
        b.name, state, b.opened, b.consecutive_failures
    );
    if let Some(ms) = b.retry_in_ms {
        let _ = write!(out, "  next try in {}", duration(ms));
    }
    out.push('\n');
}

/// The tree as `kizuna ops tree` prints it.
pub fn render(tree: &OpsTree) -> String {
    let mut out = String::new();
    let none = |out: &mut String| out.push_str("  (none)\n");

    out.push_str("tasks\n");
    if tree.tasks.is_empty() {
        none(&mut out);
    }
    for t in &tree.tasks {
        task_line(&mut out, t);
    }

    out.push_str("breakers\n");
    if tree.breakers.is_empty() {
        none(&mut out);
    }
    for b in &tree.breakers {
        breaker_line(&mut out, b);
    }

    out.push_str("queues\n");
    if tree.queues.is_empty() {
        none(&mut out);
    }
    for q in &tree.queues {
        let _ = writeln!(
            out,
            "  {:<24} {}/{} queued  rejected {}",
            q.name, q.depth, q.capacity, q.rejected
        );
    }

    out.push_str("hubs\n");
    if tree.hubs.is_empty() {
        none(&mut out);
    }
    for h in &tree.hubs {
        let _ = writeln!(
            out,
            "  {:<24} {} topics  {} subscribers  delivered {}  dropped {}",
            h.name, h.topics, h.subscribers, h.delivered, h.dropped
        );
    }

    let down = tree.down();
    let open: Vec<&str> = tree
        .breakers
        .iter()
        .filter(|b| b.state == BreakerState::Open)
        .map(|b| b.name.as_str())
        .collect();
    if down.is_empty() && open.is_empty() {
        out.push_str("\nall tasks up, all breakers closed\n");
    } else {
        out.push('\n');
        if !down.is_empty() {
            let names: Vec<&str> = down.iter().map(|t| t.name.as_str()).collect();
            let _ = writeln!(
                out,
                "DOWN (past the restart limit; restart the node): {}",
                names.join(", ")
            );
        }
        if !open.is_empty() {
            let _ = writeln!(
                out,
                "breaker open (dependency failing; calls fail fast): {}",
                open.join(", ")
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use kizuna_kernel::tree::QueueInfo;
    use tower::ServiceExt;

    fn sample() -> OpsTree {
        OpsTree {
            tasks: vec![
                TaskInfo {
                    name: "health.probes".into(),
                    state: TaskState::Running,
                    restarts: 2,
                    last_failure: Some("index out of bounds".into()),
                    for_ms: 12_300,
                },
                TaskInfo {
                    name: "outbox.relay".into(),
                    state: TaskState::Down,
                    restarts: 5,
                    last_failure: None,
                    for_ms: 90_000,
                },
            ],
            queues: vec![QueueInfo {
                name: "search.index".into(),
                depth: 3,
                capacity: 1024,
                rejected: 0,
            }],
            breakers: vec![
                BreakerInfo {
                    name: "postgres".into(),
                    state: BreakerState::Closed,
                    consecutive_failures: 0,
                    opened: 1,
                    retry_in_ms: None,
                },
                BreakerInfo {
                    name: "nats".into(),
                    state: BreakerState::Open,
                    consecutive_failures: 3,
                    opened: 2,
                    retry_in_ms: Some(400),
                },
            ],
            hubs: vec![],
        }
    }

    #[test]
    fn the_tree_prints_every_part_and_what_needs_attention() {
        assert_eq!(
            render(&sample()),
            "\
tasks
  health.probes            running    restarts 2    for 12.3 s  last failure: index out of bounds
  outbox.relay             DOWN       restarts 5    for 1 min
breakers
  postgres                 closed     opened 1    failures in a row 0
  nats                     OPEN       opened 2    failures in a row 3  next try in 400 ms
queues
  search.index             3/1024 queued  rejected 0
hubs
  (none)

DOWN (past the restart limit; restart the node): outbox.relay
breaker open (dependency failing; calls fail fast): nats
"
        );
        assert!(!healthy(&sample()));
    }

    #[test]
    fn a_quiet_tree_says_so() {
        let tree = OpsTree::default();
        assert!(render(&tree).ends_with("\nall tasks up, all breakers closed\n"));
        assert!(healthy(&tree));
    }

    #[tokio::test]
    async fn opsz_serves_the_kernels_tree() {
        let kernel = kizuna_kernel::Kernel::start();
        let _postgres = kernel.breaker("postgres", kizuna_kernel::BreakerConfig::default());
        let request = Request::get(OPS_PATH)
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50_000))))
            .body(Body::empty())
            .unwrap();
        let response = router(
            kernel.tree().clone(),
            Sessions::default(),
            crate::authz::unreachable_authz(),
            false,
        )
        .oneshot(request)
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let tree: OpsTree = serde_json::from_slice(&body).unwrap();
        assert_eq!(tree.breakers[0].name, "postgres");
        assert_eq!(tree.breakers[0].state, BreakerState::Closed);
    }

    #[tokio::test]
    async fn operators_list_and_close_sessions() {
        let kernel = kizuna_kernel::Kernel::start();
        let sessions = Sessions::default();
        let (registered, mut closed) =
            sessions.register("203.0.113.9".parse().unwrap(), "0.1.0", "macos", None);
        let app = router(
            kernel.tree().clone(),
            sessions.clone(),
            crate::authz::unreachable_authz(),
            false,
        );
        let peer = ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50_000)));
        let call = |method: &str, path: String| {
            Request::builder()
                .method(method)
                .uri(path)
                .extension(peer)
                .body(Body::empty())
                .unwrap()
        };

        let response = app
            .clone()
            .oneshot(call("GET", SESSIONS_PATH.to_owned()))
            .await
            .unwrap();
        let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let list: Vec<SessionInfo> = serde_json::from_slice(&body).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].ip.as_str(), list[0].platform.as_str()),
            ("203.0.113.9", "macos")
        );
        assert!(render_sessions(&list).starts_with("1 open session(s)\n"));

        let close = |id: String| call("POST", format!("/opsz/sessions/{id}/close"));
        let status = |r: axum::response::Response| r.status();
        let id = registered.id().to_string();
        assert_eq!(
            status(app.clone().oneshot(close(id.clone())).await.unwrap()),
            StatusCode::NO_CONTENT
        );
        assert!(closed.closed.try_recv().is_ok(), "the session was told");
        assert_eq!(
            status(app.clone().oneshot(close(id)).await.unwrap()),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            status(app.oneshot(close("nope".into())).await.unwrap()),
            StatusCode::BAD_REQUEST
        );
    }

    /// Never turns; killing it is the test.
    struct Idle;

    impl kizuna_kernel::LongLived for Idle {
        async fn step(&mut self) -> kizuna_kernel::Pace {
            kizuna_kernel::Pace::After(Duration::from_secs(3600))
        }
    }

    #[tokio::test]
    async fn chaos_routes_exist_only_when_asked_for_and_kill_what_they_name() {
        let kernel = kizuna_kernel::Kernel::start();
        kernel
            .supervise(kizuna_kernel::TaskSpec::new("test.idle"), || Idle)
            .await;
        let sessions = Sessions::default();
        let (registered, mut signals) =
            sessions.register("203.0.113.9".parse().unwrap(), "0.1.0", "macos", None);
        let peer = ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50_000)));
        let post = |path: String| {
            Request::post(path)
                .extension(peer)
                .body(Body::empty())
                .unwrap()
        };
        let app = |chaos| {
            router(
                kernel.tree().clone(),
                sessions.clone(),
                crate::authz::unreachable_authz(),
                chaos,
            )
        };
        let id = registered.id().to_string();
        let status = |r: axum::response::Response| r.status();

        // Off (the default): the routes aren't there.
        for path in [
            "/opsz/tasks/test.idle/kill".to_owned(),
            format!("/opsz/sessions/{id}/kill"),
        ] {
            assert_eq!(
                status(app(false).oneshot(post(path)).await.unwrap()),
                StatusCode::NOT_FOUND
            );
        }
        assert!(signals.closed.try_recv().is_err(), "nothing happened");

        // On: each kills what it names, once.
        let kill_task = |name: &str| post(format!("/opsz/tasks/{name}/kill"));
        while kernel.tree().snapshot().tasks[0].state != TaskState::Running {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(
            status(app(true).oneshot(kill_task("test.idle")).await.unwrap()),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            status(app(true).oneshot(kill_task("test.nobody")).await.unwrap()),
            StatusCode::NOT_FOUND
        );
        let kill_session = |id: &str| post(format!("/opsz/sessions/{id}/kill"));
        assert_eq!(
            status(app(true).oneshot(kill_session(&id)).await.unwrap()),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            signals.closed.try_recv(),
            Ok(crate::gateway::registry::Ending::Drop)
        );
        assert_eq!(
            status(app(true).oneshot(kill_session(&id)).await.unwrap()),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            status(app(true).oneshot(kill_session("nope")).await.unwrap()),
            StatusCode::BAD_REQUEST
        );
        kernel.shutdown().run().await;
    }
}
