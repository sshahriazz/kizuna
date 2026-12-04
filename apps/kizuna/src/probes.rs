//! Concrete dependency probes, wired from configuration.
//!
//! Required (the node must not take traffic without them): PostgreSQL ≥ 18,
//! NATS with JetStream, OpenBao (initialised + unsealed).
//! Optional (the node degrades but keeps serving chat): Valkey, OpenSearch,
//! OpenObserve, S3 object storage. See docs/02-ARCHITECTURE.md §10.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use kizuna_config::{Config, Secret};
use kizuna_health::{CheckFuture, Probe};
use object_store::ObjectStore;
use object_store::aws::{AmazonS3, AmazonS3Builder};
use tokio::sync::Mutex;

/// Every probe for this config, in display order.
pub fn all(cfg: &Config) -> Result<Vec<Arc<dyn Probe>>> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("building HTTP client")?;
    Ok(vec![
        Arc::new(Postgres::new(
            &cfg.postgres.url,
            cfg.postgres.password.as_ref(),
            cfg.postgres.min_major_version,
        )?),
        Arc::new(Nats::new(
            &cfg.nats.url,
            cfg.nats.user.clone(),
            cfg.nats.password.clone(),
        )),
        Arc::new(OpenBao {
            http: http.clone(),
            url: cfg.openbao.url.clone(),
        }),
        Arc::new(Valkey::new(&cfg.valkey.url)?),
        Arc::new(OpenSearch {
            http: http.clone(),
            url: cfg.opensearch.url.clone(),
            user: cfg.opensearch.user.clone(),
            password: cfg.opensearch.password.clone(),
        }),
        Arc::new(OpenObserve {
            http,
            url: cfg.openobserve.url.clone(),
        }),
        Arc::new(S3::new(&cfg.s3)?),
    ])
}

/// One-line, credential-free error text.
fn reason(err: impl std::fmt::Display) -> String {
    let text = err.to_string();
    let first = text.lines().next().unwrap_or_default();
    first.chars().take(160).collect()
}

// ── PostgreSQL ─────────────────────────────────────────────────────────────

pub struct Postgres {
    pool: sqlx::PgPool,
    min_major: u32,
}

impl Postgres {
    fn new(url: &str, password: Option<&Secret>, min_major: u32) -> Result<Self> {
        let mut options: sqlx::postgres::PgConnectOptions =
            url.parse().context("invalid [postgres] url")?;
        if let Some(password) = password {
            options = options.password(password.expose());
        }
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(2))
            .connect_lazy_with(options);
        Ok(Self { pool, min_major })
    }
}

impl Probe for Postgres {
    fn name(&self) -> &'static str {
        "postgres"
    }
    fn required(&self) -> bool {
        true
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let (num, version): (String, String) = sqlx::query_as(
                "select current_setting('server_version_num'), current_setting('server_version')",
            )
            .fetch_one(&self.pool)
            .await
            .map_err(reason)?;
            check_pg_version(&num, &version, self.min_major)
        })
    }
}

/// The PostgreSQL version rule, from `server_version_num` (e.g. "180007").
fn check_pg_version(version_num: &str, version: &str, min_major: u32) -> Result<String, String> {
    let major = version_num.trim().parse::<u32>().map_err(reason)? / 10_000;
    if major < min_major {
        return Err(format!(
            "PostgreSQL {version} is too old: Kizuna requires {min_major} or newer"
        ));
    }
    Ok(format!("PostgreSQL {version}"))
}

// ── NATS + JetStream ───────────────────────────────────────────────────────

pub struct Nats {
    url: String,
    user: Option<String>,
    password: Option<Secret>,
    client: Mutex<Option<async_nats::Client>>,
}

impl Nats {
    fn new(url: &str, user: Option<String>, password: Option<Secret>) -> Self {
        Self {
            url: url.to_owned(),
            user,
            password,
            client: Mutex::new(None),
        }
    }

    async fn client(&self) -> Result<async_nats::Client, String> {
        let mut slot = self.client.lock().await;
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let options = match (&self.user, &self.password) {
            (Some(user), Some(pw)) => async_nats::ConnectOptions::with_user_and_password(
                user.clone(),
                pw.expose().to_owned(),
            ),
            _ => async_nats::ConnectOptions::new(),
        };
        let client = options
            .name("kizuna-health")
            .connection_timeout(Duration::from_secs(2))
            .connect(&self.url)
            .await
            .map_err(reason)?;
        *slot = Some(client.clone());
        Ok(client)
    }
}

impl Probe for Nats {
    fn name(&self) -> &'static str {
        "nats"
    }
    fn required(&self) -> bool {
        true
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let client = self.client().await?;
            // Fail fast: a dropped connection is known immediately; waiting for a
            // JetStream round-trip would only burn the probe timeout.
            let state = client.connection_state();
            if state != async_nats::connection::State::Connected {
                return Err(format!("disconnected ({state:?}); client is reconnecting"));
            }
            let account = async_nats::jetstream::new(client.clone())
                .query_account()
                .await
                .map_err(|e| format!("JetStream unavailable: {}", reason(e)))?;
            Ok(format!(
                "NATS {} · JetStream on ({} streams)",
                client.server_info().version,
                account.streams
            ))
        })
    }
}

// ── Valkey / Redis (L2 cache) ──────────────────────────────────────────────

pub struct Valkey {
    client: redis::Client,
    conn: Mutex<Option<redis::aio::MultiplexedConnection>>,
}

impl Valkey {
    fn new(url: &str) -> Result<Self> {
        Ok(Self {
            client: redis::Client::open(url).context("invalid [valkey] url")?,
            conn: Mutex::new(None),
        })
    }
}

