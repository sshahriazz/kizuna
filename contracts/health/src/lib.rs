//! Contract for the server's operational health endpoints.
//!
//! Published language between the `kizuna` server and its clients (desktop
//! splash, `kizuna doctor`, load balancers). Changing a field name is a
//! breaking change: bump [`SCHEMA_VERSION`].

use serde::{Deserialize, Serialize};

/// Liveness: the process is up. Always `200 ok` while the HTTP server runs.
pub const LIVE_PATH: &str = "/livez";
/// Readiness: JSON [`Readiness`]. `200` when ready or degraded, `503` when not ready.
pub const READY_PATH: &str = "/readyz";
/// Version of the [`Readiness`] JSON shape.
pub const SCHEMA_VERSION: u32 = 1;

/// Overall readiness of a server node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overall {
    /// Every dependency is healthy.
    Ready,
    /// Required dependencies are healthy; at least one optional one is failing.
    /// The node keeps serving (e.g. chat works while search is down).
    Degraded,
    /// A required dependency is failing or not yet checked. Do not route traffic here.
    NotReady,
}

/// State of one dependency check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckState {
    Ok,
    Failing,
    /// Not checked yet (first probe round still running).
    Pending,
}

/// Result for one dependency (Postgres, NATS, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyCheck {
    pub name: String,
    /// Required dependencies decide readiness; optional ones only degrade it.
    pub required: bool,
    pub state: CheckState,
    /// Round-trip time of the last check, if it completed.
    pub latency_ms: Option<u64>,
    /// Human-readable detail: version on success, reason on failure.
    pub detail: String,
}

/// Body of `GET /readyz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Readiness {
    pub schema: u32,
    pub server_version: String,
    pub overall: Overall,
    pub checks: Vec<DependencyCheck>,
}

impl Readiness {
    /// Builds a readiness report and derives [`Overall`] from the checks.
    #[must_use]
    pub fn new(server_version: impl Into<String>, checks: Vec<DependencyCheck>) -> Self {
        let overall = overall_of(&checks);
        Self {
            schema: SCHEMA_VERSION,
            server_version: server_version.into(),
            overall,
            checks,
        }
    }

    /// HTTP status the server answers `/readyz` with.
    #[must_use]
    pub fn http_status(&self) -> u16 {
        match self.overall {
            Overall::Ready | Overall::Degraded => 200,
            Overall::NotReady => 503,
        }
    }
}

/// The readiness rule: required must all be `Ok`; optional failures only degrade.
#[must_use]
pub fn overall_of(checks: &[DependencyCheck]) -> Overall {
    if checks
        .iter()
        .any(|c| c.required && c.state != CheckState::Ok)
    {
        Overall::NotReady
    } else if checks
        .iter()
        .any(|c| !c.required && c.state == CheckState::Failing)
    {
        Overall::Degraded
    } else {
        Overall::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, required: bool, state: CheckState) -> DependencyCheck {
        DependencyCheck {
            name: name.into(),
            required,
            state,
            latency_ms: None,
            detail: String::new(),
        }
    }

    #[test]
    fn all_ok_is_ready() {
        let r = Readiness::new("0.1.0", vec![check("postgres", true, CheckState::Ok)]);
        assert_eq!((r.overall, r.http_status()), (Overall::Ready, 200));
    }

    #[test]
    fn optional_failure_degrades_but_stays_routable() {
        let r = Readiness::new(
            "0.1.0",
            vec![
                check("postgres", true, CheckState::Ok),
                check("opensearch", false, CheckState::Failing),
            ],
        );
        assert_eq!((r.overall, r.http_status()), (Overall::Degraded, 200));
    }

    #[test]
    fn required_failure_or_pending_is_not_ready() {
        for state in [CheckState::Failing, CheckState::Pending] {
            let r = Readiness::new("0.1.0", vec![check("nats", true, state)]);
            assert_eq!((r.overall, r.http_status()), (Overall::NotReady, 503));
        }
    }

    #[test]
    fn optional_pending_does_not_degrade() {
        let r = Readiness::new("0.1.0", vec![check("valkey", false, CheckState::Pending)]);
        assert_eq!(r.overall, Overall::Ready);
    }

    #[test]
    fn json_shape_is_stable() {
        let r = Readiness::new(
            "0.1.0",
            vec![DependencyCheck {
                name: "postgres".into(),
                required: true,
                state: CheckState::Ok,
                latency_ms: Some(3),
                detail: "PostgreSQL 18.7".into(),
            }],
        );
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(
            json,
            r#"{"schema":1,"server_version":"0.1.0","overall":"ready","checks":[{"name":"postgres","required":true,"state":"ok","latency_ms":3,"detail":"PostgreSQL 18.7"}]}"#
        );
        assert_eq!(serde_json::from_str::<Readiness>(&json).unwrap(), r);
    }
}
