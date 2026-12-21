//! Server configuration, layered (slice 0.4):
//!
//! 1. **TOML file**: endpoints, settings and the *names* of secrets
//!    (`password_secret = "NATS_PASSWORD"`), never secret values.
//! 2. **Environment overrides** for any setting: `KIZUNA__SECTION__KEY=value`
//!    (e.g. `KIZUNA__SERVER__LISTEN=0.0.0.0:7400`, `KIZUNA__DEPLOYMENT__MODE=prod`).
//! 3. **Secrets by name**, first match wins: the environment variable `$NAME` →
//!    **OpenBao** KV v2 (`[openbao] kv_paths`, AppRole login) → `KEY=VALUE` files in
//!    the secrets directory (`~/.kizuna/secrets/<env>/*.env`, dev only).
//!
//! `[deployment] mode = "prod"` turns on guards that refuse to boot an unsafe
//! configuration (docs/01-SOFTWARE-DESIGN.md §8). Platform layer: infrastructure
//! endpoints only, no business modules.

mod compliance;
mod mail;
mod openbao;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub use compliance::ComplianceConfig;
pub use mail::{MailConfig, SmtpConfig, SmtpTls};

pub use openbao::AppRole;

/// Prefix of environment variables that override settings: `KIZUNA__SECTION__KEY`.
pub const ENV_OVERRIDE_PREFIX: &str = "KIZUNA__";
/// AppRole credentials in the environment (production containers).
pub const OPENBAO_ROLE_ID_ENV: &str = "OPENBAO_ROLE_ID";
pub const OPENBAO_SECRET_ID_ENV: &str = "OPENBAO_SECRET_ID";
const OPENBAO_TIMEOUT: Duration = Duration::from_secs(5);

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
    pub zitadel: ZitadelConfig,
    pub spicedb: SpiceDbConfig,
    pub telemetry: TelemetryConfig,
    pub deployment: DeploymentConfig,
    pub auth: AuthConfig,
    pub clients: ClientsConfig,
    pub gateway: GatewayConfig,
    pub directory: DirectoryConfig,
    pub geoip: GeoIpConfig,
    /// Outgoing mail (13.4); off unless `[mail] smtp_host` is set.
    pub mail: MailConfig,
    /// Data-subject requests (14.x): the erasure ledger's subject key.
    pub compliance: ComplianceConfig,
    /// Where each secret came from (names only, never values).
    pub secret_origins: BTreeMap<String, SecretOrigin>,
    /// Non-fatal problems found while loading (dev fallbacks). Log them once
    /// telemetry is up.
    pub warnings: Vec<String>,
}

/// `dev` allows conveniences (fake auth, secrets on disk); `prod` refuses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeploymentMode {
    #[default]
    Dev,
    Prod,
}

impl DeploymentMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Prod => "prod",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeploymentConfig {
    pub mode: DeploymentMode,
    /// Free-form environment name shown everywhere (`dev`, `staging`, `prod`, …):
    /// the desktop badge, `deployment.environment.name` on telemetry. Staging runs
    /// with `mode = "prod"`.
    pub environment: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfig {
    /// A fake token verifier instead of ZITADEL, for tests and `--dev`
    /// (slice 3.1, ADR 027). Never allowed in prod mode.
    pub fake_auth: bool,
}

/// Which desktop apps may connect (slice 2.2, ADR 035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientsConfig {
    /// The oldest app version accepted; older apps are told to update.
    /// Compared on major.minor.patch (a `0.2.0-dev.3` build counts as 0.2.0).
    pub min_version: semver::Version,
    /// Where an app that must update gets the new version.
    pub release_url: String,
    /// The URL scheme the apps this server serves register (`kizuna`, or
    /// `kizuna-dev` for Kizuna Dev): an invite link's page opens the app with it.
    pub app_scheme: String,
}

/// The WebSocket gateway's admission and per-IP limits (slice 2.3; docs/02 §8).
/// Per-session command limits are in code (`kizuna::gateway::limits`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayConfig {
    /// Sessions this node takes; past it, new ones get `Control.Reconnect`.
    pub max_sessions: u32,
    /// New connections per IP address per minute (HTTP 429 past it)…
    pub ip_connects_per_minute: u32,
    /// …with this many at once.
    pub ip_connect_burst: u32,
    /// Open sessions per IP address (HTTP 429 past it).
    pub ip_max_sessions: u32,
    /// Where the client's address is, behind a proxy that sets it (e.g.
    /// `cf-connecting-ip` behind Cloudflare); the last value counts. `None`:
    /// the TCP peer. Only set it when nothing else can reach the node.
    pub client_ip_header: Option<String>,
}

/// Who may create workspaces on this server (slice 4.1). Everyone by
/// default: whoever signs up may start their own workspace and owns it
/// (owner decision 2026-12-05, replacing admins-only of 2026-12-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceCreation {
    /// Server admins only: people holding the `kizuna_admin` role at the
    /// identity server (a server that wants it).
    Admins,
    /// Every signed-in person.
    #[default]
    Everyone,
}

/// Workspaces (slice 4.1; docs/03 §5.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryConfig {
    pub workspace_creation: WorkspaceCreation,
    /// The cell new workspaces' data lives in (`directory.workspaces.
    /// data_region`); one cell until multi-region.
    pub data_region: String,
    /// Which public communities Discover lists (slice 4.8).
    pub discover: DiscoverConfig,
}

/// Discover's listing thresholds (slice 4.8; `[directory]
/// discover_min_age_hours`, `discover_min_members`). A self-hosted
/// server lists only its own communities, so the bar is low (workspace
/// kinds §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscoverConfig {
    /// How old a community must be to be listed, in hours (default a day).
    pub min_age_hours: u32,
    /// How many members it must have (default 1: its owner).
    pub min_members: u32,
}

impl Default for DiscoverConfig {
    fn default() -> Self {
        Self {
            min_age_hours: 24,
            min_members: 1,
        }
    }
}

/// Session places (slice 3.7): an IP-location database (DB-IP Lite, CC BY
/// 4.0; owner decision 2026-12-06), read whole into memory (about 130 MB).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GeoIpConfig {
    /// The `.mmdb` file; `None`: no places ("Unknown place").
    pub database: Option<PathBuf>,
    /// Download it monthly from DB-IP when missing or a month old.
    pub download: bool,
}

/// The release page apps are sent to when they must update.
pub const DEFAULT_RELEASE_URL: &str = "https://github.com/sshahriazz/kizuna/releases";

