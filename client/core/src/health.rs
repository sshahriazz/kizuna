//! Fetching the server's readiness (`GET /readyz`) and diagnostics (`GET /diagz`).
//!
//! Blocking by design: callers run it on a background thread (GPUI's
//! background executor), never on the UI thread.
//!
//! Every request starts a W3C trace (`traceparent`), which the server continues,
//! so the client can link straight to the request's trace in OpenObserve.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kizuna_contract_health::{
    DIAG_PATH, Diagnostics, READY_PATH, Readiness, TRACE_ID_HEADER, TRACEPARENT_HEADER,
};

/// Default server address for local development.
pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:7400";

/// What the client knows about the server right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerStatus {
    /// Not checked yet.
    Unknown,
    /// The server answered `/readyz` (ready, degraded or not ready).
    Reachable(Readiness),
    /// No usable answer: connection refused, timeout, or an unreadable body.
    Unreachable(String),
}

/// The trace of one request: its W3C trace ID and when it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRef {
    /// 32 lowercase hex characters.
    pub trace_id: String,
    /// Unix time in microseconds when the request was sent.
    pub at_unix_us: u64,
}

/// A new sampled W3C `traceparent` header and its trace ID.
///
/// Random IDs from the OS; falls back to time-derived IDs if the OS RNG fails
/// (trace IDs are correlation handles, not secrets).
#[must_use]
pub fn new_traceparent() -> (String, String) {
    let mut bytes = [0u8; 24];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = now_unix_us().to_le_bytes();
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = nanos[i % 8] ^ u8::try_from(i).unwrap_or(0).wrapping_mul(31);
        }
    }
    // All-zero IDs are invalid in W3C Trace Context.
    bytes[0] |= 1;
    bytes[16] |= 1;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let trace_id = hex(&bytes[..16]);
    let header = format!("00-{trace_id}-{}-01", hex(&bytes[16..]));
    (header, trace_id)
}

fn now_unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false) // 503 is an answer, not a transport failure
        .build()
        .into()
}

/// Server base URL: `KIZUNA_SERVER_URL`, else [`default_server_url`].
#[must_use]
pub fn server_url_from_env() -> String {
    std::env::var("KIZUNA_SERVER_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_server_url().to_owned())
}

/// The server the app was told to talk to: `KIZUNA_SERVER_URL`, else the
/// one a dev or prod release was built for; `None` for a plain local build
/// (it runs on the simulated server, slice 2.3).
#[must_use]
pub fn configured_server_url() -> Option<String> {
    std::env::var("KIZUNA_SERVER_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            Some(kizuna_build_info::DEFAULT_SERVER_URL.to_owned()).filter(|s| !s.is_empty())
        })
}

/// The server this build was made for (a dev or prod release), else
/// [`DEFAULT_SERVER_URL`] (a local server).
#[must_use]
pub fn default_server_url() -> &'static str {
    match kizuna_build_info::DEFAULT_SERVER_URL {
        "" => DEFAULT_SERVER_URL,
        baked => baked,
    }
}

/// Calls `GET {base_url}/readyz`. A `503` (not ready) still carries a valid body
/// and counts as reachable. Returns the request's trace when the server answered.
#[must_use]
pub fn fetch_status(base_url: &str, timeout: Duration) -> (ServerStatus, Option<TraceRef>) {
    let url = format!("{}{READY_PATH}", base_url.trim_end_matches('/'));
    let (traceparent, sent_trace_id) = new_traceparent();
    let at_unix_us = now_unix_us();
    let mut response = match agent(timeout)
        .get(&url)
        .header(TRACEPARENT_HEADER, &traceparent)
        .call()
    {
        Ok(r) => r,
        Err(err) => {
            return (
                ServerStatus::Unreachable(short_error(&err.to_string())),
                None,
            );
        }
    };
    // The server's word wins: it names the trace it actually recorded.
    let trace_id = response
        .headers()
        .get(TRACE_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map_or(sent_trace_id, str::to_owned);
    let trace = Some(TraceRef {
        trace_id,
        at_unix_us,
    });
    let status = response.status().as_u16();
    match response.body_mut().read_json::<Readiness>() {
        Ok(readiness) => (ServerStatus::Reachable(readiness), trace),
        Err(err) => (
            ServerStatus::Unreachable(format!("HTTP {status}: unreadable /readyz body ({err})")),
            trace,
        ),
    }
}

/// Calls `GET {base_url}/diagz`.
pub fn fetch_diagnostics(base_url: &str, timeout: Duration) -> Result<Diagnostics, String> {
    let url = format!("{}{DIAG_PATH}", base_url.trim_end_matches('/'));
    let mut response = agent(timeout)
        .get(&url)
        .call()
        .map_err(|e| short_error(&e.to_string()))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status} from {DIAG_PATH}"));
    }
    response
        .body_mut()
        .read_json::<Diagnostics>()
        .map_err(|e| format!("unreadable {DIAG_PATH} body ({e})"))
}

