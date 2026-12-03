//! OpenBao as a secrets source: AppRole login → read KV v2 maps → revoke the token.
//!
//! Blocking on purpose: configuration is loaded before the async runtime starts.
//! The token lives only for the duration of [`fetch_kv`] and is revoked at the end.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

use crate::Secret;

/// AppRole credentials (`role_id` is an identifier, `secret_id` a credential).
#[derive(Debug, Clone)]
pub struct AppRole {
    pub role_id: Secret,
    pub secret_id: Secret,
}

/// Logs in with `approle`, reads every `paths` entry (`<mount>/data/<path>`) and
/// merges their string values; later paths win on duplicate keys.
pub fn fetch_kv(
    base_url: &str,
    mount: &str,
    paths: &[String],
    approle: &AppRole,
    timeout: Duration,
) -> Result<HashMap<String, String>> {
    let base = base_url.trim_end_matches('/');
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .build()
        .context("building the OpenBao HTTP client")?;

    let login: Value = client
        .post(format!("{base}/v1/auth/approle/login"))
        .json(&serde_json::json!({
            "role_id": approle.role_id.expose(),
            "secret_id": approle.secret_id.expose(),
        }))
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .context("OpenBao AppRole login")?
        .json()
        .context("reading the OpenBao login response")?;
    let token = login["auth"]["client_token"]
        .as_str()
        .ok_or_else(|| anyhow!("OpenBao login response has no client token"))?
        .to_owned();

    let result = read_paths(&client, base, mount, paths, &token);
    // Best effort: the token also expires on its own (TTL 1 h).
    let _ = client
        .post(format!("{base}/v1/auth/token/revoke-self"))
        .header("X-Vault-Token", &token)
        .send();
    result
}

fn read_paths(
    client: &reqwest::blocking::Client,
    base: &str,
    mount: &str,
    paths: &[String],
    token: &str,
) -> Result<HashMap<String, String>> {
    let mut values = HashMap::new();
    for path in paths {
        let response = client
            .get(format!("{base}/v1/{mount}/data/{path}"))
            .header("X-Vault-Token", token)
            .send()
            .with_context(|| format!("reading OpenBao {mount}/{path}"))?;
        let status = response.status();
        if !status.is_success() {
            bail!("reading OpenBao {mount}/{path}: HTTP {status}");
        }
        let body: Value = response
            .json()
            .with_context(|| format!("decoding OpenBao {mount}/{path}"))?;
        let data = body["data"]["data"]
            .as_object()
            .ok_or_else(|| anyhow!("OpenBao {mount}/{path} has no KV v2 data"))?;
        for (key, value) in data {
            if let Some(text) = value.as_str() {
                values.insert(key.clone(), text.to_owned());
            }
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A tiny fake OpenBao: answers login, two KV reads and revoke, recording requests.
    fn fake_openbao(kv_status: u16) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut content_length = 0;
                let mut token = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        content_length = v.trim().parse().unwrap();
                    }
                    if lower.starts_with("x-vault-token:") {
                        token = line[14..].trim().to_owned();
                    }
                }
                let mut body = vec![0; content_length];
                reader.read_exact(&mut body).unwrap();
                let path = request_line.split_whitespace().nth(1).unwrap().to_owned();
                let _ = tx.send(format!(
                    "{path} token={token} body={}",
                    String::from_utf8_lossy(&body)
                ));
                let (status, json) = match path.as_str() {
                    "/v1/auth/approle/login" => {
                        (200, r#"{"auth":{"client_token":"s.test"}}"#.to_owned())
                    }
                    "/v1/kizuna/data/dev/app/infra" if kv_status == 200 => (
                        200,
                        r#"{"data":{"data":{"A":"from-infra","SHARED":"infra"}}}"#.to_owned(),
                    ),
                    "/v1/kizuna/data/dev/app/storage" if kv_status == 200 => (
                        200,
                        r#"{"data":{"data":{"B":"from-storage","SHARED":"storage"}}}"#.to_owned(),
                    ),
                    "/v1/auth/token/revoke-self" => (204, String::new()),
                    _ => (kv_status, r#"{"errors":["permission denied"]}"#.to_owned()),
                };
                let reason = if status < 300 { "OK" } else { "Error" };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{json}",
                    json.len()
                );
            }
        });
        (format!("http://{addr}"), rx)
    }

    fn approle() -> AppRole {
        AppRole {
            role_id: Secret::new("role-1"),
            secret_id: Secret::new("secret-1"),
        }
    }

    #[test]
    fn logs_in_reads_every_path_and_revokes() {
        let (url, requests) = fake_openbao(200);
        let paths = vec!["dev/app/infra".to_owned(), "dev/app/storage".to_owned()];
        let kv = fetch_kv(&url, "kizuna", &paths, &approle(), Duration::from_secs(2)).unwrap();
        assert_eq!(kv["A"], "from-infra");
        assert_eq!(kv["B"], "from-storage");
        assert_eq!(kv["SHARED"], "storage", "later paths win");

        let log: Vec<String> = requests.try_iter().collect();
        assert!(log[0].starts_with("/v1/auth/approle/login") && log[0].contains("secret-1"));
        assert!(log[1].contains("token=s.test"), "{log:?}");
        assert!(
            log.last()
                .unwrap()
                .starts_with("/v1/auth/token/revoke-self token=s.test")
        );
    }

    #[test]
    fn a_denied_path_fails_and_still_revokes() {
        let (url, requests) = fake_openbao(403);
        let err = fetch_kv(
            &url,
            "kizuna",
            &["dev/app/infra".to_owned()],
            &approle(),
            Duration::from_secs(2),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("403"), "{err}");
        let log: Vec<String> = requests.try_iter().collect();
        assert!(
            log.last()
                .unwrap()
                .starts_with("/v1/auth/token/revoke-self")
        );
    }

    #[test]
    fn unreachable_openbao_is_an_error_not_a_hang() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let started = std::time::Instant::now();
        let result = fetch_kv(
            &format!("http://127.0.0.1:{port}"),
            "kizuna",
            &["dev/app/infra".to_owned()],
            &approle(),
            Duration::from_secs(2),
        );
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