/// The app scheme `[clients] app_scheme` defaults to: the prod app's.
pub const DEFAULT_APP_SCHEME: &str = "kizuna";

/// Whether `scheme` is a URL scheme an app can register: a lower-case letter,
/// then lower-case letters, digits, `+`, `-` or `.`, at most 32 in all.
fn is_url_scheme(scheme: &str) -> bool {
    scheme.len() <= 32
        && scheme
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase())
        && scheme.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')
        })
}

/// Where a secret value was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SecretOrigin {
    /// An environment variable of the same name.
    Env,
    /// OpenBao KV v2.
    OpenBao,
    /// A `KEY=VALUE` file in the secrets directory (dev only).
    File,
}

impl SecretOrigin {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::OpenBao => "openbao",
            Self::File => "file",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub listen: String,
    /// The operators' listener (`/opsz`, read by `kizuna ops tree`): always
    /// a loopback address, so only someone on the machine (or in the
    /// container) can reach it.
    pub admin_listen: std::net::SocketAddr,
    /// Chaos tooling (slice 2.6, `tools/chaos`): the admin listener also
    /// kills a task or drops a session on purpose. For dev and staging
    /// only; refused when the environment is `prod`.
    pub chaos: bool,
}

/// Where the operators' listener binds unless `[server] admin_listen` says otherwise.
pub const DEFAULT_ADMIN_LISTEN: &str = "127.0.0.1:7401";

#[derive(Debug, Clone)]
pub struct PostgresConfig {
    /// Connection URL without the password (user, host, database, sslmode).
    pub url: String,
    /// The role's password, by secret name (`password_secret`); none for
    /// local trust or peer authentication.
    pub password: Option<Secret>,
    /// Minimum PostgreSQL major version the server accepts (docs/03-DATABASE-DESIGN.md §6.1).
    pub min_major_version: u32,
    /// The schema owner `kizuna migrate` logs in as (`migrator_user`,
    /// `migrator_password_secret`); same host and database as `url`. Never
    /// used by `kizuna serve`.
    pub migrator: Option<DbLogin>,
}

/// Another role on the same database.
#[derive(Debug, Clone)]
pub struct DbLogin {
    pub user: String,
    pub password: Option<Secret>,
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
    /// `requirepass` (the dev server's Valkey); never in the URL.
    pub password: Option<Secret>,
}

/// The identity provider (ADR 027): ZITADEL, over OIDC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZitadelConfig {
    /// The OIDC issuer, `https://idm-dev.bitbound.app` in dev. Permanent:
    /// passkeys are bound to its host.
    pub issuer: String,
    /// The desktop app's public client (PKCE, no secret), made by
    /// `deploy/dokploy/scripts/zitadel-configure.sh`; the audience of the ID
    /// tokens kizuna accepts (slice 3.1).
    pub desktop_client_id: String,
    /// kizuna's read-only service user `kizuna-server` (its JSON key, as
    /// ZITADEL issued it), for the 10-minute account re-check (slice 3.3).
    /// `None`: no re-check (dev without the key; prod refuses).
    pub service_key: Option<Secret>,
}

