//! PostgreSQL for the modules: the request pool (as `kizuna_app`) and
//! `kizuna migrate` (as `kizuna_migrator`, the schema owner; ADR 033,
//! docs/03 §12).

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use kizuna_config::{DbLogin, PostgresConfig};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// The request pool (docs/03 §12: 12 of the 40 connections).
pub const REQUEST_POOL: u32 = 12;
/// How long a request waits for a connection before failing.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(3);
/// How long `kizuna migrate` keeps trying to reach the database (it may
/// start alongside it).
const MIGRATE_CONNECT_FOR: Duration = Duration::from_secs(60);

fn options(cfg: &PostgresConfig) -> Result<PgConnectOptions> {
    let mut options: PgConnectOptions = cfg.url.parse().context("invalid [postgres] url")?;
    if let Some(password) = &cfg.password {
        options = options.password(password.expose());
    }
    Ok(options.application_name("kizuna"))
}

/// The modules' pool; connects on first use, never at startup.
///
/// # Errors
/// The URL doesn't parse.
pub fn request_pool(cfg: &PostgresConfig) -> Result<PgPool> {
    Ok(PgPoolOptions::new()
        .max_connections(REQUEST_POOL)
        .min_connections(0)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_lazy_with(options(cfg)?))
}

fn migrator_options(cfg: &PostgresConfig, login: &DbLogin) -> Result<PgConnectOptions> {
    let mut options: PgConnectOptions = cfg.url.parse().context("invalid [postgres] url")?;
    options = options
        .username(&login.user)
        .application_name("kizuna migrate");
    if let Some(password) = &login.password {
        options = options.password(password.expose());
    }
    Ok(options)
}

/// `kizuna migrate`: brings every module's schema up to date, as the
/// migrator. Safe to run again, and on several nodes at once.
///
/// # Errors
/// No migrator login configured, the database stays unreachable, or a
/// migration fails.
pub async fn migrate(cfg: &PostgresConfig) -> Result<()> {
    let Some(login) = &cfg.migrator else {
        bail!("[postgres] migrator_user is not set: migrations run as the schema owner");
    };
    let options = migrator_options(cfg, login)?;
    let started = Instant::now();
    let pool = loop {
        match PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options.clone())
            .await
        {
            Ok(pool) => break pool,
            Err(err) if started.elapsed() < MIGRATE_CONNECT_FOR => {
                tracing::warn!(error = %err, "database not reachable yet; retrying");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(err) => {
                return Err(err).context(format!("connecting as {}", login.user));
            }
        }
    };
    let pending = kizuna_module_identity::pending_migrations(&pool).await?;
    kizuna_module_identity::migrate(&pool)
        .await
        .context("identity migrations")?;
    tracing::info!(applied = ?pending, "identity schema up to date");
    let pending = kizuna_module_access::pending_migrations(&pool).await?;
    kizuna_module_access::migrate(&pool)
        .await
        .context("access migrations")?;
    tracing::info!(applied = ?pending, "access schema up to date");
    let pending = kizuna_module_directory::pending_migrations(&pool).await?;
    kizuna_module_directory::migrate(&pool)
        .await
        .context("directory migrations")?;
    tracing::info!(applied = ?pending, "directory schema up to date");
    let pending = kizuna_module_conversation::pending_migrations(&pool).await?;
    kizuna_module_conversation::migrate(&pool)
        .await
        .context("conversation migrations")?;
    tracing::info!(applied = ?pending, "conversation schema up to date");
    let pending = kizuna_module_crypto::pending_migrations(&pool).await?;
    kizuna_module_crypto::migrate(&pool)
        .await
        .context("crypto migrations")?;
    tracing::info!(applied = ?pending, "crypto schema up to date");
    let pending = kizuna_module_messaging::pending_migrations(&pool).await?;
    kizuna_module_messaging::migrate(&pool)
        .await
        .context("messaging migrations")?;
    tracing::info!(applied = ?pending, "messaging schema up to date");
    let pending = kizuna_module_readstate::pending_migrations(&pool).await?;
    kizuna_module_readstate::migrate(&pool)
        .await
        .context("readstate migrations")?;
    tracing::info!(applied = ?pending, "readstate schema up to date");
    let pending = kizuna_module_media::pending_migrations(&pool).await?;
    kizuna_module_media::migrate(&pool)
        .await
        .context("media migrations")?;
    tracing::info!(applied = ?pending, "media schema up to date");
    let pending = kizuna_module_compliance::pending_migrations(&pool).await?;
    kizuna_module_compliance::migrate(&pool)
        .await
        .context("compliance migrations")?;
    tracing::info!(applied = ?pending, "compliance schema up to date");
    let pending = kizuna_module_infra::pending_migrations(&pool).await?;
    kizuna_module_infra::migrate(&pool)
        .await
        .context("infra migrations")?;
    tracing::info!(applied = ?pending, "infra schema up to date");
    let pending = kizuna_module_jobs::pending_migrations(&pool).await?;
    kizuna_module_jobs::migrate(&pool)
        .await
        .context("jobs migrations")?;
    tracing::info!(applied = ?pending, "jobs schema up to date");
    let pending = kizuna_module_audit::pending_migrations(&pool).await?;
    kizuna_module_audit::migrate(&pool)
        .await
        .context("audit migrations")?;
    tracing::info!(applied = ?pending, "audit schema up to date");
    let granted = crate::workspaces::backfill(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .context("the 5.1 backfill (create_channels)")?;
    let joined = crate::workspaces::backfill_joined(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .context("the 5.2 backfill (joined channels)")?;
    let defaults = crate::workspaces::backfill_default_joined(&pool)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .context("the 12.2 backfill (default channels joined)")?;
    tracing::info!(granted, joined, defaults, "backfills done");
    pool.close().await;
    Ok(())
}

/// `kizuna migrate`, after the schemas: replays the erasure ledger (slice
/// 14.2; docs/03 §11.4) as the migrator, from Postgres and its copy in the
/// files bucket, so a restored database never serves a key an erasure
/// destroyed. The bucket must be readable: otherwise this fails. With
/// `ledger_dir` (`--ledger-dir`: copies fetched from a backup, as the
/// restore drill does) the copies come from there instead and the bucket
/// isn't touched.
///
/// # Errors
/// No migrator login, Postgres, object storage or the directory failed.
pub async fn replay_erasures(
    config: &kizuna_config::Config,
    ledger_dir: Option<&std::path::Path>,
) -> Result<()> {
    let Some(login) = &config.postgres.migrator else {
        bail!("[postgres] migrator_user is not set: migrations run as the schema owner");
    };
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(migrator_options(&config.postgres, login)?)
        .await
        .context("connecting to replay the erasure ledger")?;
    let replayed = if let Some(dir) = ledger_dir {
        crate::workspaces::erasure_ledger::replay_from_dir(&pool, dir).await
    } else {
        let blobs = kizuna_module_media::Blobs::new(std::sync::Arc::new(crate::probes::s3_store(
            &config.s3,
        )?));
        crate::workspaces::replay_erasures(&pool, Some(&blobs)).await
    }
    .map_err(|e| anyhow::anyhow!("{e}"))
    .context("replaying the erasure ledger")?;
    tracing::info!(
        entries = replayed.entries,
        destroyed = replayed.destroyed,
        restored = replayed.restored,
        copied = replayed.copied,
        "erasure ledger replayed"
    );
    pool.close().await;
    Ok(())
}
