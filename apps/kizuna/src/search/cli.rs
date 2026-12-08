//! `kizuna search` (follow-up of 12.2): the message index's backfills, run
//! by the server's `maintenance` jobs (`crate::workspaces::search_backfill`),
//! read and started with the server's configuration (`[postgres]`).
//!
//! - `kizuna search reindex`: indexes every message again from Postgres
//!   (what came before the indexer, what the stream dropped), at most
//!   `--rate` a second; resumable. Exit 1 if one is under way already
//!   (`--restart` starts it over).
//! - `kizuna search status`: where the reindex and the catch-up are.

use std::fmt::Write as _;

use anyhow::Result;
use clap::Subcommand;
use kizuna_module_infra::{Backfill, Backfills};

use crate::ConfigArg;
use crate::workspaces::{CATCH_UP, PER_SECOND, REINDEX, begin_reindex};

#[derive(Debug, Subcommand)]
pub enum SearchCommand {
    /// Index every message again from Postgres, in the background (the
    /// server's maintenance jobs). Exit 1 if a reindex is under way.
    Reindex {
        #[command(flatten)]
        config: ConfigArg,
        /// Messages a second at most.
        #[arg(long, default_value_t = PER_SECOND)]
        rate: u32,
        /// Start over even if one is under way.
        #[arg(long)]
        restart: bool,
    },
    /// Where the reindex and the catch-up are.
    Status {
        #[command(flatten)]
        config: ConfigArg,
    },
}

/// One backfill as `status` shows it.
fn line(name: &str, b: Option<&Backfill>) -> String {
    let mut out = format!("{name}: ");
    match b {
        None => out.push_str("never ran"),
        Some(b) => {
            let _ = write!(
                out,
                "pass {} step {}, {} done, {}",
                b.pass,
                b.step,
                b.done,
                if b.finished_at_ms.is_some() {
                    "finished"
                } else {
                    "under way"
                }
            );
        }
    }
    out.push('\n');
    out
}

/// Runs `command`; whether it succeeded (the exit code).
///
/// # Errors
/// The configuration doesn't load, or Postgres fails.
pub fn run(command: SearchCommand) -> Result<bool> {
    let config = match &command {
        SearchCommand::Reindex { config, .. } | SearchCommand::Status { config } => {
            kizuna_config::Config::load(&config.config)?
        }
    };
    crate::runtime()?.block_on(async {
        let pool = crate::database::request_pool(&config.postgres)?;
        let backfills = Backfills::new(pool.clone());
        let ok = match command {
            SearchCommand::Reindex { rate, restart, .. } => {
                match begin_reindex(&pool, rate, restart)
                    .await
                    .map_err(anyhow::Error::msg)?
                {
                    Some(pass) => {
                        println!(
                            "reindex {pass} queued: `kizuna search status` shows how far it is"
                        );
                        true
                    }
                    None => {
                        let now = backfills.get(REINDEX).await.map_err(anyhow::Error::msg)?;
                        print!(
                            "a reindex is under way (--restart starts it over)\n{}",
                            line(REINDEX, now.as_ref())
                        );
                        false
                    }
                }
            }
            SearchCommand::Status { .. } => {
                for name in [REINDEX, CATCH_UP] {
                    let b = backfills.get(name).await.map_err(anyhow::Error::msg)?;
                    print!("{}", line(name, b.as_ref()));
                }
                true
            }
        };
        pool.close().await;
        Ok(ok)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_says_how_far_each_backfill_is() {
        assert_eq!(line(REINDEX, None), "search.reindex: never ran\n");
        let b = Backfill {
            name: REINDEX.into(),
            pass: uuid::Uuid::nil(),
            step: 2,
            state: "{}".into(),
            done: 400,
            started_at_ms: 0,
            updated_at_ms: 0,
            finished_at_ms: None,
        };
        assert!(line(REINDEX, Some(&b)).ends_with("step 2, 400 done, under way\n"));
    }
}
