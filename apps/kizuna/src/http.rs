//! Operational HTTP endpoints: `/livez` and `/readyz` (contract: kizuna-contract-health).

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use kizuna_contract_health::{CheckState, DependencyCheck, LIVE_PATH, READY_PATH, Readiness};
use kizuna_health::{Monitor, Outcome, ProbeResult};

#[derive(Clone)]
pub struct AppState {
    pub monitor: Monitor,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(LIVE_PATH, get(live))
        .route(READY_PATH, get(ready))
        .with_state(state)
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
        router(AppState { monitor })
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
}
