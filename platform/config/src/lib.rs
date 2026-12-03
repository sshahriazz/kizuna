//! Server configuration: one TOML file plus secrets resolved by name.
//!
//! The TOML file holds endpoints and *names* of secrets (`password_secret =
//! "NATS_PASSWORD"`), never secret values. Values come from `KEY=VALUE` files in
//! the secrets directory (`~/.kizuna/secrets/<env>/*.env`, see docs/DEV-SETUP.md),
//! and can be overridden per key with an environment variable of the same name.
//!
//! Platform layer: knows infrastructure endpoints only, no business modules.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// A secret value. Never printed: `Debug` and `Display` show `[redacted]`.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    /// The plain value. Call only where it is handed to a client library.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// Fully resolved configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub server: ServerConfig,
    pub postgres: PostgresConfig,
    pub nats: NatsConfig,
    pub valkey: ValkeyConfig,
    pub opensearch: OpenSearchConfig,
    pub openobserve: OpenObserveConfig,
    pub openbao: OpenBaoConfig,
    pub s3: S3Config,
    pub telemetry: TelemetryConfig,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub listen: String,
}

#[derive(Debug, Clone)]
pub struct PostgresConfig {
    pub url: String,
    /// Minimum PostgreSQL major version the server accepts (docs/03-DATABASE-DESIGN.md §6.1).
    pub min_major_version: u32,
}

#[derive(Debug, Clone)]
pub struct NatsConfig {
    pub url: String,
    pub user: Option<String>,
    pub password: Option<Secret>,
}

#[derive(Debug, Clone)]
pub struct ValkeyConfig {
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct OpenSearchConfig {
    pub url: String,
    pub user: String,
    pub password: Secret,
}

#[derive(Debug, Clone)]
pub struct OpenObserveConfig {
    pub url: String,
    /// OpenObserve organisation (ingestion path `/api/<org>/v1/...`).
    pub org: String,
    /// Ingestion credentials (basic auth). Both or neither.
    pub credentials: Option<(Secret, Secret)>,
}

impl OpenObserveConfig {
    /// OTLP/HTTP base URL; `/v1/traces` etc. are appended by the exporter.
    #[must_use]
    pub fn otlp_endpoint(&self) -> String {
        format!("{}/api/{}", self.url.trim_end_matches('/'), self.org)
    }

