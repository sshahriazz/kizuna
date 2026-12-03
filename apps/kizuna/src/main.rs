//! `kizuna`: the Kizuna server binary (composition root).
//!
//! `serve` (health and diagnostics endpoints, background dependency probes,
//! telemetry to OpenObserve) and `doctor`. Bounded contexts are wired in here from
//! Phase 2 onwards.

mod doctor;
mod http;
mod probes;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kizuna_config::Config;
use kizuna_config::SecretOrigin;
use kizuna_contract_health::{DeploymentInfo, SecretsInfo, TelemetryInfo};
use kizuna_health::Monitor;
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
    /// Check every dependency once and explain what is wrong. Exit 1 if not ready.
    Doctor(ConfigArg),
    /// Load the configuration (file → env overrides → OpenBao/env/files secrets →
    /// prod guards) and show the result, without secret values.
    Config(ConfigArg),
    /// Print version and source commit.
    Version,
}

#[derive(Debug, clap::Args)]
struct ConfigArg {
    /// Configuration file.
    #[arg(long, env = "KIZUNA_CONFIG", default_value = "config/kizuna.dev.toml")]
    config: PathBuf,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // One TLS crypto provider for every client library (docs/02-ARCHITECTURE.md §11.2),
    // installed before anything (telemetry exporters included) builds a TLS client.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let result = match cli.command {
        Some(Command::Serve(arg)) => serve_main(&arg).map(|()| true),
        Some(Command::Doctor(arg)) => {
            Config::load(&arg.config).and_then(|config| runtime()?.block_on(doctor(&config)))
        }
        Some(Command::Config(arg)) => Config::load(&arg.config).map(|config| {
            print!("{}", describe_config(&config));
            true
        }),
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

fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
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
    Ok(doctor::run(&monitor).await)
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
        "pin login    {}",
        if config.auth.pin_login {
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
        "openbao      {} (kv {}: {})",
        config.openbao.url,
        config.openbao.kv_mount,
        if config.openbao.kv_paths.is_empty() {
            "not used".to_owned()
        } else {
            config.openbao.kv_paths.join(", ")
        }
    );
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

async fn serve(config: Config, exporting: bool) -> Result<()> {
    let listen = config.server.listen.clone();
    let monitor = Monitor::new(probes::all(&config)?, PROBE_TIMEOUT);
    let probes = monitor.spawn_loop(PROBE_INTERVAL);
    let process = ProcessSampler::start(PROCESS_SAMPLE_INTERVAL)
        .inspect_err(|e| tracing::warn!(error = %e, "process sampling unavailable"))
        .ok();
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
    };

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("binding {listen}"))?;
    tracing::info!(
        version = kizuna_build_info::LONG_VERSION,
        listen = %listen,
        telemetry_export = exporting,
        environment = %config.deployment.environment,
        mode = config.deployment.mode.as_str(),
        "kizuna listening on http://{listen} (/livez, /readyz, /diagz)"
    );

    axum::serve(listener, http::router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutting down");
        })
        .await
        .context("HTTP server")?;
    probes.abort();
    Ok(())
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
        ]);
        let cfg = Config::from_str_with(&text, &secrets).unwrap();
        assert_eq!(cfg.postgres.min_major_version, 18);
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
                "s3"
            ]
        );
    }
}
