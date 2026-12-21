//! `kizuna`: the Kizuna server binary (composition root).
//!
//! `serve` (health and diagnostics endpoints, background dependency probes
//! under the kernel's supervision, telemetry to OpenObserve, the loopback
//! admin listener, the gateway and the modules' routes), `migrate`,
//! `doctor` and `ops`. Bounded contexts (`modules/*`) are wired in here.

mod audit;
mod audit_live;
mod authz;
mod compliance_http;
mod database;
mod doctor;
mod events;
mod gateway;
mod geoip;
mod html_page;
mod http;
mod invite_page;
mod invite_preview;
mod jobs_cli;
mod link_cards;
mod mail;
mod media_http;
mod observability;
mod ops;
mod probes;
mod search;
mod upkeep;
mod work;
mod workspaces;
mod zip;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kizuna_config::Config;
use kizuna_config::SecretOrigin;
use kizuna_contract_health::{DeploymentInfo, SecretsInfo, TelemetryInfo};
use kizuna_health::Monitor;
use kizuna_kernel::{Kernel, LongLived, Pace, TaskSpec};
use kizuna_telemetry::{Otlp, ProcessSampler, Settings, Telemetry};

/// How often probes re-run while serving, and how long one probe may take.
/// Target: a failed dependency shows in /readyz within 2 s (slice 0.2).
/// Probes fail fast where the client knows it is disconnected, so the worst case is
/// about one interval.
const PROBE_INTERVAL: Duration = Duration::from_secs(1);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);
/// How often the process CPU/RSS sample (diagnostics, metrics) is refreshed.
const PROCESS_SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Parser)]
#[command(
    name = "kizuna",
    version = kizuna_build_info::LONG_VERSION,
    about = "Kizuna chat server: one clusterable binary"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run a server node: /livez, /readyz and background dependency probes.
    Serve(ConfigArg),
    /// Bring the database schema up to date, as its owner
    /// (`[postgres] migrator_user`). Run before `serve` after every upgrade;
    /// safe to run again.
    Migrate(MigrateArgs),
    /// Check every dependency once and explain what is wrong. Exit 1 if not ready.
    Doctor(DoctorArgs),
    /// Load the configuration (file → env overrides → OpenBao/env/files secrets →
    /// prod guards) and show the result, without secret values.
    Config(ConfigArg),
    /// Look inside a running node (on the same machine or in its container).
    #[command(subcommand)]
    Ops(OpsCommand),
    /// Permissions on a running node: where SpiceDB stands, one decision,
    /// repairs (slice 2.9).
    #[command(subcommand)]
    Authz(AuthzCommand),
    /// The audit log (slice 3.5).
    #[command(subcommand)]
    Audit(AuditCommand),
    /// Durable jobs (slice 2.7): list, show, retry, cancel, discard.
    #[command(subcommand)]
    Jobs(jobs_cli::JobsCommand),
    /// Dead letters of the event bus (slice 2.5): list, replay.
    #[command(subcommand)]
    Dlq(events::cli::DlqCommand),
    /// The message index (12.2): reindex from Postgres, backfill status.
    #[command(subcommand)]
    Search(search::cli::SearchCommand),
    /// Print the open-source licences of every third-party crate in this binary.
    Licenses,
    /// Print version and source commit.
    Version,
}

