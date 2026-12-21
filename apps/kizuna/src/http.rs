//! Operational HTTP endpoints: `/livez`, `/readyz` and `/diagz`
//! (contract: kizuna-contract-health), the WebSocket gateway at `/ws`
//! (contract: kizuna-contract-envelope; see `gateway`), signing in under
//! `/v1/identity` (contract: kizuna-contract-identity; module
//! kizuna-module-identity), invite previews at `/v1/invites/{code}`
//! (see `invite_preview`), an invite link's page at `/invite/{code}` (see
//! `invite_page`), and the per-request telemetry middleware.

use std::panic::AssertUnwindSafe;
use std::time::Instant;

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::FutureExt as _;
use kizuna_contract_health::{
    CheckState, DIAG_PATH, DependencyCheck, DeploymentInfo, Diagnostics, LIVE_PATH, ProcessInfo,
    READY_PATH, Readiness, SCHEMA_VERSION, SecretsInfo, TRACE_ID_HEADER, TRACEPARENT_HEADER,
    TelemetryInfo,
};
use kizuna_health::{Monitor, Outcome, ProbeResult};
use kizuna_kernel::Shutdown;
use kizuna_telemetry::ProcessSampler;
use kizuna_telemetry::http::HttpMetrics;
use tracing::Instrument as _;

#[derive(Clone)]
pub struct AppState {
    pub monitor: Monitor,
    pub started: Instant,
    /// `None` when sampling could not start (diagnostics then report no numbers).
    pub process: Option<ProcessSampler>,
    pub telemetry: TelemetryInfo,
    pub metrics: HttpMetrics,
    pub deployment: DeploymentInfo,
    pub secrets: SecretsInfo,
    /// Once it says stopping, `/readyz` answers not ready (draining).
    pub shutdown: Shutdown,
    /// The WebSocket gateway: who may connect, and the open sessions.
    pub gateway: crate::gateway::Gateway,
    /// Signing in, people and sessions.
    pub identity: kizuna_module_identity::Identity,
    /// Creating and listing workspaces (slice 4.1).
    pub workspaces: crate::workspaces::Workspaces,
}

#[cfg(test)]
impl AppState {
    /// State with no process sampling and no telemetry export.
    #[must_use]
    pub fn basic(monitor: Monitor) -> Self {
        Self {
            monitor,
            started: Instant::now(),
            process: None,
            telemetry: TelemetryInfo {
                exporting: false,
                trace_url_template: None,
            },
            metrics: HttpMetrics::new(),
            deployment: DeploymentInfo {
                environment: "test".to_owned(),
                mode: "dev".to_owned(),
            },
            secrets: SecretsInfo::default(),
            shutdown: Shutdown::new(),
            gateway: crate::gateway::Gateway::new(
                crate::gateway::Policy {
                    min_client_version: semver::Version::new(0, 1, 0),
                    release_url: kizuna_config::DEFAULT_RELEASE_URL.to_owned(),
                    app_scheme: kizuna_config::DEFAULT_APP_SCHEME.to_owned(),
                },
                &kizuna_config::GatewayConfig {
                    max_sessions: 100,
                    ip_connects_per_minute: 600,
                    ip_connect_burst: 100,
                    ip_max_sessions: 100,
                    client_ip_header: None,
                },
            ),
            identity: test_identity(),
            workspaces: crate::workspaces::Workspaces::new(
                crate::authz::unreachable_access_pool(),
                test_identity(),
                crate::authz::unreachable_access(),
                kizuna_config::DirectoryConfig {
                    workspace_creation: kizuna_config::WorkspaceCreation::Admins,
                    data_region: "main".to_owned(),
                    discover: kizuna_config::DiscoverConfig::default(),
                },
            ),
        }
    }
}

