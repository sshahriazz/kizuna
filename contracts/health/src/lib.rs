//! Contract for the server's operational endpoints: health and diagnostics.
//!
//! Published language between the `kizuna` server and its clients (desktop
//! splash, `kizuna doctor`, load balancers). Changing a field name is a
//! breaking change: bump [`SCHEMA_VERSION`].

use serde::{Deserialize, Serialize};

/// Liveness: the process is up. Always `200 ok` while the HTTP server runs.
pub const LIVE_PATH: &str = "/livez";
/// Readiness: JSON [`Readiness`]. `200` when ready or degraded, `503` when not ready.
pub const READY_PATH: &str = "/readyz";
/// Diagnostics: JSON [`Diagnostics`] (versions, uptime, live CPU/RSS, telemetry links).
pub const DIAG_PATH: &str = "/diagz";
/// Version of the [`Readiness`] and [`Diagnostics`] JSON shapes.
pub const SCHEMA_VERSION: u32 = 1;

/// Request header (W3C Trace Context): send it and the server continues your trace.
pub const TRACEPARENT_HEADER: &str = "traceparent";
/// Response header carrying the W3C trace ID (32 hex chars) of the request.
pub const TRACE_ID_HEADER: &str = "x-trace-id";

/// Body of `GET /diagz`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostics {
    pub schema: u32,
    pub server_version: String,
    pub uptime_secs: u64,
    pub process: ProcessInfo,
    pub telemetry: TelemetryInfo,
    /// Added in slice 0.4 (defaults keep older servers readable).
    #[serde(default)]
    pub deployment: DeploymentInfo,
    #[serde(default)]
    pub secrets: SecretsInfo,
}

/// Which deployment this node belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentInfo {
    /// Environment name for badges: `dev`, `staging`, `prod`, …
    pub environment: String,
    /// `dev` or `prod` (prod mode enforces the production guards).
    pub mode: String,
}

impl Default for DeploymentInfo {
    fn default() -> Self {
        Self {
            environment: "unknown".to_owned(),
            mode: "unknown".to_owned(),
        }
    }
}

/// How many of the node's secrets came from each source (never names or values).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretsInfo {
    pub from_openbao: u32,
    pub from_env: u32,
    pub from_files: u32,
}

/// Live statistics of the server process. `None` until the first sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProcessInfo {
    /// Percent of ONE core used over the last sample interval (can exceed 100).
    pub cpu_percent: Option<f32>,
    /// Resident memory in bytes.
    pub rss_bytes: Option<u64>,
}

/// Where this node's telemetry goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryInfo {
    /// Logs, traces and metrics leave the process (OTLP export on).
    pub exporting: bool,
    /// Link to one trace in the observability UI, with the placeholders
    /// `{trace_id}`, `{from_us}` and `{to_us}` (Unix microseconds). See [`trace_url`].
    pub trace_url_template: Option<String>,
}

/// Fills a [`TelemetryInfo::trace_url_template`] for `trace_id`, with a time window
/// of ±15 minutes around `at_unix_us` (when the request was made).
#[must_use]
pub fn trace_url(template: &str, trace_id: &str, at_unix_us: u64) -> String {
    const WINDOW_US: u64 = 15 * 60 * 1_000_000;
    template
        .replace("{trace_id}", trace_id)
        .replace(
            "{from_us}",
            &at_unix_us.saturating_sub(WINDOW_US).to_string(),
        )
        .replace("{to_us}", &at_unix_us.saturating_add(WINDOW_US).to_string())
}

/// Overall readiness of a server node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overall {
    /// Every dependency is healthy.
    Ready,
    /// Required dependencies are healthy; at least one optional one is failing.
    /// The node keeps serving (e.g. chat works while search is down).
    Degraded,
    /// A required dependency (Postgres, ADR 034) is failing or not yet checked,
    /// or the node is draining. Do not route traffic here.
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
    /// The node is shutting down: it finishes what it has and takes nothing
    /// new, so `overall` is [`Overall::NotReady`] whatever the checks say.
    /// Added in slice 2.1 (absent from older servers: not draining).
    #[serde(default)]
    pub draining: bool,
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
            draining: false,
        }
    }

    /// The same report from a node that is shutting down (not ready).
    #[must_use]
    pub fn draining(mut self) -> Self {
        self.draining = true;
        self.overall = Overall::NotReady;
        self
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
            let r = Readiness::new("0.1.0", vec![check("postgres", true, state)]);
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
            r#"{"schema":1,"server_version":"0.1.0","overall":"ready","checks":[{"name":"postgres","required":true,"state":"ok","latency_ms":3,"detail":"PostgreSQL 18.7"}],"draining":false}"#
        );
        assert_eq!(serde_json::from_str::<Readiness>(&json).unwrap(), r);
    }

    #[test]
    fn a_draining_node_is_not_ready_whatever_its_checks_say() {
        let r = Readiness::new("0.1.0", vec![check("postgres", true, CheckState::Ok)]).draining();
        assert_eq!(
            (r.overall, r.http_status(), r.draining),
            (Overall::NotReady, 503, true)
        );
    }

    #[test]
    fn readiness_from_an_older_server_still_decodes() {
        let old = r#"{"schema":1,"server_version":"0.1.0","overall":"ready","checks":[]}"#;
        let r: Readiness = serde_json::from_str(old).unwrap();
        assert!(!r.draining);
    }

    #[test]
    fn diagnostics_json_shape_is_stable() {
        let d = Diagnostics {
            schema: SCHEMA_VERSION,
            server_version: "0.1.0 (abc)".into(),
            uptime_secs: 42,
            process: ProcessInfo {
                cpu_percent: Some(1.5),
                rss_bytes: Some(10_485_760),
            },
            telemetry: TelemetryInfo {
                exporting: true,
                trace_url_template: Some(
                    "https://o/t?trace_id={trace_id}&from={from_us}&to={to_us}".into(),
                ),
            },
            deployment: DeploymentInfo {
                environment: "staging".into(),
                mode: "prod".into(),
            },
            secrets: SecretsInfo {
                from_openbao: 5,
                from_env: 1,
                from_files: 0,
            },
        };
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(
            json,
            r#"{"schema":1,"server_version":"0.1.0 (abc)","uptime_secs":42,"process":{"cpu_percent":1.5,"rss_bytes":10485760},"telemetry":{"exporting":true,"trace_url_template":"https://o/t?trace_id={trace_id}&from={from_us}&to={to_us}"},"deployment":{"environment":"staging","mode":"prod"},"secrets":{"from_openbao":5,"from_env":1,"from_files":0}}"#
        );
        assert_eq!(serde_json::from_str::<Diagnostics>(&json).unwrap(), d);
    }

    #[test]
    fn trace_url_fills_id_and_a_window_around_the_request() {
        let url = trace_url(
            "x?id={trace_id}&from={from_us}&to={to_us}",
            "abc",
            1_000_000_000_000,
        );
        assert_eq!(url, "x?id=abc&from=999100000000&to=1000900000000");
        // Never underflows near the epoch.
        assert!(trace_url("{from_us}", "a", 5).starts_with('0'));
    }

    #[test]
    fn diagnostics_from_an_older_server_still_decode() {
        let old = r#"{"schema":1,"server_version":"0.1.0","uptime_secs":1,"process":{"cpu_percent":null,"rss_bytes":null},"telemetry":{"exporting":false,"trace_url_template":null}}"#;
        let d: Diagnostics = serde_json::from_str(old).unwrap();
        assert_eq!(d.deployment.environment, "unknown");
        assert_eq!(d.secrets, SecretsInfo::default());
    }
}
