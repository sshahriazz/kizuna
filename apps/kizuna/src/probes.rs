//! Concrete dependency probes, wired from configuration.
//!
//! Required (the node must not take traffic without it): PostgreSQL ≥ 18,
//! and nothing else (ADR 034).
//! Optional (the node degrades but keeps serving chat): NATS with JetStream,
//! OpenBao (initialised + unsealed), Valkey, OpenSearch, OpenObserve, S3
//! object storage, ZITADEL (sign-in) and SpiceDB (permissions). See
//! docs/02-ARCHITECTURE.md §10.
//!
//! While serving, Postgres, NATS and OpenBao are checked through their
//! circuit breakers ([`guarded`]): a failing one opens its breaker (shown by
//! `kizuna ops tree`), and nothing restarts (slice 2.1).

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use kizuna_config::{Config, Secret, SpiceDbConfig};
use kizuna_health::{CheckFuture, Probe};
use kizuna_kernel::{Breaker, BreakerConfig};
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
        Arc::new(Valkey::new(&cfg.valkey.url, cfg.valkey.password.as_ref())?),
        Arc::new(OpenSearch {
            http: http.clone(),
            url: cfg.opensearch.url.clone(),
            user: cfg.opensearch.user.clone(),
            password: cfg.opensearch.password.clone(),
        }),
        Arc::new(OpenObserve {
            http: http.clone(),
            url: cfg.openobserve.url.clone(),
        }),
        Arc::new(S3::new(&cfg.s3)?),
        Arc::new(Zitadel {
            http,
            issuer: cfg.zitadel.issuer.clone(),
        }),
        Arc::new(SpiceDb::new(&cfg.spicedb)?),
    ])
}

/// The dependencies that get a circuit breaker, and how they trip.
pub const GUARDED: [&str; 3] = ["postgres", "nats", "openbao"];

/// Each breaker gives up on a call before the probe's own timeout, so a hung
/// dependency counts as a failure rather than a call the caller dropped.
pub fn breaker_config(probe_timeout: Duration) -> BreakerConfig {
    BreakerConfig {
        failures_to_open: 3,
        open_for: Duration::from_secs(1),
        call_timeout: probe_timeout.mul_f32(2.0 / 3.0),
    }
}

/// `probes`, with the [`GUARDED`] ones checked through their breaker.
pub fn guarded(
    probes: Vec<Arc<dyn Probe>>,
    breaker: impl Fn(&'static str) -> Breaker,
) -> Vec<Arc<dyn Probe>> {
    probes
        .into_iter()
        .map(|probe| {
            if GUARDED.contains(&probe.name()) {
                let breaker = breaker(probe.name());
                Arc::new(Guarded { probe, breaker }) as Arc<dyn Probe>
            } else {
                probe
            }
        })
        .collect()
}

/// A probe checked through its dependency's circuit breaker.
struct Guarded {
    probe: Arc<dyn Probe>,
    breaker: Breaker,
}

impl Probe for Guarded {
    fn name(&self) -> &'static str {
        self.probe.name()
    }
    fn required(&self) -> bool {
        self.probe.required()
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            self.breaker
                .call(self.probe.check())
                .await
                .map_err(|e| e.to_string())
        })
    }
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
            let row = sqlx::query!(
                r#"select current_setting('server_version_num') as "num!",
                          current_setting('server_version') as "version!""#,
            )
            .fetch_one(&self.pool)
            .await
            .map_err(reason)?;
            let detail = check_pg_version(&row.num, &row.version, self.min_major)?;
            // The schema is part of the database being ready: `kizuna
            // migrate` applies it (the serving role can't).
            let identity = kizuna_module_identity::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let access = kizuna_module_access::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let directory = kizuna_module_directory::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let conversation = kizuna_module_conversation::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let crypto = kizuna_module_crypto::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let messaging = kizuna_module_messaging::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let infra = kizuna_module_infra::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let readstate = kizuna_module_readstate::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let media = kizuna_module_media::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let compliance = kizuna_module_compliance::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let audit = kizuna_module_audit::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let jobs = kizuna_module_jobs::pending_migrations(&self.pool)
                .await
                .map_err(reason)?;
            let pending = identity.len()
                + access.len()
                + directory.len()
                + conversation.len()
                + crypto.len()
                + messaging.len()
                + infra.len()
                + readstate.len()
                + media.len()
                + compliance.len()
                + audit.len()
                + jobs.len();
            if pending == 0 {
                Ok(detail)
            } else {
                Err(format!(
                    "{detail}: {pending} migration(s) pending (identity {identity:?}, access {access:?}, directory {directory:?}, conversation {conversation:?}, crypto {crypto:?}, messaging {messaging:?}, infra {infra:?}, readstate {readstate:?}, media {media:?}, compliance {compliance:?}, audit {audit:?}, jobs {jobs:?}); run `kizuna migrate`"
                ))
            }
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
        false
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
    fn new(url: &str, password: Option<&Secret>) -> Result<Self> {
        use redis::IntoConnectionInfo as _;
        let mut info = url.into_connection_info().context("invalid [valkey] url")?;
        if let Some(password) = password {
            let settings = info
                .redis_settings()
                .clone()
                .set_password(password.expose());
            info = info.set_redis_settings(settings);
        }
        Ok(Self {
            client: redis::Client::open(info).context("invalid [valkey] url")?,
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
        false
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

// ── ZITADEL (identity, ADR 027) ────────────────────────────────────────────

/// Reads the OIDC discovery document: ZITADEL is up, it is the issuer kizuna
/// expects (tokens are checked against it in slice 3.1), and it offers PKCE.
pub struct Zitadel {
    http: reqwest::Client,
    issuer: String,
}

impl Probe for Zitadel {
    fn name(&self) -> &'static str {
        "zitadel"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let response = self
                .http
                .get(format!("{}/.well-known/openid-configuration", self.issuer))
                .send()
                .await
                .map_err(reason)?;
            if !response.status().is_success() {
                return Err(format!("HTTP {}", response.status()));
            }
            let discovery: serde_json::Value = response.json().await.map_err(reason)?;
            check_discovery(&discovery, &self.issuer)
        })
    }
}

