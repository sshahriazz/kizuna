//! `cargo xtask sqlx-prepare [--check]`: the compile-time query metadata
//! (`.sqlx/` at the workspace root) that lets `sqlx::query!` check every
//! query against the schema without a database at build time.
//!
//! What `cargo sqlx prepare --workspace` does, without installing sqlx-cli:
//! 1. makes a throwaway database next to `KIZUNA_TEST_DATABASE_URL` (a
//!    Postgres where you may create databases) and applies every module's
//!    migrations (`modules/<name>/migrations`, tracked in
//!    `<name>._sqlx_migrations`, as the module itself does);
//! 2. recompiles the crates that use the query macros against it, with
//!    `SQLX_OFFLINE_DIR` set, so the macros save what they checked;
//! 3. replaces `.sqlx/` with that (`--check`: fails if it differs, for CI);
//! 4. drops the database.
//!
//! The migrations run through sqlx's runtime migrator, not the modules'
//! own code: a crate whose queries aren't prepared yet doesn't compile.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};
use sqlx::Connection as _;
use sqlx::Executor as _;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgConnection;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";
const OUT: &str = ".sqlx";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace")
        .to_path_buf()
}

/// `postgres://u@h:5432/postgres?x=y` with the database swapped for `name`.
fn with_database(url: &str, name: &str) -> Result<String> {
    let (head, query) = url
        .split_once('?')
        .map_or((url, None), |(h, q)| (h, Some(q)));
    let scheme_end = head.find("://").context("not a postgres:// URL")? + 3;
    let base = match head[scheme_end..].find('/') {
        Some(slash) => &head[..scheme_end + slash],
        None => head,
    };
    Ok(match query {
        Some(q) => format!("{base}/{name}?{q}"),
        None => format!("{base}/{name}"),
    })
}

/// Workspace crates that use the query macros (their sources mention one).
fn macro_crates(root: &Path) -> Result<Vec<String>> {
    let mut crates = Vec::new();
    for group in [
        "apps",
        "modules",
        "platform",
        "contracts",
        "client",
        "features",
    ] {
        let Ok(entries) = std::fs::read_dir(root.join(group)) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let Ok(manifest) = std::fs::read_to_string(dir.join("Cargo.toml")) else {
                continue;
            };
            if !uses_macros(&dir.join("src"))? {
                continue;
            }
            let name = manifest
                .lines()
                .find_map(|l| l.trim().strip_prefix("name = "))
                .map(|n| n.trim_matches('"').to_owned())
                .with_context(|| format!("no package name in {}", dir.display()))?;
            crates.push(name);
        }
    }
    crates.sort();
    Ok(crates)
}

fn uses_macros(dir: &Path) -> Result<bool> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(false);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if uses_macros(&path)? {
                return Ok(true);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path)?;
            if ["query!(", "query_as!(", "query_scalar!("]
                .iter()
                .any(|m| text.contains(m))
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The files in `dir` (name → contents).
fn files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json") {
            let name = entry.file_name().to_string_lossy().into_owned();
            out.insert(name, std::fs::read(&path)?);
        }
    }
    Ok(out)
}

async fn migrate(url: &str, root: &Path) -> Result<()> {
    let mut conn = PgConnection::connect(url).await?;
    let mut modules: Vec<PathBuf> = std::fs::read_dir(root.join("modules"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("migrations").is_dir())
        .collect();
    modules.sort();
    for module in modules {
        let schema = module
            .file_name()
            .and_then(|n| n.to_str())
            .context("module directory name")?
            .to_owned();
        let mut migrator = Migrator::new(module.join("migrations")).await?;
        migrator.dangerous_set_table_name(format!("{schema}._sqlx_migrations"));
        migrator.create_schema(schema.clone());
        migrator
            .run(&mut conn)
            .await
            .with_context(|| format!("{schema} migrations"))?;
        eprintln!("sqlx-prepare: {schema} migrated");
    }
    conn.close().await?;
    Ok(())
}

async fn drop_database(admin_url: &str, name: &str) -> Result<()> {
    let mut admin = PgConnection::connect(admin_url).await?;
    admin
        .execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {name} WITH (FORCE)"
        )))
        .await?;
    admin.close().await?;
    Ok(())
}

fn prepare(url: &str, root: &Path, into: &Path) -> Result<()> {
    let crates = macro_crates(root)?;
    if crates.is_empty() {
        bail!("no crate uses sqlx's query macros");
    }
    // Their macros only run when they compile: make them.
    let mut clean = Command::new(env!("CARGO"));
    clean.current_dir(root).arg("clean").arg("--quiet");
    for name in &crates {
        clean.args(["-p", name]);
    }
    if !clean.status()?.success() {
        bail!("cargo clean failed");
    }
    let mut check = Command::new(env!("CARGO"));
    check
        .current_dir(root)
        .args(["check", "--all-targets", "--quiet"])
        .env("DATABASE_URL", url)
        .env("SQLX_OFFLINE", "false")
        .env("SQLX_OFFLINE_DIR", into);
    for name in &crates {
        check.args(["-p", name]);
    }
    eprintln!("sqlx-prepare: checking {}", crates.join(", "));
    if !check.status()?.success() {
        bail!("a query doesn't match the schema (see above)");
    }
    Ok(())
}

pub fn run(check: bool) -> Result<bool> {
    let admin_url = std::env::var(ENV).with_context(|| {
        format!("set {ENV} to a Postgres where you may create databases, e.g. postgres://localhost:5432/postgres")
    })?;
    let root = root();
    let name = format!(
        "kizuna_sqlx_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
    );
    let url = with_database(&admin_url, &name)?;
    let scratch = root.join("target").join("sqlx-prepare");
    if scratch.exists() {
        std::fs::remove_dir_all(&scratch)?;
    }
    std::fs::create_dir_all(&scratch)?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let mut admin = PgConnection::connect(&admin_url)
            .await
            .with_context(|| format!("connecting to {ENV}"))?;
        admin
            .execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await?;
        admin.close().await?;
        anyhow::Ok(())
    })?;
    let made = rt
        .block_on(migrate(&url, &root))
        .and_then(|()| prepare(&url, &root, &scratch));
    let dropped = rt.block_on(drop_database(&admin_url, &name));
    made?;
    dropped?;

    let out = root.join(OUT);
    let (now, was) = (files(&scratch)?, files(&out)?);
    if now == was {
        eprintln!("sqlx-prepare: {OUT}/ is current ({} queries)", now.len());
        return Ok(true);
    }
    if check {
        let changed: Vec<_> = now
            .keys()
            .chain(was.keys())
            .filter(|k| now.get(*k) != was.get(*k))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        eprintln!(
            "sqlx-prepare: {OUT}/ is out of date ({} file(s) differ): run `cargo xtask sqlx-prepare`",
            changed.len()
        );
        return Ok(false);
    }
    if out.exists() {
        std::fs::remove_dir_all(&out)?;
    }
    std::fs::create_dir_all(&out)?;
    for (file, bytes) in &now {
        std::fs::write(out.join(file), bytes)?;
    }
    eprintln!("sqlx-prepare: wrote {OUT}/ ({} queries)", now.len());
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_database_in_a_url_is_swapped() {
        let swap = |u| with_database(u, "x").unwrap();
        assert_eq!(
            swap("postgres://localhost:5432/postgres"),
            "postgres://localhost:5432/x"
        );
        assert_eq!(
            swap("postgres://u@h/db?sslmode=require"),
            "postgres://u@h/x?sslmode=require"
        );
        assert_eq!(swap("postgres://u@h"), "postgres://u@h/x");
    }
}