/// Identity with the fake verifier and a database that isn't there (tests
/// that never reach it).
#[cfg(test)]
#[must_use]
pub fn test_identity() -> kizuna_module_identity::Identity {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("postgres://127.0.0.1:9/none")
        .unwrap_or_else(|e| panic!("lazy pool: {e}"));
    kizuna_module_identity::Identity::new(
        pool,
        std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
        kizuna_module_identity::Settings {
            issuer: kizuna_module_identity::FakeVerifier::ISSUER.to_owned(),
            client_id: "test".to_owned(),
        },
    )
}

pub fn router(state: AppState) -> Router {
    let identity = kizuna_module_identity::http::router(state.identity.clone())
        .merge(crate::invite_preview::router(state.workspaces.clone()))
        .layer(middleware::from_fn_with_state(
            state.gateway.clone(),
            client_ip,
        ));
    Router::new()
        .route(LIVE_PATH, get(live))
        .route(READY_PATH, get(ready))
        .route(DIAG_PATH, get(diagnostics))
        .route(
            kizuna_contract_envelope::WS_PATH,
            get(crate::gateway::upgrade),
        )
        .with_state(state.clone())
        .merge(identity)
        .merge(crate::media_http::router(state.workspaces.clone()))
        .merge(crate::compliance_http::router(
            state.workspaces.clone(),
            state.identity.clone(),
        ))
        .merge(crate::invite_page::router(
            state.gateway.policy().release_url.clone(),
            state.gateway.policy().app_scheme.clone(),
        ))
        .merge(crate::mail::unsubscribe::router(
            state.workspaces.clone(),
            state.gateway.sessions().clone(),
        ))
        // route_layer: runs after routing, so the route template is known.
        .route_layer(middleware::from_fn_with_state(
            state.metrics.clone(),
            observe,
        ))
}

/// Tells the identity routes the client's address (for their rate limits),
/// worked out as the gateway does.
async fn client_ip(
    State(gateway): State<crate::gateway::Gateway>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(ConnectInfo(peer)) = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .copied()
    {
        let ip = gateway.client_ip(peer, request.headers());
        request
            .extensions_mut()
            .insert(kizuna_module_identity::http::ClientIp(ip));
    }
    next.run(request).await
}

/// One span, one log line and one histogram sample per request, all tied to the
/// request's trace; the handler runs under `catch_unwind` and the watchdog. Continues the caller's trace when it sends `traceparent`, and
/// names the trace in the `x-trace-id` response header.
async fn observe(State(metrics): State<HttpMetrics>, request: Request, next: Next) -> Response {
    let method = request.method().as_str().to_owned();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str)
        .to_owned();
    let span = tracing::info_span!(
        "http.request",
        otel.name = %format!("{method} {route}"),
        otel.kind = "server",
        otel.status_code = tracing::field::Empty,
        http.request.method = %method,
        http.route = %route,
        http.response.status_code = tracing::field::Empty,
    );
    {
        let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
        kizuna_telemetry::continue_trace(&span, header(TRACEPARENT_HEADER), header("tracestate"));
    }
    let trace_id = kizuna_telemetry::trace_id(&span);

    let started = Instant::now();
    // A panicking handler fails its own request (500), nothing else; the
    // watchdog records slow ones (`kizuna.handler.*`).
    let handler = format!("{method} {route}");
    let run = next.run(request).instrument(span.clone());
    let mut response = if route == kizuna_contract_media::UPLOAD_PATH {
        // A file streaming in takes as long as the client's link: not a
        // slow handler. A panic still fails only its own request.
        AssertUnwindSafe(run)
            .catch_unwind()
            .await
            .unwrap_or_else(|_| {
                tracing::error!(handler, "handler panicked; the request failed");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            })
    } else {
        match kizuna_kernel::handler::run(&handler, run).await {
            Ok(response) => response,
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    };
    let elapsed = started.elapsed();
    let status = response.status().as_u16();

    span.record("http.response.status_code", status);
    if response.status().is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    span.in_scope(|| {
        tracing::info!(
            http.response.status_code = status,
            duration_ms = elapsed.as_micros() as f64 / 1000.0,
            "{method} {route} -> {status}"
        );
    });
    metrics.record(&method, &route, status, elapsed);

    if let Some(value) = trace_id.and_then(|id| HeaderValue::from_str(&id).ok()) {
        response.headers_mut().insert(TRACE_ID_HEADER, value);
    }
    response
}