    /// Link to one trace in the OpenObserve web UI (route `traces/trace-details`),
    /// with `{trace_id}`, `{from_us}` and `{to_us}` placeholders for the client.
    #[must_use]
    pub fn trace_url_template(&self) -> String {
        format!(
            "{}/web/traces/trace-details?stream=default&org_identifier={}&trace_id={{trace_id}}&from={{from_us}}&to={{to_us}}",
            self.url.trim_end_matches('/'),
            self.org
        )
    }
}

/// Logs, traces and metrics (docs/02-ARCHITECTURE.md §13).
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    /// `deployment.environment.name` on every signal.
    pub environment: String,
    /// Log filter in `tracing` target syntax (`info,kizuna=debug`). `RUST_LOG` overrides.
    pub log: String,
    /// Export to OpenObserve over OTLP. Requires `[openobserve]` credentials.
    pub export: bool,
    /// Fraction of new traces recorded (0.0–1.0). Callers' decisions are honoured.
    pub sample_ratio: f64,
    /// Metric push interval in seconds.
    pub metrics_interval_secs: u64,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            environment: "dev".to_owned(),
            log: "info".to_owned(),
            export: false,
            sample_ratio: 1.0,
            metrics_interval_secs: 10,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpenBaoConfig {
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: Secret,
    pub secret_key: Secret,
}

// ── raw TOML shape ─────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    server: RawServer,
    secrets: RawSecrets,
    postgres: RawPostgres,
    nats: RawNats,
    valkey: RawUrl,
    opensearch: RawOpenSearch,
    openobserve: RawOpenObserve,
    openbao: RawUrl,
    s3: RawS3,
    #[serde(default)]
    telemetry: RawTelemetry,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpenObserve {
    url: String,
    #[serde(default = "default_org")]
    org: String,
    user_secret: Option<String>,
    password_secret: Option<String>,
}

fn default_org() -> String {
    "default".to_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawTelemetry {
    environment: String,
    log: String,
    export: bool,
    sample_ratio: f64,
    metrics_interval_secs: u64,
}

impl Default for RawTelemetry {
    fn default() -> Self {
        let d = TelemetryConfig::default();
        Self {
            environment: d.environment,
            log: d.log,
            export: d.export,
            sample_ratio: d.sample_ratio,
            metrics_interval_secs: d.metrics_interval_secs,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawServer {
    listen: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSecrets {
    dir: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPostgres {
    url: String,
    #[serde(default = "default_pg_major")]
    min_major_version: u32,
}

fn default_pg_major() -> u32 {
    18
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNats {
    url: String,
    user: Option<String>,
    password_secret: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawUrl {
    url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpenSearch {
    url: String,
    user: String,
    password_secret: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawS3 {
    endpoint: String,
    region: String,
    bucket: String,
    access_key_secret: String,
    secret_key_secret: String,
}

/// Where secret values come from: the environment first, then the secrets directory.
#[derive(Debug, Default)]
pub struct SecretSource {
    dir: Option<PathBuf>,
    files: HashMap<String, String>,
}

impl SecretSource {
    /// Reads every `*.env` file in `dir` (a missing dir is not an error: env vars may cover it).
    pub fn from_dir(dir: &Path) -> Result<Self> {
        let mut files = HashMap::new();
        if dir.is_dir() {
            let mut paths: Vec<_> = std::fs::read_dir(dir)
                .with_context(|| format!("reading secrets dir {}", dir.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "env"))
                .collect();
            paths.sort();
            for path in paths {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                for (k, v) in parse_env_file(&text) {
                    files.insert(k, v);
                }
            }
        }
        Ok(Self {
            dir: Some(dir.to_path_buf()),
            files,
        })
    }

    /// A source with explicit values (tests, tooling). Environment variables still win.
    #[must_use]
    pub fn from_pairs<K: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self {
            dir: None,
            files: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }

    /// Resolves a secret by name: `$NAME` from the environment, else the files.
    pub fn get(&self, name: &str) -> Result<Secret> {
        if let Ok(v) = std::env::var(name)
            && !v.is_empty()
        {
            return Ok(Secret(v));
        }
        match self.files.get(name) {
            Some(v) => Ok(Secret(v.clone())),
            None => bail!(
                "secret `{name}` not found in the environment or in {} (run deploy/dokploy/scripts/pull-dev-secrets.sh)",
                self.dir
                    .as_deref()
                    .map_or_else(|| "<no secrets dir>".into(), |d| d.display().to_string())
            ),
        }
    }
}

/// Parses `KEY=VALUE` lines; ignores blanks and `#` comments.
#[must_use]
pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

/// Expands a leading `~/` to the home directory.
#[must_use]
pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl Config {
    /// Loads a config file and resolves its secrets.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file {}", path.display()))?;
        let raw: RawConfig =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let secrets = SecretSource::from_dir(&expand_home(&raw.secrets.dir))?;
        Self::resolve(raw, &secrets)
    }

    /// Parses config text with an explicit secret source (used by tests).
    pub fn from_str_with(text: &str, secrets: &SecretSource) -> Result<Self> {
        let raw: RawConfig = toml::from_str(text).context("parsing config")?;
        Self::resolve(raw, secrets)
    }

    fn resolve(raw: RawConfig, secrets: &SecretSource) -> Result<Self> {
        let nats_password = raw
            .nats
            .password_secret
            .as_deref()
            .map(|n| secrets.get(n))
            .transpose()?;
        if raw.nats.user.is_some() != nats_password.is_some() {
            bail!("[nats] user and password_secret must be set together");
        }
        let observe_credentials = match (
            &raw.openobserve.user_secret,
            &raw.openobserve.password_secret,
        ) {
            (Some(user), Some(password)) => Some((secrets.get(user)?, secrets.get(password)?)),
            (None, None) => None,
            _ => bail!("[openobserve] user_secret and password_secret must be set together"),
        };
        if raw.telemetry.export && observe_credentials.is_none() {
            bail!("[telemetry] export = true needs [openobserve] user_secret and password_secret");
        }
        if !(0.0..=1.0).contains(&raw.telemetry.sample_ratio) {
            bail!("[telemetry] sample_ratio must be between 0.0 and 1.0");
        }
        if raw.telemetry.metrics_interval_secs == 0 {
            bail!("[telemetry] metrics_interval_secs must be at least 1");
        }
        Ok(Self {
            server: ServerConfig {
                listen: raw.server.listen,
            },
            postgres: PostgresConfig {
                url: raw.postgres.url,
                min_major_version: raw.postgres.min_major_version,
            },
            nats: NatsConfig {
                url: raw.nats.url,
                user: raw.nats.user,
                password: nats_password,
            },
            valkey: ValkeyConfig {
                url: raw.valkey.url,
            },
            opensearch: OpenSearchConfig {
                url: raw.opensearch.url,
                user: raw.opensearch.user,
                password: secrets.get(&raw.opensearch.password_secret)?,
            },
            openobserve: OpenObserveConfig {
                url: raw.openobserve.url,
                org: raw.openobserve.org,
                credentials: observe_credentials,
            },
            openbao: OpenBaoConfig {
                url: raw.openbao.url,
            },
            s3: S3Config {
                endpoint: raw.s3.endpoint,
                region: raw.s3.region,
                bucket: raw.s3.bucket,
                access_key: secrets.get(&raw.s3.access_key_secret)?,
                secret_key: secrets.get(&raw.s3.secret_key_secret)?,
            },
            telemetry: TelemetryConfig {
                environment: raw.telemetry.environment,
                log: raw.telemetry.log,
                export: raw.telemetry.export,
                sample_ratio: raw.telemetry.sample_ratio,
                metrics_interval_secs: raw.telemetry.metrics_interval_secs,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
        [server]
        listen = "127.0.0.1:7400"
        [secrets]
        dir = "~/.kizuna/secrets/test"
        [postgres]
        url = "postgres://localhost/kizuna_test"
        [nats]
        url = "nats://127.0.0.1:4222"
        [valkey]
        url = "redis://127.0.0.1:6379"
        [opensearch]
        url = "https://search.example"
        user = "admin"
        password_secret = "TEST_OS_PASSWORD"
        [openobserve]
        url = "https://observe.example"
        [openbao]
        url = "https://vault.example"
        [s3]
        endpoint = "https://s3.example"
        region = "us-east-1"
        bucket = "kizuna-test-files"
        access_key_secret = "TEST_S3_AK"
        secret_key_secret = "TEST_S3_SK"
    "#;

    fn secrets() -> SecretSource {
        SecretSource {
            dir: None,
            files: parse_env_file(
                "TEST_OS_PASSWORD=os-pw\nTEST_S3_AK=ak\n# comment\nTEST_S3_SK=sk\n",
            )
            .into_iter()
            .collect(),
        }
    }

    #[test]
    fn resolves_secrets_by_name_and_defaults_pg_major() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.opensearch.password.expose(), "os-pw");
        assert_eq!(c.s3.access_key.expose(), "ak");
        assert_eq!(c.postgres.min_major_version, 18);
        assert!(c.nats.user.is_none() && c.nats.password.is_none());
    }

    #[test]
    fn secrets_never_appear_in_debug_output() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        let dbg = format!("{c:?}");
        assert!(
            !dbg.contains("os-pw") && !dbg.contains("\"sk\""),
            "secret leaked: {dbg}"
        );
        assert!(dbg.contains("[redacted]"));
    }

    #[test]
    fn missing_secret_names_the_key_not_a_value() {
        let err = Config::from_str_with(SAMPLE, &SecretSource::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("TEST_OS_PASSWORD"), "{err}");
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let bad = SAMPLE.replace("[valkey]", "[valkey]\ntypo = 1");
        assert!(Config::from_str_with(&bad, &secrets()).is_err());
    }

    #[test]
    fn telemetry_defaults_to_stdout_only() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert!(!c.telemetry.export);
        assert_eq!(c.telemetry.log, "info");
        assert!(c.openobserve.credentials.is_none());
        assert_eq!(
            c.openobserve.otlp_endpoint(),
            "https://observe.example/api/default"
        );
    }

    #[test]
    fn telemetry_export_requires_openobserve_credentials() {
        let export = SAMPLE.to_owned() + "\n[telemetry]\nexport = true\n";
        let err = Config::from_str_with(&export, &secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("user_secret"), "{err}");

        let with_creds = export.replace(
            "url = \"https://observe.example\"",
            "url = \"https://observe.example/\"\norg = \"kz\"\nuser_secret = \"TEST_OS_PASSWORD\"\npassword_secret = \"TEST_S3_SK\"",
        );
        let c = Config::from_str_with(&with_creds, &secrets()).unwrap();
        assert!(c.telemetry.export);
        assert_eq!(
            c.openobserve.otlp_endpoint(),
            "https://observe.example/api/kz"
        );
        assert!(!format!("{c:?}").contains("os-pw"));
    }

    #[test]
    fn env_file_parsing_ignores_comments_and_blanks() {
        assert_eq!(
            parse_env_file("# x\n\nA=1\nB = two=2\n"),
            vec![("A".into(), "1".into()), ("B".into(), "two=2".into())]
        );
    }
}