fn check_discovery(discovery: &serde_json::Value, issuer: &str) -> Result<String, String> {
    let theirs = discovery["issuer"].as_str().unwrap_or_default();
    if theirs.trim_end_matches('/') != issuer {
        return Err(format!("issuer is {theirs:?}, expected {issuer:?}"));
    }
    let pkce = discovery["code_challenge_methods_supported"]
        .as_array()
        .is_some_and(|methods| methods.iter().any(|m| m == "S256"));
    if !pkce {
        return Err("no PKCE (S256) in its discovery document".to_owned());
    }
    Ok("OIDC issuer ok · PKCE S256".to_owned())
}

// ── SpiceDB (permissions, ADR 028) ─────────────────────────────────────────

/// Reads the schema with the preshared key: SpiceDB is up, takes our key,
/// and has this build's schema (`kizuna migrate` loads it). Not required
/// for readiness: permission checks fail closed on their own (slice 2.9).
pub struct SpiceDb {
    schema: kizuna_contract_authz::SchemaClient,
}

impl SpiceDb {
    /// Connects lazily: building it never waits for SpiceDB.
    pub fn new(cfg: &SpiceDbConfig) -> Result<Self> {
        let mut endpoint = tonic::transport::Endpoint::from_shared(cfg.endpoint.clone())
            .context("[spicedb] endpoint")?
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(2));
        if cfg.endpoint.starts_with("https://") {
            endpoint = endpoint
                .tls_config(tonic::transport::ClientTlsConfig::new().with_webpki_roots())
                .context("[spicedb] TLS")?;
        }
        let bearer = kizuna_contract_authz::Bearer::new(cfg.preshared_key.expose())
            .map_err(anyhow::Error::msg)
            .context("[spicedb] preshared key")?;
        Ok(Self {
            schema: kizuna_contract_authz::Clients::new(endpoint.connect_lazy(), bearer).schema,
        })
    }
}

impl Probe for SpiceDb {
    fn name(&self) -> &'static str {
        "spicedb"
    }
    fn required(&self) -> bool {
        false
    }
    fn check(&self) -> CheckFuture<'_> {
        Box::pin(async move {
            let answer = self
                .schema
                .clone()
                .read_schema(kizuna_contract_authz::spicedb::ReadSchemaRequest {})
                .await;
            schema_detail(answer.map(|r| r.into_inner().schema_text))
        })
    }
}