impl Probe for Valkey {
    fn name(&self) -> &'static str {
        "valkey"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let mut slot = self.conn.lock().await;
            if slot.is_none() {
                *slot = Some(
                    self.client
                        .get_multiplexed_async_connection()
                        .await
                        .map_err(reason)?,
                );
            }
            let Some(conn) = slot.as_mut() else {
                return Err("no connection".into());
            };
            let info: Result<String, _> = redis::cmd("INFO").arg("server").query_async(conn).await;
            match info {
                Ok(info) => Ok(cache_server_version(&info)),
                Err(err) => {
                    *slot = None; // reconnect next round
                    Err(reason(err))
                }
            }
        })
    }
}

/// "Valkey 9.2.1" or "Redis 8.10.3" from `INFO server`.
fn cache_server_version(info: &str) -> String {
    let field = |key: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(key).map(|v| v.trim().to_owned()))
    };
    match (field("valkey_version:"), field("redis_version:")) {
        (Some(v), _) => format!("Valkey {v}"),
        (None, Some(v)) => format!("Redis {v} (protocol-compatible)"),
        (None, None) => "responding".to_owned(),
    }
}

// ── HTTP services ──────────────────────────────────────────────────────────

pub struct OpenBao {
    http: reqwest::Client,
    url: String,
}

impl Probe for OpenBao {
    fn name(&self) -> &'static str {
        "openbao"
    }
    fn required(&self) -> bool {
        true
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            // Ask for 200 on every state so the body is always readable.
            let url = format!(
                "{}/v1/sys/health?uninitcode=200&sealedcode=200&standbyok=true",
                self.url.trim_end_matches('/')
            );
            let body: serde_json::Value = self
                .http
                .get(url)
                .send()
                .await
                .map_err(reason)?
                .json()
                .await
                .map_err(reason)?;
            let version = body["version"].as_str().unwrap_or("?");
            match (body["initialized"].as_bool(), body["sealed"].as_bool()) {
                (Some(true), Some(false)) => Ok(format!("OpenBao {version} · unsealed")),
                (Some(false), _) => Err(format!("OpenBao {version} is not initialised")),
                (_, Some(true)) => Err(format!("OpenBao {version} is sealed")),
                _ => Err("unexpected /v1/sys/health response".into()),
            }
        })
    }
}

pub struct OpenSearch {
    http: reqwest::Client,
    url: String,
    user: String,
    password: Secret,
}

impl Probe for OpenSearch {
    fn name(&self) -> &'static str {
        "opensearch"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let response = self
                .http
                .get(format!(
                    "{}/_cluster/health",
                    self.url.trim_end_matches('/')
                ))
                .basic_auth(&self.user, Some(self.password.expose()))
                .send()
                .await
                .map_err(reason)?;
            if !response.status().is_success() {
                return Err(format!("HTTP {}", response.status()));
            }
            let body: serde_json::Value = response.json().await.map_err(reason)?;
            let status = body["status"].as_str().unwrap_or("unknown");
            let nodes = body["number_of_nodes"].as_u64().unwrap_or(0);
            match status {
                "green" | "yellow" => Ok(format!("cluster {status} · {nodes} node(s)")),
                other => Err(format!("cluster {other}")),
            }
        })
    }
}

pub struct OpenObserve {
    http: reqwest::Client,
    url: String,
}

impl Probe for OpenObserve {
    fn name(&self) -> &'static str {
        "openobserve"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let response = self
                .http
                .get(format!("{}/healthz", self.url.trim_end_matches('/')))
                .send()
                .await
                .map_err(reason)?;
            if response.status().is_success() {
                Ok("healthy".to_owned())
            } else {
                Err(format!("HTTP {}", response.status()))
            }
        })
    }
}

// ── S3 object storage (SeaweedFS) ──────────────────────────────────────────

pub struct S3 {
    store: AmazonS3,
    bucket: String,
}

impl S3 {
    fn new(cfg: &kizuna_config::S3Config) -> Result<Self> {
        let store = AmazonS3Builder::new()
            .with_endpoint(&cfg.endpoint)
            .with_region(&cfg.region)
            .with_bucket_name(&cfg.bucket)
            .with_access_key_id(cfg.access_key.expose())
            .with_secret_access_key(cfg.secret_key.expose())
            .with_virtual_hosted_style_request(false)
            .build()
            .context("invalid [s3] settings")?;
        Ok(Self {
            store,
            bucket: cfg.bucket.clone(),
        })
    }
}

impl Probe for S3 {
    fn name(&self) -> &'static str {
        "s3"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            self.store.list_with_delimiter(None).await.map_err(reason)?;
            Ok(format!("bucket {} reachable", self.bucket))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_version_prefers_valkey_and_falls_back_to_redis() {
        assert_eq!(
            cache_server_version("# Server\r\nvalkey_version:9.2.1\r\nredis_version:7.2.4"),
            "Valkey 9.2.1"
        );
        assert_eq!(
            cache_server_version("redis_version:8.10.3\r\n"),
            "Redis 8.10.3 (protocol-compatible)"
        );
        assert_eq!(cache_server_version("nothing"), "responding");
    }

    #[test]
    fn postgres_older_than_18_is_refused() {
        assert_eq!(
            check_pg_version("180007", "18.7", 18),
            Ok("PostgreSQL 18.7".into())
        );
        let err = check_pg_version("170004", "17.4", 18).unwrap_err();
        assert!(
            err.contains("17.4 is too old") && err.contains("18 or newer"),
            "{err}"
        );
        assert!(check_pg_version("garbage", "?", 18).is_err());
    }

    #[test]
    fn reasons_are_single_line_and_bounded() {
        let long = format!("first line {}\nsecond line", "x".repeat(400));
        let r = reason(long);
        assert!(!r.contains('\n') && r.chars().count() <= 160);
    }
}