/// The authorization service (ADR 028): SpiceDB, over gRPC.
#[derive(Debug, Clone)]
pub struct SpiceDbConfig {
    /// `https://…` (TLS) or `http://…` (plaintext on a private network).
    pub endpoint: String,
    pub preshared_key: Secret,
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
    /// Where alerts are emailed (`kizuna doctor --apply-observability` sets
    /// up that destination); it must belong to a member of the OpenObserve
    /// organisation. None: the account in `credentials` gets them.
    pub alert_email: Option<String>,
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
    /// KV v2 mount holding application secrets.
    pub kv_mount: String,
    /// Paths under the mount read at startup (e.g. `dev/app/infra`). Empty = OpenBao
    /// is not used as a secrets source.
    pub kv_paths: Vec<String>,
    /// The Transit key that wraps the data keys of stored content (slice 6.1,
    /// ADR 034): `kizuna-<env>-kek`. `None`: messages can't be sent.
    pub transit_key: Option<String>,
    /// The AppRole the server logs in with (KV at startup, Transit while it
    /// runs); `None` when neither is configured or no credentials were found.
    pub approle: Option<AppRole>,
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
    valkey: RawValkey,
    opensearch: RawOpenSearch,
    openobserve: RawOpenObserve,
    openbao: RawOpenBao,
    s3: RawS3,
    zitadel: RawZitadel,
    spicedb: RawSpiceDb,
    #[serde(default)]
    telemetry: RawTelemetry,
    #[serde(default)]
    deployment: RawDeployment,
    #[serde(default)]
    auth: RawAuth,
    #[serde(default)]
    clients: RawClients,
    #[serde(default)]
    gateway: RawGateway,
    #[serde(default)]
    directory: RawDirectory,
    #[serde(default)]
    geoip: RawGeoIp,
    #[serde(default)]
    mail: mail::RawMail,
    #[serde(default)]
    compliance: compliance::RawCompliance,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawGeoIp {
    database: String,
    download: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawDirectory {
    workspace_creation: WorkspaceCreation,
    data_region: String,
    discover_min_age_hours: u32,
    discover_min_members: u32,
}

impl Default for RawDirectory {
    fn default() -> Self {
        let discover = DiscoverConfig::default();
        Self {
            workspace_creation: WorkspaceCreation::Everyone,
            data_region: "main".to_owned(),
            discover_min_age_hours: discover.min_age_hours,
            discover_min_members: discover.min_members,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawGateway {
    max_sessions: u32,
    ip_connects_per_minute: u32,
    ip_connect_burst: u32,
    ip_max_sessions: u32,
    client_ip_header: Option<String>,
}

impl Default for RawGateway {
    fn default() -> Self {
        Self {
            max_sessions: 10_000,
            ip_connects_per_minute: 60,
            ip_connect_burst: 20,
            ip_max_sessions: 50,
            client_ip_header: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawClients {
    min_version: String,
    release_url: String,
    app_scheme: String,
}

impl Default for RawClients {
    fn default() -> Self {
        Self {
            min_version: "0.1.0".to_owned(),
            release_url: DEFAULT_RELEASE_URL.to_owned(),
            app_scheme: DEFAULT_APP_SCHEME.to_owned(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawDeployment {
    mode: DeploymentMode,
    environment: String,
}

impl Default for RawDeployment {
    fn default() -> Self {
        Self {
            mode: DeploymentMode::Dev,
            environment: "dev".to_owned(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawAuth {
    fake_auth: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpenBao {
    url: String,
    #[serde(default = "default_kv_mount")]
    kv_mount: String,
    #[serde(default)]
    kv_paths: Vec<String>,
    /// The Transit key for data keys (`kizuna-<env>-kek`); unset, no sending.
    transit_key: Option<String>,
    /// AppRole JSON (`role_id`, `secret_id`) in the secrets dir, for dev machines.
    /// Containers use `OPENBAO_ROLE_ID` / `OPENBAO_SECRET_ID` instead.
    approle_file: Option<String>,
}

fn default_kv_mount() -> String {
    "kizuna".to_owned()
}

/// A Transit key name as OpenBao takes it in a path; blank means none.
fn transit_key(raw: Option<String>) -> Result<Option<String>> {
    let Some(name) = raw.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        bail!("[openbao] transit_key must be 1-64 chars of a-z, 0-9, '-' or '_' (got {name:?})");
    }
    Ok(Some(name))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpenObserve {
    url: String,
    #[serde(default = "default_org")]
    org: String,
    user_secret: Option<String>,
    password_secret: Option<String>,
    alert_email: Option<String>,
}

fn default_org() -> String {
    "default".to_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawTelemetry {
    log: String,
    export: bool,
    sample_ratio: f64,
    metrics_interval_secs: u64,
}

impl Default for RawTelemetry {
    fn default() -> Self {
        let d = TelemetryConfig::default();
        Self {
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
    #[serde(default = "default_admin_listen")]
    admin_listen: String,
    #[serde(default)]
    chaos: bool,
}

fn default_admin_listen() -> String {
    DEFAULT_ADMIN_LISTEN.to_owned()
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
    password_secret: Option<String>,
    migrator_user: Option<String>,
    migrator_password_secret: Option<String>,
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
struct RawValkey {
    url: String,
    password_secret: Option<String>,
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
struct RawZitadel {
    issuer: String,
    desktop_client_id: String,
    #[serde(default)]
    service_key_secret: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSpiceDb {
    endpoint: String,
    preshared_key_secret: String,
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

/// Where secret values come from: the environment, then OpenBao, then the
/// secrets directory. Records the origin of every secret it hands out.
#[derive(Debug, Default)]
pub struct SecretSource {
    dir: Option<PathBuf>,
    files: HashMap<String, String>,
    openbao: HashMap<String, String>,
    origins: RefCell<BTreeMap<String, SecretOrigin>>,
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
            ..Self::default()
        })
    }

    /// Adds values read from OpenBao (they win over files, lose to env vars).
    #[must_use]
    pub fn with_openbao(mut self, values: HashMap<String, String>) -> Self {
        self.openbao = values;
        self
    }

    /// Where every secret resolved so far came from.
    #[must_use]
    pub fn origins(&self) -> BTreeMap<String, SecretOrigin> {
        self.origins.borrow().clone()
    }

    /// A source with explicit values (tests, tooling). Environment variables still win.
    #[must_use]
    pub fn from_pairs<K: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self {
            files: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
            ..Self::default()
        }
    }

    /// Resolves a secret by name: `$NAME` from the environment, else OpenBao,
    /// else the secrets-dir files.
    pub fn get(&self, name: &str) -> Result<Secret> {
        let found = std::env::var(name)
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| (v, SecretOrigin::Env))
            .or_else(|| {
                self.openbao
                    .get(name)
                    .map(|v| (v.clone(), SecretOrigin::OpenBao))
            })
            .or_else(|| {
                self.files
                    .get(name)
                    .map(|v| (v.clone(), SecretOrigin::File))
            });
        match found {
            Some((value, origin)) => {
                self.origins.borrow_mut().insert(name.to_owned(), origin);
                Ok(Secret(value))
            }
            None => bail!(
                "secret `{name}` not found in the environment, OpenBao or {} (run deploy/dokploy/scripts/pull-dev-secrets.sh)",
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
/// True if a URL's user-info carries a password (`scheme://user:pass@host`).
fn url_has_password(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    authority
        .rsplit_once('@')
        .is_some_and(|(user_info, _)| user_info.contains(':'))
}

pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// Applies `KIZUNA__SECTION__KEY=value` overrides to the parsed TOML.
///
/// Values are read as TOML literals when they parse (`true`, `8`, `0.5`,
/// `["a","b"]`), otherwise as plain strings. Unknown keys are then rejected by
/// the schema, so a typo fails loudly instead of being ignored.
fn apply_env_overrides(
    table: &mut toml::Table,
    vars: impl IntoIterator<Item = (String, String)>,
) -> Result<Vec<String>> {
    let mut applied = Vec::new();
    for (name, raw_value) in vars {
        let Some(path) = name.strip_prefix(ENV_OVERRIDE_PREFIX) else {
            continue;
        };
        let keys: Vec<String> = path.split("__").map(str::to_ascii_lowercase).collect();
        if keys.len() != 2 || keys.iter().any(String::is_empty) {
            bail!("{name}: expected {ENV_OVERRIDE_PREFIX}SECTION__KEY");
        }
        let value = toml::from_str::<toml::Table>(&format!("v = {raw_value}"))
            .ok()
            .and_then(|mut t| t.remove("v"))
            .unwrap_or_else(|| toml::Value::String(raw_value.clone()));
        let section = table
            .entry(keys[0].clone())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        let Some(section) = section.as_table_mut() else {
            bail!("{name}: [{}] is not a section", keys[0]);
        };
        section.insert(keys[1].clone(), value);
        applied.push(format!("{}.{}", keys[0], keys[1]));
    }
    Ok(applied)
}

impl Config {
    /// Loads a config file: TOML → `KIZUNA__*` overrides → secrets from env,
    /// OpenBao and the secrets dir → prod-mode guards.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file {}", path.display()))?;
        let mut table: toml::Table =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        apply_env_overrides(&mut table, std::env::vars())?;
        let raw: RawConfig = toml::Value::Table(table)
            .try_into()
            .with_context(|| format!("parsing {}", path.display()))?;

        let dir = expand_home(&raw.secrets.dir);
        let mut secrets = SecretSource::from_dir(&dir)?;
        let mut warnings = Vec::new();
        let dev = raw.deployment.mode == DeploymentMode::Dev;
        let mut approle = None;
        if !raw.openbao.kv_paths.is_empty() || raw.openbao.transit_key.is_some() {
            match Self::approle(&raw.openbao, &dir, &secrets) {
                Ok(found) => approle = Some(found),
                Err(err) if dev => warnings.push(format!(
                    "no OpenBao AppRole: secrets come from the secrets dir and messages can't be sent: {err:#}"
                )),
                Err(err) => return Err(err.context("prod mode needs OpenBao's AppRole")),
            }
        }
        if let Some(approle) = approle
            .as_ref()
            .filter(|_| !raw.openbao.kv_paths.is_empty())
        {
            match openbao::fetch_kv(
                &raw.openbao.url,
                &raw.openbao.kv_mount,
                &raw.openbao.kv_paths,
                approle,
                OPENBAO_TIMEOUT,
            ) {
                Ok(values) => secrets = secrets.with_openbao(values),
                Err(err) if dev => warnings.push(format!(
                    "OpenBao secrets unavailable, using the secrets dir instead: {err:#}"
                )),
                Err(err) => {
                    return Err(err.context("prod mode needs its secrets from OpenBao"));
                }
            }
        }
        let mut config = Self::resolve(raw, &secrets)?;
        config.openbao.approle = approle;
        config.warnings.extend(warnings);
        Ok(config)
    }

    /// The AppRole credentials: `OPENBAO_ROLE_ID` and `OPENBAO_SECRET_ID`,
    /// else `[openbao] approle_file` in the secrets dir.
    fn approle(raw: &RawOpenBao, secrets_dir: &Path, secrets: &SecretSource) -> Result<AppRole> {
        Ok(
            match (
                std::env::var(OPENBAO_ROLE_ID_ENV)
                    .ok()
                    .filter(|v| !v.is_empty()),
                std::env::var(OPENBAO_SECRET_ID_ENV)
                    .ok()
                    .filter(|v| !v.is_empty()),
            ) {
                (Some(role_id), Some(secret_id)) => {
                    secrets
                        .origins
                        .borrow_mut()
                        .insert(OPENBAO_SECRET_ID_ENV.to_owned(), SecretOrigin::Env);
                    AppRole {
                        role_id: Secret(role_id),
                        secret_id: Secret(secret_id),
                    }
                }
                _ => {
                    let file = raw.approle_file.as_deref().context(
                    "no AppRole credentials: set OPENBAO_ROLE_ID and OPENBAO_SECRET_ID, or [openbao] approle_file",
                )?;
                    let path = secrets_dir.join(expand_home(file));
                    let json: serde_json::Value = serde_json::from_str(
                        &std::fs::read_to_string(&path)
                            .with_context(|| format!("reading {}", path.display()))?,
                    )
                    .with_context(|| format!("parsing {}", path.display()))?;
                    let field = |key: &str| {
                        json[key]
                            .as_str()
                            .map(Secret::new)
                            .with_context(|| format!("{} has no `{key}`", path.display()))
                    };
                    secrets
                        .origins
                        .borrow_mut()
                        .insert("OPENBAO_APPROLE".to_owned(), SecretOrigin::File);
                    AppRole {
                        role_id: field("role_id")?,
                        secret_id: field("secret_id")?,
                    }
                }
            },
        )
    }

    /// Parses config text with an explicit secret source (tests): no environment
    /// overrides, no OpenBao.
    pub fn from_str_with(text: &str, secrets: &SecretSource) -> Result<Self> {
        let raw: RawConfig = toml::from_str(text).context("parsing config")?;
        Self::resolve(raw, secrets)
    }

    fn resolve(raw: RawConfig, secrets: &SecretSource) -> Result<Self> {
        let (compliance, compliance_warning) = raw.compliance.resolve(secrets)?;
        let environment = raw.deployment.environment.trim().to_owned();
        if environment.is_empty()
            || environment.len() > 16
            || !environment
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            bail!(
                "[deployment] environment must be 1-16 chars of a-z, 0-9 or '-' (got {environment:?})"
            );
        }
        if url_has_password(&raw.postgres.url) {
            bail!("[postgres] url must not contain a password: use password_secret");
        }
        let postgres_password = raw
            .postgres
            .password_secret
            .as_deref()
            .map(|n| secrets.get(n))
            .transpose()?;
        let migrator = match (
            raw.postgres.migrator_user.as_deref().map(str::trim),
            raw.postgres.migrator_password_secret.as_deref(),
        ) {
            (Some(user), secret) if !user.is_empty() => Some(DbLogin {
                user: user.to_owned(),
                password: secret.map(|n| secrets.get(n)).transpose()?,
            }),
            (None, None) => None,
            _ => bail!("[postgres] migrator_password_secret needs migrator_user"),
        };
        let nats_password = raw
            .nats
            .password_secret
            .as_deref()
            .map(|n| secrets.get(n))
            .transpose()?;
        let valkey_password = raw
            .valkey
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
        if let Some(email) = &raw.openobserve.alert_email
            && !email.split_once('@').is_some_and(|(user, host)| {
                !user.is_empty() && host.contains('.') && !email.contains(char::is_whitespace)
            })
        {
            bail!("[openobserve] alert_email must be one email address");
        }
        if raw.telemetry.metrics_interval_secs == 0 {
            bail!("[telemetry] metrics_interval_secs must be at least 1");
        }
        let g = &raw.gateway;
        if [
            g.max_sessions,
            g.ip_connects_per_minute,
            g.ip_connect_burst,
            g.ip_max_sessions,
        ]
        .contains(&0)
        {
            bail!("[gateway] limits must be at least 1");
        }
        let client_ip_header = g
            .client_ip_header
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_ascii_lowercase);
        if let Some(h) = &client_ip_header
            && !h
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("[gateway] client_ip_header must be a header name, e.g. cf-connecting-ip");
        }
        let data_region = raw.directory.data_region.trim().to_owned();
        if data_region.is_empty()
            || data_region.len() > 32
            || !data_region
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            bail!("[directory] data_region must be a short cell name, e.g. main or eu-1");
        }
        if raw.directory.discover_min_age_hours > 24 * 365
            || raw.directory.discover_min_members == 0
        {
            bail!(
                "[directory] discover_min_age_hours is at most a year (8760) and discover_min_members at least 1"
            );
        }
        let geoip_database = Some(raw.geoip.database.trim())
            .filter(|p| !p.is_empty())
            .map(expand_home);
        if raw.geoip.download && geoip_database.is_none() {
            bail!("[geoip] download needs a database path to write to");
        }
        let min_version = semver::Version::parse(&raw.clients.min_version)
            .context("[clients] min_version must be a version like 0.1.0")?;
        if !raw.clients.release_url.starts_with("https://") {
            bail!("[clients] release_url must be an https:// link");
        }
        if !is_url_scheme(&raw.clients.app_scheme) {
            bail!("[clients] app_scheme must be a URL scheme, e.g. kizuna or kizuna-dev");
        }
        let admin_listen: std::net::SocketAddr =
            raw.server.admin_listen.parse().context(
                "[server] admin_listen must be an address and port, e.g. 127.0.0.1:7401",
            )?;
        let issuer = raw.zitadel.issuer.trim_end_matches('/').to_owned();
        if !(issuer.starts_with("https://") || is_loopback_url(&issuer)) {
            bail!(
                "[zitadel] issuer must be an https:// address, e.g. https://idm-dev.bitbound.app"
            );
        }
        if raw.zitadel.desktop_client_id.trim().is_empty() {
            bail!("[zitadel] desktop_client_id is empty: zitadel-configure.sh prints it");
        }
        if !(raw.spicedb.endpoint.starts_with("https://")
            || raw.spicedb.endpoint.starts_with("http://"))
        {
            bail!(
                "[spicedb] endpoint must be an http:// or https:// address, e.g. http://spicedb:50051"
            );
        }
        if !admin_listen.ip().is_loopback() {
            bail!(
                "[server] admin_listen must be a loopback address (127.0.0.1 or ::1): it serves operator-only state"
            );
        }
        Self {
            server: ServerConfig {
                listen: raw.server.listen,
                admin_listen,
                chaos: raw.server.chaos,
            },
            postgres: PostgresConfig {
                url: raw.postgres.url,
                password: postgres_password,
                min_major_version: raw.postgres.min_major_version,
                migrator,
            },
            nats: NatsConfig {
                url: raw.nats.url,
                user: raw.nats.user,
                password: nats_password,
            },
            valkey: ValkeyConfig {
                url: raw.valkey.url,
                password: valkey_password,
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
                alert_email: raw.openobserve.alert_email,
            },
            openbao: OpenBaoConfig {
                url: raw.openbao.url,
                kv_mount: raw.openbao.kv_mount,
                kv_paths: raw.openbao.kv_paths,
                transit_key: transit_key(raw.openbao.transit_key)?,
                approle: None,
            },
            s3: S3Config {
                endpoint: raw.s3.endpoint,
                region: raw.s3.region,
                bucket: raw.s3.bucket,
                access_key: secrets.get(&raw.s3.access_key_secret)?,
                secret_key: secrets.get(&raw.s3.secret_key_secret)?,
            },
            zitadel: ZitadelConfig {
                issuer,
                desktop_client_id: raw.zitadel.desktop_client_id.trim().to_owned(),
                service_key: raw
                    .zitadel
                    .service_key_secret
                    .as_deref()
                    .map(|name| secrets.get(name))
                    .transpose()?,
            },
            spicedb: SpiceDbConfig {
                endpoint: raw.spicedb.endpoint,
                preshared_key: secrets.get(&raw.spicedb.preshared_key_secret)?,
            },
            telemetry: TelemetryConfig {
                log: raw.telemetry.log,
                export: raw.telemetry.export,
                sample_ratio: raw.telemetry.sample_ratio,
                metrics_interval_secs: raw.telemetry.metrics_interval_secs,
            },
            deployment: DeploymentConfig {
                mode: raw.deployment.mode,
                environment,
            },
            auth: AuthConfig {
                fake_auth: raw.auth.fake_auth,
            },
            gateway: GatewayConfig {
                max_sessions: raw.gateway.max_sessions,
                ip_connects_per_minute: raw.gateway.ip_connects_per_minute,
                ip_connect_burst: raw.gateway.ip_connect_burst,
                ip_max_sessions: raw.gateway.ip_max_sessions,
                client_ip_header,
            },
            directory: DirectoryConfig {
                workspace_creation: raw.directory.workspace_creation,
                data_region,
                discover: DiscoverConfig {
                    min_age_hours: raw.directory.discover_min_age_hours,
                    min_members: raw.directory.discover_min_members,
                },
            },
            geoip: GeoIpConfig {
                database: geoip_database,
                download: raw.geoip.download,
            },
            mail: raw.mail.resolve(secrets)?,
            compliance,
            clients: ClientsConfig {
                min_version,
                release_url: raw.clients.release_url,
                app_scheme: raw.clients.app_scheme,
            },
            secret_origins: secrets.origins(),
            warnings: compliance_warning.into_iter().collect(),
        }
        .checked()
    }

    /// Prod-mode guards: every violation at once, so one boot attempt shows them all.
    fn checked(self) -> Result<Self> {
        // Whatever the mode: chaos tooling never runs where real people are.
        if self.server.chaos
            && ["prod", "production"]
                .iter()
                .any(|p| self.deployment.environment.eq_ignore_ascii_case(p))
        {
            bail!(
                "[server] chaos = true in the {} environment: chaos tooling (killing tasks, dropping sessions) is for dev and staging only",
                self.deployment.environment
            );
        }
        if self.deployment.mode != DeploymentMode::Prod {
            return Ok(self);
        }
        let mut problems = Vec::new();
        if self.auth.fake_auth {
            problems.push(
                "[auth] fake_auth = true: the fake token verifier is for tests and dev only, never prod (docs/01 §8)"
                    .to_owned(),
            );
        }
        if self.zitadel.service_key.is_none() && !self.auth.fake_auth {
            problems.push(
                "[zitadel] service_key_secret is not set: without kizuna's service user, a person turned off at the identity server keeps their sessions (slice 3.3)"
                    .to_owned(),
            );
        }
        problems.extend(self.mail.prod_problems());
        let from_files: Vec<_> = self
            .secret_origins
            .iter()
            .filter(|(_, origin)| **origin == SecretOrigin::File)
            .map(|(name, _)| name.as_str())
            .collect();
        if !from_files.is_empty() {
            problems.push(format!(
                "secrets read from files on disk: {} (prod reads secrets from OpenBao or the environment)",
                from_files.join(", ")
            ));
        }
        for (name, url) in [
            ("openbao", &self.openbao.url),
            ("openobserve", &self.openobserve.url),
            ("opensearch", &self.opensearch.url),
            ("s3", &self.s3.endpoint),
            ("spicedb", &self.spicedb.endpoint),
        ] {
            if url.starts_with("http://") && !is_loopback_url(url) {
                problems.push(format!(
                    "[{name}] {url}: plain HTTP to a remote host (use https)"
                ));
            }
        }
        if problems.is_empty() {
            Ok(self)
        } else {
            bail!(
                "refusing to start in prod mode:\n  - {}",
                problems.join("\n  - ")
            )
        }
    }

    /// How many secrets came from each origin (for diagnostics).
    #[must_use]
    pub fn secret_origin_counts(&self) -> BTreeMap<SecretOrigin, usize> {
        let mut counts = BTreeMap::new();
        for origin in self.secret_origins.values() {
            *counts.entry(*origin).or_insert(0) += 1;
        }
        counts
    }
}

fn is_loopback_url(url: &str) -> bool {
    let authority = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(), // [::1]:5080
        None => authority.split(':').next().unwrap_or_default(),
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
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
        [zitadel]
        issuer = "https://idm.example/"
        desktop_client_id = "1234567890"
        [spicedb]
        endpoint = "https://authz.example"
        preshared_key_secret = "TEST_SPICEDB_KEY"
    "#;

    fn secrets() -> SecretSource {
        SecretSource {
            dir: None,
            files: parse_env_file(
                "TEST_OS_PASSWORD=os-pw\nTEST_S3_AK=ak\n# comment\nTEST_S3_SK=sk\nTEST_SPICEDB_KEY=sdb\nTEST_ZITADEL_KEY=zk\n",
            )
            .into_iter()
            .collect(),
            ..SecretSource::default()
        }
    }

    /// The sample in prod mode, with kizuna's service-user key (prod needs it).
    fn prod(extra: &str) -> String {
        let sample = SAMPLE.replace(
            "desktop_client_id = \"1234567890\"",
            "desktop_client_id = \"1234567890\"\n        service_key_secret = \"TEST_ZITADEL_KEY\"",
        );
        format!("{sample}\n[deployment]\nmode = \"prod\"\nenvironment = \"staging\"\n{extra}")
    }

    fn openbao_secrets() -> SecretSource {
        SecretSource::default().with_openbao(
            [
                ("TEST_OS_PASSWORD", "os-pw"),
                ("TEST_S3_AK", "ak"),
                ("TEST_S3_SK", "sk"),
                ("TEST_SPICEDB_KEY", "sdb"),
                ("TEST_ZITADEL_KEY", "zk"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        )
    }

    #[test]
    fn the_transit_key_is_optional_and_checked() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.openbao.transit_key, None, "no key: no sending");
        assert!(c.openbao.approle.is_none());
        let with = |key: &str| {
            SAMPLE.replace(
                "url = \"https://vault.example\"",
                &format!("url = \"https://vault.example\"\ntransit_key = {key:?}"),
            )
        };
        let c = Config::from_str_with(&with(" kizuna-dev-kek "), &secrets()).unwrap();
        assert_eq!(c.openbao.transit_key.as_deref(), Some("kizuna-dev-kek"));
        let c = Config::from_str_with(&with(""), &secrets()).unwrap();
        assert_eq!(c.openbao.transit_key, None, "blank: none");
        for bad in ["Kizuna", "a/b", "../kek"] {
            let err = Config::from_str_with(&with(bad), &secrets()).unwrap_err();
            assert!(err.to_string().contains("transit_key"), "{bad}: {err}");
        }
    }

    #[test]
    fn deployment_defaults_to_dev_and_fake_auth_off() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.deployment.mode, DeploymentMode::Dev);
        assert_eq!(c.deployment.environment, "dev");
        assert!(!c.auth.fake_auth);
    }

    #[test]
    fn records_where_each_secret_came_from() {
        let files = secrets();
        let c = Config::from_str_with(SAMPLE, &files).unwrap();
        assert_eq!(c.secret_origins["TEST_OS_PASSWORD"], SecretOrigin::File);
        assert_eq!(c.secret_origin_counts()[&SecretOrigin::File], 4);

        let both = SecretSource {
            files: [("TEST_OS_PASSWORD".to_owned(), "stale".to_owned())].into(),
            ..openbao_secrets()
        };
        let c = Config::from_str_with(SAMPLE, &both).unwrap();
        assert_eq!(
            c.opensearch.password.expose(),
            "os-pw",
            "OpenBao wins over files"
        );
        assert_eq!(c.secret_origins["TEST_OS_PASSWORD"], SecretOrigin::OpenBao);
    }

    #[test]
    fn identity_and_authz_take_the_issuer_and_the_key_by_name() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.zitadel.issuer, "https://idm.example", "no trailing slash");
        assert_eq!(c.zitadel.desktop_client_id, "1234567890");
        assert!(c.zitadel.service_key.is_none(), "optional outside prod");
        let keyed = SAMPLE.replace(
            "desktop_client_id = \"1234567890\"",
            "desktop_client_id = \"1234567890\"\n        service_key_secret = \"TEST_S3_SK\"",
        );
        let c2 = Config::from_str_with(&keyed, &secrets()).unwrap();
        assert_eq!(
            c2.zitadel.service_key.as_ref().map(Secret::expose),
            Some("sk")
        );
        assert_eq!(c.spicedb.endpoint, "https://authz.example");
        assert_eq!(c.spicedb.preshared_key.expose(), "sdb");
        assert_eq!(c.secret_origins["TEST_SPICEDB_KEY"], SecretOrigin::File);
    }

    #[test]
    fn the_issuer_must_be_https_and_the_client_id_set() {
        let plain = SAMPLE.replace("https://idm.example/", "http://idm.example");
        let err = Config::from_str_with(&plain, &secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("[zitadel] issuer"), "{err}");
        let local = SAMPLE.replace("https://idm.example/", "http://127.0.0.1:8080");
        assert!(
            Config::from_str_with(&local, &secrets()).is_ok(),
            "loopback is fine"
        );
        let empty = SAMPLE.replace("\"1234567890\"", "\" \"");
        let err = Config::from_str_with(&empty, &secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("desktop_client_id"), "{err}");
    }

    #[test]
    fn prod_mode_needs_the_service_user_for_the_account_re_check() {
        let without = prod("").replace("\n        service_key_secret = \"TEST_ZITADEL_KEY\"", "");
        let err = Config::from_str_with(&without, &openbao_secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("service_key_secret"), "{err}");
        assert!(Config::from_str_with(&prod(""), &openbao_secrets()).is_ok());
    }

    #[test]
    fn prod_mode_refuses_plaintext_spicedb_to_a_remote_host() {
        let plain = prod("").replace("https://authz.example", "http://authz.example:50051");
        let err = Config::from_str_with(&plain, &openbao_secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("[spicedb]"), "{err}");
    }

    #[test]
    fn prod_mode_with_fake_auth_refuses_to_boot() {
        let err = Config::from_str_with(&prod("[auth]\nfake_auth = true\n"), &openbao_secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("refusing to start in prod mode"), "{err}");
        assert!(err.contains("fake_auth"), "{err}");
    }

    #[test]
    fn prod_mode_refuses_secrets_from_files() {
        let err = Config::from_str_with(&prod(""), &secrets())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("files on disk") && err.contains("TEST_OS_PASSWORD"),
            "{err}"
        );
    }

    #[test]
    fn prod_mode_refuses_plain_http_to_remote_hosts() {
        let text = prod("").replace("https://vault.example", "http://vault.example");
        let err = Config::from_str_with(&text, &openbao_secrets())
            .unwrap_err()
            .to_string();
        assert!(err.contains("[openbao] http://vault.example"), "{err}");
        // Loopback is fine (a sidecar on the same host).
        let text = prod("").replace("https://vault.example", "http://127.0.0.1:8200");
        assert!(Config::from_str_with(&text, &openbao_secrets()).is_ok());
    }

    #[test]
    fn prod_mode_lists_every_violation_at_once() {
        let text =
            prod("[auth]\nfake_auth = true\n").replace("https://s3.example", "http://s3.example");
        let err = Config::from_str_with(&text, &secrets())
            .unwrap_err()
            .to_string();
        assert_eq!(err.matches("\n  - ").count(), 3, "{err}");
    }

    #[test]
    fn a_clean_prod_config_boots() {
        let c = Config::from_str_with(&prod(""), &openbao_secrets()).unwrap();
        assert_eq!(c.deployment.mode, DeploymentMode::Prod);
        assert_eq!(c.deployment.environment, "staging");
    }

    #[test]
    fn the_alert_email_is_optional_and_checked() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.openobserve.alert_email, None);
        let with = |email: &str| {
            let text = SAMPLE.replacen(
                "[openobserve]\n",
                &format!("[openobserve]\nalert_email = \"{email}\"\n"),
                1,
            );
            assert_ne!(text, SAMPLE, "the sample has an [openobserve] section");
            Config::from_str_with(&text, &secrets())
        };
        let c = with("ops@example.com").unwrap();
        assert_eq!(
            c.openobserve.alert_email.as_deref(),
            Some("ops@example.com")
        );
        for refused in ["ops", "@example.com", "ops@localhost", "a b@example.com"] {
            assert!(with(refused).is_err(), "{refused} must be refused");
        }
    }

    #[test]
    fn gateway_limits_have_defaults_and_are_checked() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.gateway.max_sessions, 10_000);
        assert_eq!(c.gateway.client_ip_header, None);
        let with = |extra: &str| {
            Config::from_str_with(&format!("{SAMPLE}\n[gateway]\n{extra}\n"), &secrets())
        };
        let c = with("ip_max_sessions = 7\nclient_ip_header = \"CF-Connecting-IP\"").unwrap();
        assert_eq!(c.gateway.ip_max_sessions, 7);
        assert_eq!(
            c.gateway.client_ip_header.as_deref(),
            Some("cf-connecting-ip")
        );
        assert!(with("max_sessions = 0").is_err());
        assert!(with("client_ip_header = \"x forwarded\"").is_err());
        assert!(with("typo = 1").is_err());
    }

    #[test]
    fn workspace_creation_defaults_to_everyone() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.directory.workspace_creation, WorkspaceCreation::Everyone);
        assert_eq!(c.directory.data_region, "main");
        let with = |extra: &str| {
            Config::from_str_with(&format!("{SAMPLE}\n[directory]\n{extra}\n"), &secrets())
        };
        let c = with("workspace_creation = \"admins\"\ndata_region = \"eu-1\"").unwrap();
        assert_eq!(c.directory.workspace_creation, WorkspaceCreation::Admins);
        assert_eq!(c.directory.data_region, "eu-1");
        assert!(with("workspace_creation = \"owners\"").is_err());
        assert!(with("data_region = \"\"").is_err());
        assert!(with("data_region = \"EU 1\"").is_err());
        assert!(with("typo = 1").is_err());
        assert_eq!(c.directory.discover, DiscoverConfig::default());
        let c = with("discover_min_age_hours = 0\ndiscover_min_members = 5").unwrap();
        assert_eq!(
            c.directory.discover,
            DiscoverConfig {
                min_age_hours: 0,
                min_members: 5
            }
        );
        assert!(with("discover_min_members = 0").is_err());
    }

    #[test]
    fn places_are_off_unless_a_database_is_named() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.geoip, GeoIpConfig::default());
        let with = |extra: &str| {
            Config::from_str_with(&format!("{SAMPLE}\n[geoip]\n{extra}\n"), &secrets())
        };
        let c = with("database = \"/data/geoip/dbip-city-lite.mmdb\"\ndownload = true").unwrap();
        assert_eq!(
            c.geoip,
            GeoIpConfig {
                database: Some("/data/geoip/dbip-city-lite.mmdb".into()),
                download: true,
            }
        );
        assert!(with("download = true").is_err(), "nowhere to write");
        assert!(with("typo = 1").is_err());
    }

    #[test]
    fn valkey_takes_its_password_by_name_only() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert!(c.valkey.password.is_none());
        let with = SAMPLE.replace(
            "[valkey]",
            "[valkey]\npassword_secret = \"TEST_OS_PASSWORD\"",
        );
        let c = Config::from_str_with(&with, &secrets()).unwrap();
        assert_eq!(
            c.valkey.password.as_ref().map(Secret::expose),
            Some("os-pw")
        );
        let missing = SAMPLE.replace("[valkey]", "[valkey]\npassword_secret = \"NOPE\"");
        assert!(Config::from_str_with(&missing, &secrets()).is_err());
    }

    #[test]
    fn clients_default_to_0_1_0_and_the_release_page() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.clients.min_version, semver::Version::new(0, 1, 0));
        assert_eq!(c.clients.release_url, DEFAULT_RELEASE_URL);
        assert_eq!(c.clients.app_scheme, DEFAULT_APP_SCHEME);
        let with = |extra: &str| {
            Config::from_str_with(&format!("{SAMPLE}\n[clients]\n{extra}\n"), &secrets())
        };
        let c = with("min_version = \"0.3.1\"").unwrap();
        assert_eq!(c.clients.min_version, semver::Version::new(0, 3, 1));
        assert!(with("min_version = \"latest\"").is_err());
        assert!(with("release_url = \"http://example.com\"").is_err());
        let c = with("app_scheme = \"kizuna-dev\"").unwrap();
        assert_eq!(c.clients.app_scheme, "kizuna-dev");
        for bad in ["", "Kizuna", "1kizuna", "kizuna://", "kiz una"] {
            assert!(with(&format!("app_scheme = \"{bad}\"")).is_err(), "{bad}");
        }
        assert!(with("typo = 1").is_err());
    }

    #[test]
    fn the_admin_listener_is_loopback_only() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert_eq!(c.server.admin_listen.to_string(), DEFAULT_ADMIN_LISTEN);
        let with = |addr: &str| {
            let text = SAMPLE.replacen(
                "[server]\n",
                &format!("[server]\nadmin_listen = \"{addr}\"\n"),
                1,
            );
            assert_ne!(text, SAMPLE, "the sample has a [server] section");
            Config::from_str_with(&text, &secrets())
        };
        assert_eq!(with("[::1]:9401").unwrap().server.admin_listen.port(), 9401);
        for refused in ["0.0.0.0:7401", "10.0.0.5:7401", "localhost:7401"] {
            assert!(with(refused).is_err(), "{refused} must be refused");
        }
    }

    #[test]
    fn chaos_tooling_is_off_by_default_and_never_in_prod() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert!(!c.server.chaos, "off unless asked for");
        let with = |environment: &str| {
            let text = SAMPLE.replacen("[server]\n", "[server]\nchaos = true\n", 1);
            assert_ne!(text, SAMPLE, "the sample has a [server] section");
            Config::from_str_with(
                &format!("{text}\n[deployment]\nenvironment = \"{environment}\"\n"),
                &secrets(),
            )
        };
        assert!(with("dev").unwrap().server.chaos);
        assert!(with("staging").unwrap().server.chaos);
        for refused in ["prod", "production"] {
            let err = with(refused).unwrap_err().to_string();
            assert!(err.contains("chaos"), "{refused}: {err}");
        }
    }