fn schema_detail(answer: Result<String, tonic::Status>) -> Result<String, String> {
    use tonic::Code;
    match answer {
        Ok(schema) => {
            let theirs = kizuna_contract_authz::shape(&schema);
            let ours = kizuna_contract_authz::shape(kizuna_contract_authz::SCHEMA);
            let definitions = ours.iter().filter(|n| !n.contains('/')).count();
            if theirs == ours {
                Ok(format!("schema current ({definitions} definitions)"))
            } else {
                let missing = ours.difference(&theirs).count();
                let extra = theirs.difference(&ours).count();
                Err(format!(
                    "schema differs from this build ({missing} missing, {extra} extra); run `kizuna migrate`"
                ))
            }
        }
        Err(status) if status.code() == Code::NotFound => {
            Err("no schema; run `kizuna migrate`".to_owned())
        }
        Err(status)
            if matches!(
                status.code(),
                Code::Unauthenticated | Code::PermissionDenied
            ) =>
        {
            Err("the preshared key was refused".to_owned())
        }
        Err(status) => Err(reason(format!("{:?}: {}", status.code(), status.message()))),
    }
}

// ── S3 object storage (SeaweedFS) ──────────────────────────────────────────

pub struct S3 {
    store: AmazonS3,
    bucket: String,
}

/// The `[s3]` bucket as an object store (the probe's, and files', 11.1).
///
/// # Errors
/// The settings are invalid.
pub(crate) fn s3_store(cfg: &kizuna_config::S3Config) -> Result<AmazonS3> {
    AmazonS3Builder::new()
        .with_endpoint(&cfg.endpoint)
        .with_region(&cfg.region)
        .with_bucket_name(&cfg.bucket)
        .with_access_key_id(cfg.access_key.expose())
        .with_secret_access_key(cfg.secret_key.expose())
        .with_virtual_hosted_style_request(false)
        // Plain HTTP only where the endpoint says so (the private network
        // inside a deployment); prod config refuses it to remote hosts.
        .with_allow_http(cfg.endpoint.starts_with("http://"))
        .build()
        .context("invalid [s3] settings")
}