async fn diagnostics(State(state): State<AppState>) -> Json<Diagnostics> {
    let stats = state
        .process
        .as_ref()
        .map(ProcessSampler::latest)
        .filter(|s| s.sampled);
    Json(Diagnostics {
        schema: SCHEMA_VERSION,
        server_version: kizuna_build_info::LONG_VERSION.to_owned(),
        uptime_secs: state.started.elapsed().as_secs(),
        process: ProcessInfo {
            cpu_percent: stats.map(|s| s.cpu_percent),
            rss_bytes: stats.map(|s| s.rss_bytes),
        },
        telemetry: state.telemetry.clone(),
        deployment: state.deployment.clone(),
        secrets: state.secrets,
    })
}

async fn live() -> &'static str {
    "ok"
}

/// Reads the cached probe results; never runs probes itself. Not ready while
/// draining, so the load balancer sends nothing new (docs/02 §14).
async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    let mut readiness = to_readiness(&state.monitor.latest());
    if state.shutdown.is_stopping() {
        readiness = readiness.draining();
    }
    let status =
        StatusCode::from_u16(readiness.http_status()).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
    (status, Json(readiness))
}

/// Maps platform probe results onto the published contract.
#[must_use]
pub fn to_readiness(results: &[ProbeResult]) -> Readiness {
    let checks = results
        .iter()
        .map(|r| {
            let (state, detail) = match &r.outcome {
                Outcome::Ok(d) => (CheckState::Ok, d.clone()),
                Outcome::Failing(d) => (CheckState::Failing, d.clone()),
                Outcome::Pending => (CheckState::Pending, "not checked yet".to_owned()),
            };
            DependencyCheck {
                name: r.name.to_owned(),
                required: r.required,
                state,
                latency_ms: r
                    .latency
                    .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
                detail,
            }
        })
        .collect();
    Readiness::new(kizuna_build_info::LONG_VERSION, checks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use kizuna_contract_health::Overall;
    use kizuna_health::{CheckFuture, Probe};
    use std::sync::Arc;
    use std::time::Duration;
    use tower::ServiceExt;

    struct Fake(&'static str, bool, Result<&'static str, &'static str>);
    impl Probe for Fake {
        fn name(&self) -> &'static str {
            self.0
        }
        fn required(&self) -> bool {
            self.1
        }
        fn check(&self) -> CheckFuture<'_> {
            Box::pin(async move { self.2.map(str::to_owned).map_err(str::to_owned) })
        }
    }

    async fn get(app: Router, path: &str) -> (StatusCode, String) {
        let response = app
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn app_with(probes: Vec<Arc<dyn Probe>>, run: bool) -> Router {
        let monitor = Monitor::new(probes, Duration::from_secs(1));
        if run {
            monitor.run_once().await;
        }
        router(AppState::basic(monitor))
    }

    #[tokio::test]
    async fn livez_is_always_ok() {
        let (status, body) = get(app_with(vec![], false).await, LIVE_PATH).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "ok"));
    }

    #[tokio::test]
    async fn readyz_is_503_before_the_first_probe_round() {
        let app = app_with(
            vec![Arc::new(Fake("postgres", true, Ok("PostgreSQL 18.7")))],
            false,
        )
        .await;
        let (status, body) = get(app, READY_PATH).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        let r: Readiness = serde_json::from_str(&body).unwrap();
        assert_eq!(r.overall, Overall::NotReady);
        assert_eq!(r.checks[0].state, CheckState::Pending);
    }

    #[tokio::test]
    async fn readyz_is_200_degraded_when_only_optional_fails() {
        let app = app_with(
            vec![
                Arc::new(Fake("postgres", true, Ok("PostgreSQL 18.7"))),
                Arc::new(Fake("opensearch", false, Err("connection refused"))),
            ],
            true,
        )
        .await;
        let (status, body) = get(app, READY_PATH).await;
        let r: Readiness = serde_json::from_str(&body).unwrap();
        assert_eq!((status, r.overall), (StatusCode::OK, Overall::Degraded));
        assert_eq!(r.checks[1].detail, "connection refused");
        assert!(r.server_version.starts_with(kizuna_build_info::VERSION));
    }

    #[tokio::test]
    async fn readyz_is_503_when_a_required_dependency_fails() {
        let app = app_with(
            vec![Arc::new(Fake("postgres", true, Err("connection refused")))],
            true,
        )
        .await;
        let (status, _) = get(app, READY_PATH).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn readyz_is_503_draining_once_shutdown_starts_and_livez_stays_ok() {
        let monitor = Monitor::new(
            vec![Arc::new(Fake("postgres", true, Ok("PostgreSQL 18.7")))],
            Duration::from_secs(1),
        );
        monitor.run_once().await;
        let state = AppState::basic(monitor);
        let shutdown = state.shutdown.clone();
        let app = router(state);
        assert_eq!(get(app.clone(), READY_PATH).await.0, StatusCode::OK);
        // No stop steps: this only raises the signal.
        let _ = shutdown.run().await;
        let (status, body) = get(app.clone(), READY_PATH).await;
        let r: Readiness = serde_json::from_str(&body).unwrap();
        assert_eq!(
            (status, r.overall, r.draining),
            (StatusCode::SERVICE_UNAVAILABLE, Overall::NotReady, true)
        );
        assert_eq!(get(app, LIVE_PATH).await.0, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_panicking_handler_fails_its_request_with_500_and_nothing_else() {
        let app = Router::new()
            .route("/boom", axum::routing::get(|| async { panic!("boom") }))
            .route(LIVE_PATH, axum::routing::get(live))
            .route_layer(middleware::from_fn_with_state(HttpMetrics::new(), observe));
        assert_eq!(
            get(app.clone(), "/boom").await.0,
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(get(app, LIVE_PATH).await, (StatusCode::OK, "ok".to_owned()));
    }

    #[tokio::test]
    async fn every_response_names_its_trace_and_continues_the_callers() {
        use opentelemetry::trace::TracerProvider as _;
        use tracing_subscriber::layer::SubscriberExt as _;

        let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
        let _guard = tracing::subscriber::set_default(subscriber);

        let app = app_with(vec![], false).await;
        let response = app
            .clone()
            .oneshot(
                Request::get(LIVE_PATH)
                    .header(
                        TRACEPARENT_HEADER,
                        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.headers()[TRACE_ID_HEADER],
            "4bf92f3577b34da6a3ce929d0e0e4736"
        );

        let response = app
            .oneshot(Request::get(LIVE_PATH).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let fresh = response.headers()[TRACE_ID_HEADER].to_str().unwrap();
        assert_eq!(fresh.len(), 32);
        assert_ne!(fresh, "4bf92f3577b34da6a3ce929d0e0e4736");
    }

    #[tokio::test]
    async fn diagz_reports_version_uptime_and_telemetry() {
        let (status, body) = get(app_with(vec![], false).await, DIAG_PATH).await;
        assert_eq!(status, StatusCode::OK);
        let d: Diagnostics = serde_json::from_str(&body).unwrap();
        assert_eq!(d.schema, SCHEMA_VERSION);
        assert!(d.server_version.starts_with(kizuna_build_info::VERSION));
        assert_eq!(d.process.rss_bytes, None, "no sampler in basic state");
        assert!(!d.telemetry.exporting);
        assert_eq!(d.deployment.environment, "test");
    }
}
