//! Fetching the server's readiness (`GET /readyz`).
//!
//! Blocking by design: callers run it on a background thread (GPUI's
//! background executor), never on the UI thread.

use std::time::Duration;

use kizuna_contract_health::{READY_PATH, Readiness};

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

/// Server base URL: `KIZUNA_SERVER_URL` or [`DEFAULT_SERVER_URL`].
#[must_use]
pub fn server_url_from_env() -> String {
    std::env::var("KIZUNA_SERVER_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER_URL.to_owned())
}

/// Calls `GET {base_url}/readyz`. A `503` (not ready) still carries a valid body
/// and counts as reachable.
#[must_use]
pub fn fetch_status(base_url: &str, timeout: Duration) -> ServerStatus {
    let url = format!("{}{READY_PATH}", base_url.trim_end_matches('/'));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false) // 503 is an answer, not a transport failure
        .build()
        .into();
    let mut response = match agent.get(&url).call() {
        Ok(r) => r,
        Err(err) => return ServerStatus::Unreachable(short_error(&err.to_string())),
    };
    let status = response.status().as_u16();
    match response.body_mut().read_json::<Readiness>() {
        Ok(readiness) => ServerStatus::Reachable(readiness),
        Err(err) => {
            ServerStatus::Unreachable(format!("HTTP {status}: unreadable /readyz body ({err})"))
        }
    }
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
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 {status_line}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        format!("http://{addr}")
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
        match fetch_status(&url, Duration::from_secs(2)) {
            ServerStatus::Reachable(r) => assert_eq!(r.overall, Overall::Ready),
            other => panic!("expected reachable, got {other:?}"),
        }
    }

    #[test]
    fn not_ready_503_still_counts_as_reachable() {
        let body = serde_json::to_string(&readiness(CheckState::Failing)).unwrap();
        let url = serve_once("503 Service Unavailable", body);
        match fetch_status(&url, Duration::from_secs(2)) {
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
        let status = fetch_status(&format!("http://127.0.0.1:{port}"), Duration::from_secs(2));
        assert!(matches!(status, ServerStatus::Unreachable(_)), "{status:?}");
    }

    #[test]
    fn garbage_body_is_unreachable_with_reason() {
        let url = serve_once("200 OK", "not json".into());
        match fetch_status(&url, Duration::from_secs(2)) {
            ServerStatus::Unreachable(reason) => assert!(reason.contains("unreadable"), "{reason}"),
            other => panic!("expected unreachable, got {other:?}"),
        }
    }
}