impl S3 {
    fn new(cfg: &kizuna_config::S3Config) -> Result<Self> {
        let store = s3_store(cfg)?;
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
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    /// A dependency that is up or down, counting the checks that reach it.
    struct Flaky {
        up: Arc<AtomicBool>,
        reached: Arc<AtomicU32>,
    }

    impl Probe for Flaky {
        fn name(&self) -> &'static str {
            "postgres"
        }
        fn required(&self) -> bool {
            true
        }
        fn check(&self) -> CheckFuture<'_> {
            Box::pin(async move {
                self.reached.fetch_add(1, Ordering::SeqCst);
                if self.up.load(Ordering::SeqCst) {
                    Ok("PostgreSQL 18.7".into())
                } else {
                    Err("connection refused".into())
                }
            })
        }
    }

    #[tokio::test]
    async fn a_failing_dependency_opens_its_breaker_and_recovers_without_restarts() {
        let kernel = kizuna_kernel::Kernel::start();
        let up = Arc::new(AtomicBool::new(false));
        let reached = Arc::new(AtomicU32::new(0));
        let config = BreakerConfig {
            open_for: Duration::from_millis(50),
            ..breaker_config(Duration::from_millis(1_500))
        };
        let probes = guarded(
            vec![Arc::new(Flaky {
                up: Arc::clone(&up),
                reached: Arc::clone(&reached),
            })],
            |name| kernel.breaker(name, config),
        );
        let probe = &probes[0];
        assert_eq!((probe.name(), probe.required()), ("postgres", true));
        for _ in 0..3 {
            assert_eq!(probe.check().await.unwrap_err(), "connection refused");
        }
        // Open: fails fast without reaching the dependency.
        let fast = probe.check().await.unwrap_err();
        assert!(
            fast.starts_with("unavailable: circuit breaker open"),
            "{fast}"
        );
        assert_eq!(reached.load(Ordering::SeqCst), 3);
        assert_eq!(
            kernel.tree().snapshot().breakers[0].state,
            kizuna_kernel::BreakerState::Open
        );
        // The dependency is back; after the wait, the trial closes it.
        up.store(true, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(probe.check().await.unwrap(), "PostgreSQL 18.7");
        let tree = kernel.tree().snapshot();
        assert_eq!(tree.breakers[0].state, kizuna_kernel::BreakerState::Closed);
        assert_eq!(tree.breakers[0].opened, 1);
    }

    #[test]
    fn only_postgres_decides_readiness() {
        let cfg = kizuna_config::Config::from_str_with(
            include_str!("../../../config/kizuna.dev.toml"),
            &kizuna_config::SecretSource::from_pairs([
                ("OPENSEARCH_ADMIN_PASSWORD", "placeholder"),
                ("S3_APP_ACCESS_KEY", "placeholder"),
                ("S3_APP_SECRET_KEY", "placeholder"),
                ("OPENOBSERVE_ROOT_EMAIL", "placeholder"),
                ("OPENOBSERVE_ROOT_PASSWORD", "placeholder"),
                ("KIZUNA_DB_APP_PASSWORD", "placeholder"),
                ("KIZUNA_DB_MIGRATOR_PASSWORD", "placeholder"),
                ("SPICEDB_PRESHARED_KEY", "placeholder"),
                ("ZITADEL_SERVICE_KEY", "placeholder"),
            ]),
        )
        .unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = rt.enter();
        let required: Vec<&str> = all(&cfg)
            .unwrap()
            .iter()
            .filter(|p| p.required())
            .map(|p| p.name())
            .collect();
        assert_eq!(required, ["postgres"], "ADR 034");
    }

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
    fn zitadel_must_be_the_expected_issuer_with_pkce() {
        let issuer = "https://idm-dev.bitbound.app";
        let good = serde_json::json!({
            "issuer": "https://idm-dev.bitbound.app",
            "code_challenge_methods_supported": ["S256"],
        });
        assert_eq!(
            check_discovery(&good, issuer).unwrap(),
            "OIDC issuer ok · PKCE S256"
        );
        let other = serde_json::json!({
            "issuer": "https://idm.bitbound.app",
            "code_challenge_methods_supported": ["S256"],
        });
        assert!(
            check_discovery(&other, issuer)
                .unwrap_err()
                .contains("expected")
        );
        let plain =
            serde_json::json!({"issuer": issuer, "code_challenge_methods_supported": ["plain"]});
        assert!(
            check_discovery(&plain, issuer)
                .unwrap_err()
                .contains("PKCE")
        );
        assert!(check_discovery(&serde_json::json!({}), issuer).is_err());
    }

    #[test]
    fn spicedb_answers_map_to_details() {
        assert_eq!(
            schema_detail(Ok(kizuna_contract_authz::SCHEMA.to_owned())).unwrap(),
            "schema current (4 definitions)"
        );
        let old = "definition user {}\n\n/** a channel */\ndefinition channel {\n relation member: user\n}";
        let differs = schema_detail(Ok(old.to_owned())).unwrap_err();
        assert!(
            differs.starts_with("schema differs from this build"),
            "{differs}"
        );
        assert!(differs.ends_with("run `kizuna migrate`"), "{differs}");
        assert_eq!(
            schema_detail(Err(tonic::Status::not_found("No schema has been defined"))).unwrap_err(),
            "no schema; run `kizuna migrate`"
        );
        assert_eq!(
            schema_detail(Err(tonic::Status::unauthenticated("invalid preshared key")))
                .unwrap_err(),
            "the preshared key was refused"
        );
        let down = schema_detail(Err(tonic::Status::unavailable("tcp connect error"))).unwrap_err();
        assert!(down.starts_with("Unavailable"), "{down}");
    }

    #[tokio::test]
    async fn spicedb_unreachable_fails_fast_without_the_key_in_the_reason() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let probe = SpiceDb::new(&SpiceDbConfig {
            endpoint: format!("http://127.0.0.1:{port}"),
            preshared_key: Secret::new("not-the-key-xyzzy"),
        })
        .unwrap();
        let started = std::time::Instant::now();
        let err = probe.check().await.unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        assert!(!err.contains("xyzzy"), "{err}");
    }

    #[test]
    fn reasons_are_single_line_and_bounded() {
        let long = format!("first line {}\nsecond line", "x".repeat(400));
        let r = reason(long);
        assert!(!r.contains('\n') && r.chars().count() <= 160);
    }
}