    #[test]
    fn environment_names_are_validated() {
        let text = format!("{SAMPLE}\n[deployment]\nenvironment = \"Prod Env!\"\n");
        assert!(Config::from_str_with(&text, &secrets()).is_err());
    }

    #[test]
    fn env_overrides_set_typed_values_and_reject_typos() {
        let mut table: toml::Table = toml::from_str(SAMPLE).unwrap();
        let applied = apply_env_overrides(
            &mut table,
            [
                (
                    "KIZUNA__SERVER__LISTEN".to_owned(),
                    "0.0.0.0:9000".to_owned(),
                ),
                ("KIZUNA__DEPLOYMENT__MODE".to_owned(), "prod".to_owned()),
                (
                    "KIZUNA__TELEMETRY__SAMPLE_RATIO".to_owned(),
                    "0.25".to_owned(),
                ),
                ("KIZUNA__AUTH__FAKE_AUTH".to_owned(), "false".to_owned()),
                ("UNRELATED".to_owned(), "x".to_owned()),
            ],
        )
        .unwrap();
        assert_eq!(applied.len(), 4);
        let raw: RawConfig = toml::Value::Table(table.clone()).try_into().unwrap();
        assert_eq!(raw.server.listen, "0.0.0.0:9000");
        assert_eq!(raw.deployment.mode, DeploymentMode::Prod);
        assert!((raw.telemetry.sample_ratio - 0.25).abs() < f64::EPSILON);

        apply_env_overrides(
            &mut table,
            [("KIZUNA__SERVER__LISTN".to_owned(), "x".to_owned())],
        )
        .unwrap();
        let typo: Result<RawConfig, _> = toml::Value::Table(table).try_into();
        assert!(typo.is_err(), "unknown keys from env are rejected too");

        let mut t = toml::Table::new();
        assert!(
            apply_env_overrides(&mut t, [("KIZUNA__ONLYSECTION".to_owned(), "x".to_owned())])
                .is_err()
        );
    }