#[derive(Debug, Subcommand)]
enum OpsCommand {
    /// The event bus (slice 2.5): each outbox reader's lag, the streams,
    /// their consumers and the dead letters, then a live tail of the events
    /// published (Ctrl-C ends).
    Events {
        #[command(flatten)]
        config: ConfigArg,
        /// The subjects to tail.
        #[arg(long, default_value = "evt.>")]
        subject: String,
        /// Stop after this many events.
        #[arg(long)]
        count: Option<usize>,
    },
    /// Long-lived tasks (state, restarts), circuit breakers, queues and hubs,
    /// read from the node's admin listener. Exit 1 if a task is down or a
    /// breaker is open.
    Tree {
        /// The node's admin listener (`[server] admin_listen`).
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
        /// Print the JSON as served at /opsz.
        #[arg(long)]
        json: bool,
    },
    /// The gateway's open sessions (id, address, app version, platform, age).
    Sessions {
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
        /// Print the JSON as served at /opsz/sessions.
        #[arg(long)]
        json: bool,
    },
    /// Close one session; its app reconnects. Exit 1 if there is no such session.
    CloseSession {
        /// The session id (from `kizuna ops sessions`).
        id: String,
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
    /// Chaos tooling (dev and staging, `[server] chaos = true`): fail a
    /// long-lived task as a panic would; its supervisor restarts it. Exit 1
    /// if no such task is running.
    KillTask {
        /// The task's name (from `kizuna ops tree`).
        name: String,
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
    /// Chaos tooling (dev and staging, `[server] chaos = true`): drop one
    /// session with no close frame, as a crash would. Exit 1 if there is no
    /// such session.
    KillSession {
        /// The session id (from `kizuna ops sessions`).
        id: String,
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
}

#[derive(Debug, Subcommand)]
enum AuthzCommand {
    /// Changes waiting for SpiceDB, and the last reconcile. Exit 1 if a
    /// change has waited over a minute.
    Status {
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
    /// May <principal> <permission> on <resource>? Asks through the node's
    /// own cache and says where the answer came from. Exit 1 if denied.
    Check {
        /// The person's principal id.
        principal: uuid::Uuid,
        /// A capability (e.g. `ban_members`) or channel permission (e.g. `post`).
        permission: String,
        /// `workspace:<id>` or `channel:<id>`.
        resource: String,
        /// The channel's workspace (leave out for DMs).
        #[arg(long)]
        workspace: Option<uuid::Uuid>,
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
    /// Compare SpiceDB with Postgres and repair the difference. Exit 1 if
    /// something needed repair.
    Reconcile {
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
    /// Load the schema and refill SpiceDB from Postgres (after losing it).
    Rebuild {
        #[arg(long, env = "KIZUNA__SERVER__ADMIN_LISTEN", default_value = kizuna_config::DEFAULT_ADMIN_LISTEN)]
        admin: SocketAddr,
    },
}

#[derive(Debug, Subcommand)]
enum AuditCommand {
    /// Read every hash chain in order and hash it again. Exit 1 if one
    /// doesn't hold (an event changed, removed or reordered).
    Verify(ConfigArg),
}

#[derive(Debug, clap::Args)]
struct DoctorArgs {
    #[command(flatten)]
    config: ConfigArg,
    /// First apply the dashboards and alerts in `deploy/openobserve` (built
    /// into this binary) to OpenObserve, replacing edits made in its UI.
    #[arg(long)]
    apply_observability: bool,
}

#[derive(Debug, clap::Args)]
struct MigrateArgs {
    #[command(flatten)]
    config: ConfigArg,
    /// Replay the erasure ledger from the `*.json` copies in this directory
    /// (fetched from a backup, e.g. by the restore drill) instead of the
    /// files bucket. Read only: nothing is copied out.
    #[arg(long, value_name = "DIR")]
    ledger_dir: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
struct ConfigArg {
    /// Configuration file.
    #[arg(long, env = "KIZUNA_CONFIG", default_value = "config/kizuna.dev.toml")]
    config: PathBuf,
}

/// Third-party notices, generated by `cargo xtask licences` (slice 0.5).
const LICENSES_JSON: &str = include_str!("../licenses.json");

fn main() -> ExitCode {
    let cli = Cli::parse();
    // One TLS crypto provider for every client library (docs/02-ARCHITECTURE.md §11.2),
    // installed before anything (telemetry exporters included) builds a TLS client.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let result = match cli.command {
        Some(Command::Serve(arg)) => serve_main(&arg).map(|()| true),
        Some(Command::Migrate(arg)) => migrate_main(&arg).map(|()| true),
        Some(Command::Doctor(arg)) => Config::load(&arg.config.config).and_then(|config| {
            runtime()?.block_on(async {
                let applied = if arg.apply_observability {
                    observability::apply(&config.openobserve).await?
                } else {
                    true
                };
                Ok(doctor(&config).await? && applied)
            })
        }),
        Some(Command::Config(arg)) => Config::load(&arg.config).map(|config| {
            print!("{}", describe_config(&config));
            true
        }),
        Some(Command::Ops(command)) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("starting Tokio runtime")
            .and_then(|rt| {
                rt.block_on(async {
                    match command {
                        OpsCommand::Tree { admin, json } => ops::print_tree(admin, json).await,
                        OpsCommand::Events {
                            config,
                            subject,
                            count,
                        } => events::cli::tail(&config, &subject, count).await,
                        OpsCommand::Sessions { admin, json } => {
                            ops::print_sessions(admin, json).await
                        }
                        OpsCommand::CloseSession { id, admin } => ops::close(admin, &id).await,
                        OpsCommand::KillTask { name, admin } => {
                            ops::chaos(admin, ops::Chaos::Task(&name)).await
                        }
                        OpsCommand::KillSession { id, admin } => {
                            ops::chaos(admin, ops::Chaos::Session(&id)).await
                        }
                    }
                })
            }),
        Some(Command::Authz(command)) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("starting the runtime")
            .and_then(|rt| {
                rt.block_on(async move {
                    match command {
                        AuthzCommand::Status { admin } => authz::print_status(admin).await,
                        AuthzCommand::Check {
                            principal,
                            permission,
                            resource,
                            workspace,
                            admin,
                        } => {
                            let req = authz::CheckRequest {
                                principal: principal.to_string(),
                                permission,
                                resource,
                                workspace: workspace.map(|w| w.to_string()),
                            };
                            authz::check_once(admin, &req).await
                        }
                        AuthzCommand::Reconcile { admin } => authz::repair(admin, false).await,
                        AuthzCommand::Rebuild { admin } => authz::repair(admin, true).await,
                    }
                })
            }),
        Some(Command::Audit(AuditCommand::Verify(arg))) => {
            Config::load(&arg.config).and_then(|config| {
                runtime()?.block_on(async {
                    let pool = database::request_pool(&config.postgres)?;
                    let held = audit::verify(&kizuna_module_audit::Audit::new(pool.clone())).await;
                    pool.close().await;
                    held
                })
            })
        }
        Some(Command::Jobs(command)) => jobs_cli::run(command),
        Some(Command::Dlq(command)) => events::cli::run(command),
        Some(Command::Search(command)) => search::cli::run(command),
        Some(Command::Licenses) => kizuna_notices::Notices::parse(LICENSES_JSON)
            .map(|notices| {
                // Ignore write errors: `kizuna licenses | head` closes the pipe early.
                let _ = std::io::Write::write_all(
                    &mut std::io::stdout(),
                    notices.plain_text().as_bytes(),
                );
                true
            })
            .context("reading the embedded licences"),
        Some(Command::Version) | None => {
            println!("{}", banner());
            Ok(true)
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("kizuna: {err:#}");
            ExitCode::FAILURE
        }
    }
}

/// docs/02 §4: two workers even on one vCPU (one makes progress while the
/// other is briefly busy), one per core on bigger machines; a small blocking
/// pool, so a burst of blocking work cannot exhaust memory.
fn runtime() -> Result<tokio::runtime::Runtime> {
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().max(2));
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .context("starting Tokio runtime")
}

/// Config is loaded before the runtime starts (its OpenBao client is blocking).
async fn doctor(config: &Config) -> Result<bool> {
    for warning in &config.warnings {
        println!("warning: {warning}");
    }
    let monitor = Monitor::new(probes::all(config)?, PROBE_TIMEOUT);
    let ok = doctor::run(&monitor).await;
    doctor::backups::report(&config.openobserve).await;
    Ok(ok)
}

/// Human-readable summary of the effective configuration. Never prints secret values.
fn describe_config(config: &Config) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let d = &config.deployment;
    let _ = writeln!(
        out,
        "deployment   {} (mode {})",
        d.environment,
        d.mode.as_str()
    );
    let _ = writeln!(out, "listen       {}", config.server.listen);
    let _ = writeln!(
        out,
        "admin        {} (loopback only: kizuna ops tree)",
        config.server.admin_listen
    );
    let _ = writeln!(
        out,
        "migrator     {}",
        config.postgres.migrator.as_ref().map_or(
            "not set (kizuna migrate needs [postgres] migrator_user)",
            |m| { m.user.as_str() }
        )
    );
    let _ = writeln!(
        out,
        "sign-in      {} (client {})",
        config.zitadel.issuer, config.zitadel.desktop_client_id
    );
    let _ = writeln!(
        out,
        "fake auth    {}",
        if config.auth.fake_auth {
            "on (dev only)"
        } else {
            "off"
        }
    );
    let _ = writeln!(
        out,
        "telemetry    {} (log `{}`, sample {})",
        if config.telemetry.export {
            "export to OpenObserve"
        } else {
            "stdout only"
        },
        config.telemetry.log,
        config.telemetry.sample_ratio
    );
    let _ = writeln!(
        out,
        "openbao      {} (kv {}: {}; transit {})",
        config.openbao.url,
        config.openbao.kv_mount,
        if config.openbao.kv_paths.is_empty() {
            "not used".to_owned()
        } else {
            config.openbao.kv_paths.join(", ")
        },
        config
            .openbao
            .transit_key
            .as_deref()
            .unwrap_or("not set: no sending")
    );
    let _ = match &config.mail.smtp {
        Some(smtp) => writeln!(
            out,
            "mail         {}:{} ({:?}; links to {})",
            smtp.host, smtp.port, smtp.tls, smtp.public_url
        ),
        None => writeln!(out, "mail         off: no digests"),
    };
    let _ = writeln!(out, "secrets      (name ← source; values never shown)");
    for (name, origin) in &config.secret_origins {
        let _ = writeln!(out, "  {name:<28} ← {}", origin.as_str());
    }
    for warning in &config.warnings {
        let _ = writeln!(out, "warning      {warning}");
    }
    out
}

fn secrets_info(config: &Config) -> SecretsInfo {
    let counts = config.secret_origin_counts();
    let count =
        |origin| u32::try_from(counts.get(&origin).copied().unwrap_or(0)).unwrap_or(u32::MAX);
    SecretsInfo {
        from_openbao: count(SecretOrigin::OpenBao),
        from_env: count(SecretOrigin::Env),
        from_files: count(SecretOrigin::File),
    }
}

/// Telemetry wraps the runtime: it starts first and flushes last, outside async code
/// (its exporters use a blocking HTTP client).
fn serve_main(arg: &ConfigArg) -> Result<()> {
    let config = Config::load(&arg.config)?;
    let telemetry = Telemetry::init(&telemetry_settings(&config))?;
    for warning in &config.warnings {
        tracing::warn!("{warning}");
    }
    let result = runtime().and_then(|rt| rt.block_on(serve(config, telemetry.exporting())));
    if let Err(err) = &result {
        tracing::error!(error = %format!("{err:#}"), "server stopped with an error");
    }
    telemetry.shutdown();
    result
}

fn migrate_main(arg: &MigrateArgs) -> Result<()> {
    let config = Config::load(&arg.config.config)?;
    let telemetry = Telemetry::init(&telemetry_settings(&config))?;
    let result = runtime().and_then(|rt| {
        rt.block_on(async {
            database::migrate(&config.postgres).await?;
            database::replay_erasures(&config, arg.ledger_dir.as_deref()).await?;
            authz::load_schema(&config.spicedb).await
        })
    });
    match &result {
        Ok(()) => tracing::info!("migrations done"),
        Err(err) => tracing::error!(error = %format!("{err:#}"), "migrations failed"),
    }
    telemetry.shutdown();
    result
}

/// Signing in: ZITADEL's ID tokens, or the fake verifier with
/// `[auth] fake_auth` (dev only; the config refuses it in prod).
fn identity(config: &Config, pool: sqlx::PgPool) -> Result<kizuna_module_identity::Identity> {
    use kizuna_module_identity::{FakeVerifier, OidcVerifier, TokenVerifier};
    let client_id = config.zitadel.desktop_client_id.clone();
    let (verifier, issuer): (std::sync::Arc<dyn TokenVerifier>, String) = if config.auth.fake_auth {
        tracing::warn!("[auth] fake_auth: sign-in accepts fake tokens (dev only)");
        (
            std::sync::Arc::new(FakeVerifier),
            FakeVerifier::ISSUER.to_owned(),
        )
    } else {
        let http = reqwest::Client::builder()
            .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("building the identity HTTP client")?;
        (
            std::sync::Arc::new(OidcVerifier::new(&config.zitadel.issuer, &client_id, http)),
            config.zitadel.issuer.clone(),
        )
    };
    let identity = kizuna_module_identity::Identity::new(
        pool,
        verifier,
        kizuna_module_identity::Settings {
            issuer: issuer.clone(),
            client_id,
        },
    );
    // The account re-check, with kizuna's service user (not with fake sign-in:
    // its accounts don't exist at the identity server).
    match &config.zitadel.service_key {
        Some(key) if !config.auth.fake_auth => {
            use kizuna_module_identity::{ServiceKey, ZitadelDirectory};
            // A bad key loses the re-check, not the server (readiness is Postgres only).
            match ServiceKey::parse(key.expose()) {
                Ok(key) => {
                    let http = reqwest::Client::builder()
                        .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
                        .build()
                        .context("building the identity HTTP client")?;
                    identity.recheck_with(std::sync::Arc::new(ZitadelDirectory::new(
                        &issuer, key, http,
                    )));
                }
                Err(err) => tracing::error!(error = %err, "no account re-check"),
            }
        }
        _ => tracing::warn!(
            "no account re-check: a person turned off at the identity server keeps their sessions until they expire"
        ),
    }
    Ok(identity)
}

fn telemetry_settings(config: &Config) -> Settings {
    let t = &config.telemetry;
    let otlp = config
        .openobserve
        .credentials
        .as_ref()
        .filter(|_| t.export)
        .map(|(user, password)| {
            let mut otlp = Otlp::basic_auth(
                config.openobserve.otlp_endpoint(),
                user.expose(),
                password.expose(),
            );
            otlp.metrics_interval = Duration::from_secs(t.metrics_interval_secs);
            otlp
        });
    Settings {
        service_name: "kizuna",
        service_version: kizuna_build_info::LONG_VERSION,
        environment: config.deployment.environment.clone(),
        log_filter: t.log.clone(),
        sample_ratio: t.sample_ratio,
        otlp,
    }
}

/// Every accepted connection sends at once (`TCP_NODELAY`; axum 0.8.9
/// leaves Nagle on). Gateway frames are small and latency-bound: with Nagle,
/// a reply or event written while an earlier one is unacknowledged waits
/// for the peer's (delayed) ACK. Measured with `loadgen` (slice 6.1, 1,000
/// sessions at 200 messages/s): delivery p99 ~140 ms with Nagle, ~14 ms without.
fn no_delay(tcp: &mut tokio::net::TcpStream) {
    if let Err(e) = tcp.set_nodelay(true) {
        tracing::debug!(error = %e, "TCP_NODELAY not set on a connection");
    }
}

/// How long open requests get to finish once draining starts.
const HTTP_DRAIN: Duration = Duration::from_secs(10);

/// The dependency probes as a long-lived task: a panic in a round restarts
/// it (after the backoff), and nothing else.
struct ProbeLoop(Monitor);

impl LongLived for ProbeLoop {
    async fn step(&mut self) -> Pace {
        self.0.run_once().await;
        Pace::After(PROBE_INTERVAL)
    }
}

/// How often accounts are re-checked at the identity server (each is asked
/// about when its last check is 9 minutes old: within 10 in all).
const RECHECK_INTERVAL: Duration = Duration::from_secs(60);

/// The account re-check (slice 3.3): accounts turned off at the identity
/// server lose their sessions.
struct RecheckLoop(kizuna_module_identity::Identity);

impl LongLived for RecheckLoop {
    async fn step(&mut self) -> Pace {
        match self.0.recheck().await {
            Ok(0) => {}
            Ok(n) => tracing::info!(sessions = n, "account re-check signed sessions out"),
            Err(err) => tracing::warn!(error = %err, "account re-check failed"),
        }
        Pace::After(RECHECK_INTERVAL)
    }
}

/// How often idempotency keys past their 24 hours are pruned.
const PRUNE_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Keys deleted per statement (each its own short transaction, so a send
/// never waits long behind it).
const PRUNE_BATCH: i64 = 5_000;

/// The idempotency-key prune (slice 6.3; docs/03 §5.12): keys older than
/// a day go, a batch at a time, until none are left; then it waits.
struct PruneLoop(kizuna_module_infra::Idempotency);

impl LongLived for PruneLoop {
    async fn step(&mut self) -> Pace {
        match self.0.prune(PRUNE_BATCH).await {
            Ok(n) if n >= PRUNE_BATCH.unsigned_abs() => {
                tracing::debug!(keys = n, "idempotency keys pruned; more to go");
                Pace::Now
            }
            Ok(0) => Pace::After(PRUNE_INTERVAL),
            Ok(n) => {
                tracing::info!(keys = n, "idempotency keys older than a day pruned");
                Pace::After(PRUNE_INTERVAL)
            }
            Err(err) => {
                tracing::warn!(error = %err, "idempotency prune failed");
                Pace::After(PRUNE_INTERVAL)
            }
        }
    }
}

/// How often expired detached sessions are let go (slice 2.4): a dropped
/// connection's session waits [`gateway::replay::REPLAY_AGE`] to be
/// resumed; registering also sweeps, so this only bounds a quiet node.
const RESUME_SWEEP_INTERVAL: Duration = Duration::from_secs(10);

/// Lets go of detached sessions nobody came back for.
struct ResumeSweep(gateway::registry::Sessions);

impl LongLived for ResumeSweep {
    async fn step(&mut self) -> Pace {
        self.0.sweep();
        Pace::After(RESUME_SWEEP_INTERVAL)
    }
}

/// Ends presence grace periods and do-not-disturb that ran out (slice
/// 8.1), every [`gateway::presence::TICK`].
struct PresenceTick(gateway::presence::Presence);

impl LongLived for PresenceTick {
    async fn step(&mut self) -> Pace {
        self.0.tick();
        Pace::After(gateway::presence::TICK)
    }
}

/// The data keys of stored content (ADR 034), wrapped by OpenBao Transit
/// with the server's AppRole. Without a Transit key or the AppRole this
/// server refuses to send messages (said here, at startup): stored content
/// is never written in the clear.
fn keys(config: &Config, pool: sqlx::PgPool) -> Option<kizuna_module_crypto::Keys> {
    use kizuna_module_crypto::{KeyCacheConfig, Keys, Transit, TransitConfig};
    let (Some(key), Some(approle)) = (&config.openbao.transit_key, &config.openbao.approle) else {
        tracing::warn!(
            "no [openbao] transit_key, or no AppRole to use it: this server refuses to send messages"
        );
        return None;
    };
    let transit = Transit::new(TransitConfig {
        url: config.openbao.url.clone(),
        key: key.clone(),
        role_id: zeroize::Zeroizing::new(approle.role_id.expose().to_owned()),
        secret_id: zeroize::Zeroizing::new(approle.secret_id.expose().to_owned()),
    });
    match transit {
        Ok(transit) => {
            tracing::info!(key = %key, "messages are sealed with data keys wrapped by OpenBao Transit");
            Some(Keys::new(
                pool,
                std::sync::Arc::new(transit),
                KeyCacheConfig::default(),
            ))
        }
        Err(e) => {
            tracing::error!(error = %e, "OpenBao Transit unusable: this server refuses to send messages");
            None
        }
    }
}

/// Start order (docs/02 §6): telemetry (in `serve_main`) → dependency
/// clients → background tasks → gateway; each registers how it stops, so
/// shutdown runs in reverse. Dependency clients connect lazily and never
/// block startup.
async fn serve(config: Config, exporting: bool) -> Result<()> {
    let kernel = Kernel::start();

    // Dependency clients, behind their circuit breakers.
    let breaker = probes::breaker_config(PROBE_TIMEOUT);
    let probes = probes::guarded(probes::all(&config)?, |name| kernel.breaker(name, breaker));
    let monitor = Monitor::new(probes, PROBE_TIMEOUT);

    // Background tasks.
    let probing = monitor.clone();
    kernel
        .supervise(TaskSpec::new("health.probes"), move || {
            ProbeLoop(probing.clone())
        })
        .await;
    let process = ProcessSampler::start(PROCESS_SAMPLE_INTERVAL)
        .inspect_err(|e| tracing::warn!(error = %e, "process sampling unavailable"))
        .ok();

    // Modules, on the request pool; it closes after the listeners stop.
    let pool = database::request_pool(&config.postgres)?;
    let identity = identity(&config, pool.clone())?;
    // Session places (slice 3.7), when a database is named.
    if let Some(path) = config.geoip.database.clone() {
        let geo = geoip::GeoIp::new(path);
        identity.find_places_with(geo.clone());
        let http = reqwest::Client::builder()
            .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("building the place database's HTTP client")?;
        let download = config.geoip.download;
        kernel
            .supervise(TaskSpec::new("geoip.refresh"), move || geoip::GeoIpLoop {
                geo: geo.clone(),
                download,
                http: http.clone(),
            })
            .await;
    } else {
        tracing::info!("[geoip] no database: session places are unknown");
    }
    let access = kizuna_module_access::Access::new(
        pool.clone(),
        authz::spicedb(&config.spicedb, &kernel)?,
        kizuna_module_access::CacheConfig::default(),
    );
    let relaying = access.clone();
    kernel
        .supervise(TaskSpec::new("authz.relay"), move || relaying.relay())
        .await;
    let watching = access.clone();
    kernel
        .supervise(TaskSpec::new("authz.watch"), move || watching.watcher())
        .await;
    // Message search (12.2): the index search reads and the indexer feeds.
    let index: Option<std::sync::Arc<dyn search::MessageIndex>> =
        match search::OpenSearch::new(&config.opensearch) {
            Ok(index) => Some(std::sync::Arc::new(index)),
            Err(e) => {
                tracing::error!(error = %e, "[opensearch] unusable: message search is off");
                None
            }
        };
    // Woken after a commit that wrote events (the bus's relay, below).
    let relay_wake = events::Wake::default();
    let workspaces = workspaces::Workspaces::new(
        pool.clone(),
        identity.clone(),
        access.clone(),
        config.directory.clone(),
    )
    .with_keys(keys(&config, pool.clone()))
    .with_files(media_http::files(&config))
    .with_link_cards(link_cards::LinkCards::from_default())
    .with_search(index.clone())
    .with_relay_wake(relay_wake.clone())
    .with_mail(mail::Mail::from_config(&config.mail)?)
    .with_subject_key(
        config
            .compliance
            .subject_key
            .as_ref()
            .map(|k| workspaces::erasure_ledger::SubjectKey::new(k.expose().as_bytes())),
    );
    let pruning = kizuna_module_infra::Idempotency::new(pool.clone());
    kernel
        .supervise(TaskSpec::new("infra.idempotency_prune"), move || {
            PruneLoop(pruning.clone())
        })
        .await;
    let facts: std::sync::Arc<dyn kizuna_module_access::FactSource> =
        std::sync::Arc::new(workspaces.facts());
    let reconciling = access.clone();
    let reconcile_facts = facts.clone();
    kernel
        .supervise(TaskSpec::new("authz.reconcile"), move || {
            kizuna_module_access::Reconciler::new(
                reconciling.clone(),
                reconcile_facts.clone(),
                authz::RECONCILE_EVERY,
            )
        })
        .await;
    let partitioning = pool.clone();
    kernel
        .supervise(TaskSpec::new("messaging.channel_events"), move || {
            upkeep::ChannelEventsLoop(partitioning.clone())
        })
        .await;
    let counting = pool.clone();
    kernel
        .supervise(TaskSpec::new("messaging.activity"), move || {
            upkeep::ActivityLoop(counting.clone())
        })
        .await;
    let partitioning = pool.clone();
    kernel
        .supervise(TaskSpec::new("readstate.notifications"), move || {
            upkeep::NotificationsLoop(partitioning.clone())
        })
        .await;
    let partitioning = pool.clone();
    kernel
        .supervise(TaskSpec::new("audit.events"), move || {
            upkeep::AuditEventsLoop(partitioning.clone())
        })
        .await;
    let sweeping = workspaces.clone();
    kernel
        .supervise(TaskSpec::new("media.sweep"), move || {
            upkeep::FilesLoop(sweeping.clone())
        })
        .await;
    // The event bus (2.5): the outbox relayed to JetStream.
    match events::JetStream::connect(&config.nats, "kizuna").await {
        Ok(js) => {
            events::EventBus::new(pool.clone(), js.clone())
                .with_wake(relay_wake)
                .start(&kernel)
                .await;
            // The search indexer (12.2), a durable consumer, and its watch
            // (catch-ups from Postgres when the stream let go of events).
            if let Some(index) = index {
                let watching = pool.clone();
                let js_watch = js.clone();
                kernel
                    .supervise(TaskSpec::new("search.watch"), move || {
                        search::watch::Watch {
                            pool: watching.clone(),
                            js: js_watch.clone(),
                        }
                    })
                    .await;
                let indexing = workspaces.clone();
                kernel
                    .supervise(TaskSpec::new("search.indexer"), move || {
                        events::Consumer::new(
                            js.clone(),
                            std::sync::Arc::new(workspaces::Indexer::new(
                                indexing.clone(),
                                index.clone(),
                            )),
                        )
                    })
                    .await;
            }
        }
        Err(e) => tracing::error!(error = %e, "[nats] unusable: events stay in the outbox"),
    }
    let jobs = kizuna_module_jobs::Jobs::new(pool.clone(), &work::node_name());
    kernel
        .shutdown()
        .on_stop("postgres", Duration::from_secs(2), move || async move {
            pool.close().await;
        });

    // Gateway: the admin listener, then the public one (which stops first).
    let gateway = gateway::Gateway::new(
        gateway::Policy::from_config(&config.clients),
        &config.gateway,
    );
    // The gateway hears about sessions through the audit log (slice 3.5).
    gateway.hear(&identity, workspaces.audit().clone());
    let reading = audit::IdpLoop {
        identity: identity.clone(),
        audit: workspaces.audit().clone(),
        sessions: gateway.sessions().clone(),
    };
    kernel
        .supervise(TaskSpec::new("audit.idp_events"), move || reading.clone())
        .await;
    // Open workspace logs hear their new entries (follow-up 10.5).
    let (logging, watching) = (workspaces.clone(), gateway.sessions().clone());
    kernel
        .supervise(TaskSpec::new("audit.live_log"), move || {
            audit_live::LiveLog::new(logging.clone(), watching.clone())
        })
        .await;
    let sweeping = gateway.sessions().clone();
    kernel
        .supervise(TaskSpec::new("gateway.resume_sweep"), move || {
            ResumeSweep(sweeping.clone())
        })
        .await;
    let ticking = gateway.presence().clone();
    kernel
        .supervise(TaskSpec::new("gateway.presence"), move || {
            PresenceTick(ticking.clone())
        })
        .await;
    // The do not disturb schedule as presence (13.3), flipped at its edges.
    let (scheduling, scheduled) = (gateway.presence().clone(), workspaces.clone());
    kernel
        .supervise(TaskSpec::new("gateway.dnd_schedule"), move || {
            gateway::presence::schedule::ScheduleClock::new(scheduling.clone(), scheduled.clone())
        })
        .await;
    // Durable jobs (2.7): their messaging kinds (7.5) tell the connections
    // here, so they start once the gateway is made.
    let live = work::Live {
        workspaces: workspaces.clone(),
        sessions: gateway.sessions().clone(),
        presence: gateway.presence().clone(),
    };
    work::start(&kernel, &jobs, work::handlers(&live)).await;
    let rechecking = identity.clone();
    kernel
        .supervise(TaskSpec::new("identity.recheck"), move || {
            RecheckLoop(rechecking.clone())
        })
        .await;
    let admin_listen = config.server.admin_listen;
    let admin = tokio::net::TcpListener::bind(admin_listen)
        .await
        .with_context(|| format!("binding the admin listener {admin_listen}"))?;
    let admin = tokio::spawn(
        axum::serve(
            admin,
            ops::router(
                kernel.tree().clone(),
                gateway.sessions().clone(),
                authz::Authz { access, facts },
                config.server.chaos,
            )
            .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(kernel.shutdown().stopping().wait())
        .into_future(),
    );
    kernel
        .shutdown()
        .on_stop("admin", Duration::from_secs(1), move || async move {
            let _ = admin.await;
        });

    let listen = config.server.listen.clone();
    let state = http::AppState {
        monitor,
        started: std::time::Instant::now(),
        process,
        telemetry: TelemetryInfo {
            exporting,
            trace_url_template: exporting.then(|| config.openobserve.trace_url_template()),
        },
        metrics: kizuna_telemetry::http::HttpMetrics::new(),
        deployment: DeploymentInfo {
            environment: config.deployment.environment.clone(),
            mode: config.deployment.mode.as_str().to_owned(),
        },
        secrets: secrets_info(&config),
        shutdown: kernel.shutdown().clone(),
        gateway,
        identity,
        workspaces,
    };
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("binding {listen}"))?;
    // `/readyz` turns false at the stop signal; open requests then finish.
    let public = tokio::spawn(
        axum::serve(
            axum::serve::ListenerExt::tap_io(listener, no_delay),
            http::router(state).into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(kernel.shutdown().stopping().wait())
        .into_future(),
    );
    kernel
        .shutdown()
        .on_stop("http", HTTP_DRAIN, move || async move {
            match public.await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::error!(error = %e, "HTTP server failed"),
                Err(e) => tracing::error!(error = %e, "HTTP server task failed"),
            }
        });

    tracing::info!(
        version = kizuna_build_info::LONG_VERSION,
        listen = %listen,
        admin_listen = %admin_listen,
        telemetry_export = exporting,
        environment = %config.deployment.environment,
        mode = config.deployment.mode.as_str(),
        "kizuna listening on http://{listen} (/livez, /readyz, /diagz, /ws, /v1/identity, /v1/invites); ops on http://{admin_listen}/opsz"
    );

    stop_signal().await;
    tracing::info!("shutting down: draining");
    for (subsystem, outcome) in kernel.shutdown().run().await {
        if outcome != kizuna_kernel::Stopped::InTime {
            tracing::warn!(subsystem, "stopped late");
        }
    }
    tracing::info!("stopped");
    Ok(())
}

/// Ctrl-C, or SIGTERM (what Docker and Dokploy send).
async fn stop_signal() {
    let interrupt = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::warn!(error = %e, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                term.recv().await;
            }
            Err(e) => {
                tracing::warn!(error = %e, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

fn banner() -> String {
    format!("kizuna {}", kizuna_build_info::LONG_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn embedded_licences_cover_this_binary() {
        let notices = kizuna_notices::Notices::parse(LICENSES_JSON).unwrap();
        assert_eq!(notices.binary, "kizuna");
        for krate in ["axum", "tokio", "sqlx-core", "async-nats"] {
            assert!(
                notices.crates.iter().any(|c| c.name == krate),
                "{krate} missing from licenses.json"
            );
        }
        assert!(notices.crates.iter().all(|c| !c.name.starts_with("kizuna")));
        assert!(notices.plain_text().contains("MIT License"));
    }

    #[tokio::test]
    async fn accepted_connections_send_without_delay() {
        use axum::serve::{Listener as _, ListenerExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut listener = listener.tap_io(no_delay);
        let (_client, (accepted, _)) =
            tokio::join!(tokio::net::TcpStream::connect(addr), listener.accept());
        assert!(accepted.nodelay().unwrap());
    }

    #[test]
    fn banner_names_binary_version_and_commit() {
        let b = banner();
        assert!(b.starts_with("kizuna "));
        assert!(b.contains(kizuna_build_info::VERSION));
        assert!(b.contains(kizuna_build_info::GIT_SHA));
    }

    #[tokio::test]
    async fn committed_dev_config_parses_and_builds_every_probe() {
        // The real config file + placeholder secrets: proves file, config schema and
        // probe wiring agree, without needing ~/.kizuna/secrets (e.g. on CI).
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/kizuna.dev.toml");
        let text = std::fs::read_to_string(path).unwrap();
        let secrets = kizuna_config::SecretSource::from_pairs([
            ("OPENSEARCH_ADMIN_PASSWORD", "placeholder"),
            ("S3_APP_ACCESS_KEY", "placeholder"),
            ("S3_APP_SECRET_KEY", "placeholder"),
            ("OPENOBSERVE_ROOT_EMAIL", "placeholder"),
            ("OPENOBSERVE_ROOT_PASSWORD", "placeholder"),
            ("KIZUNA_DB_APP_PASSWORD", "placeholder"),
            ("KIZUNA_DB_MIGRATOR_PASSWORD", "placeholder"),
            ("SPICEDB_PRESHARED_KEY", "placeholder"),
            ("ZITADEL_SERVICE_KEY", "placeholder"),
        ]);
        let cfg = Config::from_str_with(&text, &secrets).unwrap();
        assert_eq!(cfg.postgres.min_major_version, 18);
        assert!(
            cfg.postgres.password.is_some(),
            "dev uses the shared Postgres as kizuna_app"
        );
        assert!(cfg.telemetry.export, "dev exports to OpenObserve");
        let settings = telemetry_settings(&cfg);
        assert_eq!(
            settings.otlp.map(|o| o.endpoint).as_deref(),
            Some("https://observe-dev.bitbound.app/api/default")
        );
        let names: Vec<_> = probes::all(&cfg)
            .unwrap()
            .iter()
            .map(|p| p.name())
            .collect();
        assert_eq!(
            names,
            [
                "postgres",
                "nats",
                "openbao",
                "valkey",
                "opensearch",
                "openobserve",
                "s3",
                "zitadel",
                "spicedb"
            ]
        );
    }

    #[tokio::test]
    async fn the_dev_server_config_parses_and_trusts_the_proxy_header() {
        // deploy/dokploy/kizuna-server.compose.yml runs with this file.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../config/kizuna.dev-server.toml"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let secrets = kizuna_config::SecretSource::from_pairs([
            ("OPENSEARCH_ADMIN_PASSWORD", "placeholder"),
            ("S3_APP_ACCESS_KEY", "placeholder"),
            ("S3_APP_SECRET_KEY", "placeholder"),
            ("OPENOBSERVE_ROOT_EMAIL", "placeholder"),
            ("OPENOBSERVE_ROOT_PASSWORD", "placeholder"),
            ("KIZUNA_DB_APP_PASSWORD", "placeholder"),
            ("KIZUNA_DB_MIGRATOR_PASSWORD", "placeholder"),
            ("NATS_PASSWORD", "placeholder"),
            ("VALKEY_PASSWORD", "placeholder"),
            ("SPICEDB_PRESHARED_KEY", "placeholder"),
            ("ZITADEL_SERVICE_KEY", "placeholder"),
        ]);
        let cfg = Config::from_str_with(&text, &secrets).unwrap();
        assert_eq!(cfg.server.listen.to_string(), "0.0.0.0:7400");
        assert!(cfg.server.admin_listen.ip().is_loopback());
        assert_eq!(
            cfg.gateway.client_ip_header.as_deref(),
            Some("x-forwarded-for")
        );
        assert!(cfg.valkey.password.is_some() && cfg.nats.password.is_some());
        assert_eq!(probes::all(&cfg).unwrap().len(), 9);
        assert_eq!(cfg.spicedb.endpoint, "http://spicedb:50051");
        assert_eq!(cfg.zitadel.issuer, "https://idm-dev.bitbound.app");
        // It serves Kizuna Dev: invite pages open kizuna-dev:// links.
        assert_eq!(cfg.clients.app_scheme, "kizuna-dev");
    }
}