fn short_error(message: &str) -> String {
    if message.contains("Connection refused") || message.contains("connection refused") {
        "connection refused (is `kizuna serve` running?)".to_owned()
    } else if message.to_lowercase().contains("timeout") || message.contains("timed out") {
        "timed out".to_owned()
    } else {
        message.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kizuna_contract_health::{CheckState, DependencyCheck, Overall};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves exactly one HTTP response on an ephemeral port.
    fn serve_once(status_line: &'static str, body: String) -> String {
        serve_once_with(status_line, "", body).0
    }

    /// Like [`serve_once`] with extra response headers; also yields the raw request.
    fn serve_once_with(
        status_line: &'static str,
        extra_headers: &'static str,
        body: String,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let response = format!(
                "HTTP/1.1 {status_line}\r\ncontent-type: application/json\r\n{extra_headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        (format!("http://{addr}"), rx)
    }

    fn readiness(state: CheckState) -> Readiness {
        Readiness::new(
            "0.1.0",
            vec![DependencyCheck {
                name: "postgres".into(),
                required: true,
                state,
                latency_ms: Some(2),
                detail: "PostgreSQL 18.7".into(),
            }],
        )
    }

    #[test]
    fn ready_server_is_reachable() {
        let body = serde_json::to_string(&readiness(CheckState::Ok)).unwrap();
        let url = serve_once("200 OK", body);
        match fetch_status(&url, Duration::from_secs(2)).0 {
            ServerStatus::Reachable(r) => assert_eq!(r.overall, Overall::Ready),
            other => panic!("expected reachable, got {other:?}"),
        }
    }

    #[test]
    fn not_ready_503_still_counts_as_reachable() {
        let body = serde_json::to_string(&readiness(CheckState::Failing)).unwrap();
        let url = serve_once("503 Service Unavailable", body);
        match fetch_status(&url, Duration::from_secs(2)).0 {
            ServerStatus::Reachable(r) => assert_eq!(r.overall, Overall::NotReady),
            other => panic!("expected reachable, got {other:?}"),
        }
    }

    #[test]
    fn closed_port_is_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port(); // freed on drop
        let (status, trace) =
            fetch_status(&format!("http://127.0.0.1:{port}"), Duration::from_secs(2));
        assert!(matches!(status, ServerStatus::Unreachable(_)), "{status:?}");
        assert!(trace.is_none(), "no answer, no trace");
    }

    #[test]
    fn garbage_body_is_unreachable_with_reason() {
        let url = serve_once("200 OK", "not json".into());
        match fetch_status(&url, Duration::from_secs(2)).0 {
            ServerStatus::Unreachable(reason) => assert!(reason.contains("unreadable"), "{reason}"),
            other => panic!("expected unreachable, got {other:?}"),
        }
    }

    #[test]
    fn traceparent_is_valid_w3c_and_unique() {
        let (header, trace_id) = new_traceparent();
        let parts: Vec<_> = header.split('-').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!((parts[0], parts[3]), ("00", "01"));
        assert_eq!(parts[1], trace_id);
        assert_eq!((parts[1].len(), parts[2].len()), (32, 16));
        assert!(
            header[3..]
                .replace('-', "")
                .chars()
                .all(|c| c.is_ascii_hexdigit())
        );
        assert_ne!(new_traceparent().1, trace_id);
    }

    #[test]
    fn status_request_sends_traceparent_and_reads_the_servers_trace_id() {
        let body = serde_json::to_string(&readiness(CheckState::Ok)).unwrap();
        let (url, request) = serve_once_with(
            "200 OK",
            "x-trace-id: 4bf92f3577b34da6a3ce929d0e0e4736\r\n",
            body,
        );
        let (_, trace) = fetch_status(&url, Duration::from_secs(2));
        let raw = request.recv().unwrap().to_ascii_lowercase();
        assert!(raw.contains("traceparent: 00-"), "{raw}");
        let trace = trace.unwrap();
        assert_eq!(trace.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
        assert!(trace.at_unix_us > 1_700_000_000_000_000);
    }

    #[test]
    fn diagnostics_are_fetched_and_decoded() {
        let body = r#"{"schema":1,"server_version":"0.1.0 (abc)","uptime_secs":7,"process":{"cpu_percent":0.5,"rss_bytes":2048},"telemetry":{"exporting":false,"trace_url_template":null}}"#;
        let url = serve_once("200 OK", body.into());
        let d = fetch_diagnostics(&url, Duration::from_secs(2)).unwrap();
        assert_eq!((d.uptime_secs, d.process.rss_bytes), (7, Some(2048)));
    }
}