    #[test]
    fn postgres_password_by_secret_name() {
        let c = Config::from_str_with(SAMPLE, &secrets()).unwrap();
        assert!(c.postgres.password.is_none());
        let with = SAMPLE.replace(
            "url = \"postgres://localhost/kizuna_test\"",
            "url = \"postgres://kizuna_app@db.example:443/kz?sslmode=require\"\npassword_secret = \"TEST_S3_SK\"",
        );
        let c = Config::from_str_with(&with, &secrets()).unwrap();
        assert_eq!(c.postgres.password.as_ref().map(Secret::expose), Some("sk"));
        let inline = SAMPLE.replace("postgres://localhost/", "postgres://a:b@localhost/");
        assert!(Config::from_str_with(&inline, &secrets()).is_err());
    }

    #[test]
    fn the_migrator_login_is_optional_and_needs_a_user() {
        assert!(
            Config::from_str_with(SAMPLE, &secrets())
                .unwrap()
                .postgres
                .migrator
                .is_none()
        );
        let url = "url = \"postgres://localhost/kizuna_test\"";
        let with = SAMPLE.replace(
            url,
            &format!("{url}\nmigrator_user = \"kizuna_migrator\"\nmigrator_password_secret = \"TEST_S3_SK\""),
        );
        let m = Config::from_str_with(&with, &secrets())
            .unwrap()
            .postgres
            .migrator
            .unwrap();
        assert_eq!(
            (m.user.as_str(), m.password.as_ref().map(Secret::expose)),
            ("kizuna_migrator", Some("sk"))
        );
        let orphan = SAMPLE.replace(
            url,
            &format!("{url}\nmigrator_password_secret = \"TEST_S3_SK\""),
        );
        assert!(Config::from_str_with(&orphan, &secrets()).is_err());
    }

    #[test]
    fn postgres_url_password_detection() {
        assert!(url_has_password("postgres://app:secret@db.example:443/kz"));
        assert!(!url_has_password(
            "postgres://app@db.example:443/kz?sslmode=require"
        ));
        assert!(!url_has_password("postgres://localhost:5432/kizuna_dev"));
        assert!(!url_has_password("postgres:///kz?host=/tmp&user=a:b"));
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback_url("http://127.0.0.1:8200"));
        assert!(is_loopback_url("http://localhost/x"));
        assert!(is_loopback_url("http://[::1]:5080"));
        assert!(!is_loopback_url("http://vault.example"));
        assert!(!is_loopback_url("http://127.example.com"));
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
