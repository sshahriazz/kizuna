//! `kizuna`: the Kizuna server binary (composition root).
//!
//! Slice 0.2: `serve` (health endpoints + background dependency probes) and
//! `doctor`. Bounded contexts are wired in here from Phase 2 onwards.

mod doctor;
mod http;
mod probes;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kizuna_config::Config;
use kizuna_health::Monitor;

/// How often probes re-run while serving, and how long one probe may take.
/// Target: a failed dependency shows in /readyz within 2 s (slice 0.2).
/// Probes fail fast where the client knows it is disconnected, so the worst case is
/// about one interval.
const PROBE_INTERVAL: Duration = Duration::from_secs(1);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);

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
    let result = match cli.command {
        Some(Command::Serve(arg)) => runtime()
            .and_then(|rt| rt.block_on(serve(arg)))
            .map(|()| true),
        Some(Command::Doctor(arg)) => runtime().and_then(|rt| rt.block_on(doctor(arg))),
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
    // One TLS crypto provider for every client library (docs/02-ARCHITECTURE.md §11.2).
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting Tokio runtime")
}

fn monitor_for(arg: &ConfigArg) -> Result<Monitor> {
    let config = Config::load(&arg.config)?;
    Ok(Monitor::new(probes::all(&config)?, PROBE_TIMEOUT))
}

async fn doctor(arg: ConfigArg) -> Result<bool> {
    let monitor = monitor_for(&arg)?;
    Ok(doctor::run(&monitor).await)
}

async fn serve(arg: ConfigArg) -> Result<()> {
    let listen = Config::load(&arg.config)?.server.listen;
    let monitor = monitor_for(&arg)?;
    let probes = monitor.spawn_loop(PROBE_INTERVAL);

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("binding {listen}"))?;
    println!(
        "{} listening on http://{listen}  (/livez, /readyz)",
        banner()
    );

    axum::serve(listener, http::router(http::AppState { monitor }))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            println!("shutting down");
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
        ]);
        let cfg = Config::from_str_with(&text, &secrets).unwrap();
        assert_eq!(cfg.postgres.min_major_version, 18);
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
