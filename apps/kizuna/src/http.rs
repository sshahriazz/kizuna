//! Operational HTTP endpoints: `/livez`, `/readyz` and `/diagz`
//! (contract: kizuna-contract-health), and the per-request telemetry middleware.

use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use kizuna_contract_health::{
    CheckState, DIAG_PATH, DependencyCheck, DeploymentInfo, Diagnostics, LIVE_PATH, ProcessInfo,
    READY_PATH, Readiness, SCHEMA_VERSION, SecretsInfo, TRACE_ID_HEADER, TRACEPARENT_HEADER,
    TelemetryInfo,
};
use kizuna_health::{Monitor, Outcome, ProbeResult};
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
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(LIVE_PATH, get(live))
        .route(READY_PATH, get(ready))
        .route(DIAG_PATH, get(diagnostics))
        // route_layer: runs after routing, so the route template is known.
        .route_layer(middleware::from_fn_with_state(
            state.metrics.clone(),
            observe,
        ))
        .with_state(state)
}

/// One span, one log line and one histogram sample per request, all tied to the
/// request's trace. Continues the caller's trace when it sends `traceparent`, and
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
    let mut response = next.run(request).instrument(span.clone()).await;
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

/// Reads the cached probe results; never runs probes itself.
async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    let readiness = to_readiness(&state.monitor.latest());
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
            vec![Arc::new(Fake("nats", true, Err("JetStream unavailable")))],
            true,
        )
        .await;
        let (status, _) = get(app, READY_PATH).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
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
