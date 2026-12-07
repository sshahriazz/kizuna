//! `kizuna jobs` (slice 2.7): the durable jobs' live state and actions,
//! our open replacement for "Oban Web". Reads Postgres as the server does
//! (`[postgres]` in the configuration); the Jobs dashboard in OpenObserve
//! keeps the history. Retry, cancel and discard are written to the audit
//! log in the same transaction (the system as actor, the job as target).

use anyhow::{Context as _, Result, bail};
use clap::Subcommand;
use kizuna_contract_audit as audit_contract;
use kizuna_module_audit::{ActorKind, Audit, NewEvent, Outcome, Source};
use kizuna_module_jobs::ops::{self, Detail, Filter, Summary};
use sqlx::PgPool;
use uuid::Uuid;

use crate::ConfigArg;

/// The states a job can be in.
const STATES: [&str; 5] = [
    "available",
    "running",
    "completed",
    "discarded",
    "cancelled",
];
/// A last error in the list is cut to this many characters.
const ERROR_WIDTH: usize = 60;

#[derive(Debug, Subcommand)]
pub enum JobsCommand {
    /// Jobs by queue and state, then the newest jobs (newest first).
    Ls {
        #[command(flatten)]
        config: ConfigArg,
        /// Only jobs in this state (available, running, completed,
        /// discarded, cancelled).
        #[arg(long)]
        state: Option<String>,
        /// Only this queue's jobs.
        #[arg(long)]
        queue: Option<String>,
        /// Only jobs of this kind (e.g. `jobs.heartbeat`).
        #[arg(long)]
        kind: Option<String>,
        /// How many jobs to list.
        #[arg(long, default_value_t = 30)]
        limit: i64,
    },
    /// One job: its arguments, attempts and each attempt's error. Exit 1 if
    /// there is no such job.
    Show {
        id: Uuid,
        #[command(flatten)]
        config: ConfigArg,
    },
    /// Run a job again now (any state but running), with at least one more
    /// attempt. Exit 1 if it is running or doesn't exist.
    Retry {
        id: Uuid,
        #[command(flatten)]
        config: ConfigArg,
    },
    /// Cancel a waiting or running job (a running attempt finishes but
    /// isn't retried). Exit 1 if it had finished or doesn't exist.
    Cancel {
        id: Uuid,
        #[command(flatten)]
        config: ConfigArg,
    },
    /// Give up a waiting or running job (state `discarded`). Exit 1 if it
    /// had finished or doesn't exist.
    Discard {
        id: Uuid,
        #[command(flatten)]
        config: ConfigArg,
    },
}

/// Runs `command`; whether it succeeded (the exit code).
///
/// # Errors
/// The configuration doesn't load, or Postgres fails.
pub fn run(command: JobsCommand) -> Result<bool> {
    let config = match &command {
        JobsCommand::Ls { config, .. }
        | JobsCommand::Show { config, .. }
        | JobsCommand::Retry { config, .. }
        | JobsCommand::Cancel { config, .. }
        | JobsCommand::Discard { config, .. } => kizuna_config::Config::load(&config.config)?,
    };
    crate::runtime()?.block_on(async {
        let pool = crate::database::request_pool(&config.postgres)?;
        let done = on(&pool, command).await;
        pool.close().await;
        done
    })
}

async fn on(pool: &PgPool, command: JobsCommand) -> Result<bool> {
    match command {
        JobsCommand::Ls {
            state,
            queue,
            kind,
            limit,
            ..
        } => {
            if let Some(s) = &state
                && !STATES.contains(&s.as_str())
            {
                bail!("no state {s:?}: one of {}", STATES.join(", "));
            }
            let counts = ops::counts(pool).await.map_err(anyhow::Error::msg)?;
            let filter = Filter { state, queue, kind };
            let jobs = ops::list(pool, &filter, limit.clamp(1, 1_000))
                .await
                .map_err(anyhow::Error::msg)?;
            print!("{}\n{}", counts_table(&counts), jobs_table(&jobs));
            Ok(true)
        }
        JobsCommand::Show { id, .. } => {
            let Some(job) = ops::show(pool, id).await.map_err(anyhow::Error::msg)? else {
                println!("no job {id}");
                return Ok(false);
            };
            print!("{}", detail(&job));
            Ok(true)
        }
        JobsCommand::Retry { id, .. } => act(pool, id, Act::Retry).await,
        JobsCommand::Cancel { id, .. } => act(pool, id, Act::Cancel).await,
        JobsCommand::Discard { id, .. } => act(pool, id, Act::Discard).await,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Retry,
    Cancel,
    Discard,
}

impl Act {
    fn action(self) -> &'static str {
        match self {
            Self::Retry => audit_contract::JOB_RETRIED,
            Self::Cancel => audit_contract::JOB_CANCELLED,
            Self::Discard => audit_contract::JOB_DISCARDED,
        }
    }

    fn done(self) -> &'static str {
        match self {
            Self::Retry => "queued to run again now",
            Self::Cancel => "cancelled",
            Self::Discard => "discarded",
        }
    }
}

/// Does `act` to job `id` and records it in the audit log, both in one
/// transaction.
async fn act(pool: &PgPool, id: Uuid, act: Act) -> Result<bool> {
    let mut tx = pool.begin().await?;
    let kind = match act {
        Act::Retry => ops::retry(&mut tx, id).await,
        Act::Cancel => ops::end(&mut tx, id, false).await,
        Act::Discard => ops::end(&mut tx, id, true).await,
    }
    .map_err(anyhow::Error::msg)?;
    let Some(kind) = kind else {
        drop(tx);
        let state = ops::show(pool, id)
            .await
            .map_err(anyhow::Error::msg)?
            .map(|d| d.summary.state);
        match state {
            Some(state) => println!("job {id} is {state}: nothing done"),
            None => println!("no job {id}"),
        }
        return Ok(false);
    };
    let details = serde_json::json!({ "kind": kind }).to_string();
    Audit::record(
        &mut tx,
        &NewEvent {
            occurred_at: None,
            actor: None,
            actor_kind: ActorKind::System,
            workspace: None,
            action: act.action(),
            target: Some(("job", id)),
            outcome: Outcome::Success,
            source: Source::Kizuna,
            external_id: None,
            count: 1,
            details: &details,
            ip: None,
            user_agent: None,
        },
    )
    .await
    .map_err(|e| anyhow::anyhow!("{e:?}"))
    .context("recording it in the audit log")?;
    tx.commit().await?;
    println!("job {id} ({kind}) {}", act.done());
    Ok(true)
}

/// Pads each column of `rows` to its widest cell, two spaces apart.
fn columns(rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = (0..rows.first().map_or(0, Vec::len))
        .map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0))
        .collect();
    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    out
}

/// Jobs by queue (rows) and state (columns).
fn counts_table(counts: &[(String, String, i64)]) -> String {
    let mut queues: Vec<&str> = counts.iter().map(|(q, _, _)| q.as_str()).collect();
    queues.dedup();
    if queues.is_empty() {
        return "no jobs\n".to_owned();
    }
    let mut rows = vec![
        std::iter::once("QUEUE")
            .chain(STATES)
            .map(|h| h.to_uppercase())
            .collect::<Vec<_>>(),
    ];
    for queue in queues {
        let mut row = vec![queue.to_owned()];
        for state in STATES {
            let n: i64 = counts
                .iter()
                .filter(|(q, s, _)| q == queue && s == state)
                .map(|(_, _, n)| n)
                .sum();
            row.push(n.to_string());
        }
        rows.push(row);
    }
    columns(&rows)
}

fn cut(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() > max || text.lines().nth(1).is_some() {
        format!("{}…", line.chars().take(max - 1).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// The listed jobs, one per line.
fn jobs_table(jobs: &[Summary]) -> String {
    if jobs.is_empty() {
        return "no jobs match\n".to_owned();
    }
    let mut rows = vec![
        [
            "ID",
            "QUEUE",
            "KIND",
            "STATE",
            "ATTEMPT",
            "DUE (UTC)",
            "CHANGED (UTC)",
            "LAST ERROR",
        ]
        .map(str::to_owned)
        .to_vec(),
    ];
    for j in jobs {
        rows.push(vec![
            j.id.to_string(),
            j.queue.clone(),
            j.kind.clone(),
            j.state.clone(),
            format!("{}/{}", j.attempt, j.max_attempts),
            j.run_at.clone(),
            j.at.clone(),
            j.last_error
                .as_deref()
                .map(|e| cut(e, ERROR_WIDTH))
                .unwrap_or_default(),
        ]);
    }
    columns(&rows)
}

/// One job in full, with its attempts' errors.
fn detail(d: &Detail) -> String {
    let s = &d.summary;
    let mut out = format!(
        "job        {}\nqueue      {}\nkind       {}\nstate      {}\nattempt    {} of {}\npriority   {}\nargs       {}\nunique key {}\nenqueued   {} UTC\ndue        {} UTC\nchanged    {} UTC\n",
        s.id,
        s.queue,
        s.kind,
        s.state,
        s.attempt,
        s.max_attempts,
        d.priority,
        d.args,
        d.unique_key.as_deref().unwrap_or("-"),
        d.inserted_at,
        s.run_at,
        s.at,
    );
    if let (Some(node), Some(until)) = (&d.locked_by, &d.locked_until) {
        out.push_str(&format!("running on {node} (lease until {until} UTC)\n"));
    }
    if d.errors.is_empty() {
        out.push_str("errors     none\n");
    } else {
        out.push_str("errors\n");
        for (attempt, at, error) in &d.errors {
            out.push_str(&format!("  attempt {attempt} at {at} UTC: {error}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(state: &str, error: Option<&str>) -> Summary {
        Summary {
            id: Uuid::nil(),
            queue: "default".into(),
            kind: "jobs.heartbeat".into(),
            state: state.into(),
            attempt: 1,
            max_attempts: 1,
            run_at: "2026-12-07 10:00:00".into(),
            at: "2026-12-07 10:00:01".into(),
            last_error: error.map(str::to_owned),
        }
    }

    #[test]
    fn counts_are_a_row_per_queue_and_a_column_per_state() {
        let counts = vec![
            ("default".to_owned(), "completed".to_owned(), 1_440),
            ("default".to_owned(), "running".to_owned(), 1),
            ("media".to_owned(), "discarded".to_owned(), 2),
        ];
        assert_eq!(
            counts_table(&counts),
            "QUEUE    AVAILABLE  RUNNING  COMPLETED  DISCARDED  CANCELLED\n\
             default  0          1        1440       0          0\n\
             media    0          0        0          2          0\n"
        );
        assert_eq!(counts_table(&[]), "no jobs\n");
    }

    #[test]
    fn jobs_list_one_per_line_with_their_last_error_cut() {
        let long = "x".repeat(100);
        let out = jobs_table(&[
            summary("completed", None),
            summary("available", Some(&long)),
            summary("discarded", Some("panicked: boom\nat line 2")),
        ]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("ID  "));
        assert!(lines[1].ends_with("2026-12-07 10:00:01"));
        assert!(lines[2].ends_with(&format!("{}…", "x".repeat(ERROR_WIDTH - 1))));
        assert!(lines[3].ends_with("panicked: boom…"));
        assert_eq!(jobs_table(&[]), "no jobs match\n");
    }

    #[test]
    fn a_job_shows_its_attempts_errors() {
        let mut d = Detail {
            summary: summary("available", Some("boom")),
            args: "{}".into(),
            priority: 0,
            unique_key: Some("jobs.heartbeat".into()),
            locked_by: None,
            locked_until: None,
            inserted_at: "2026-12-07 09:59:59".into(),
            errors: vec![(1, "2026-12-07 10:00:01".into(), "boom".into())],
        };
        let out = detail(&d);
        assert!(out.contains("attempt    1 of 1\n"));
        assert!(out.contains("unique key jobs.heartbeat\n"));
        assert!(out.ends_with("errors\n  attempt 1 at 2026-12-07 10:00:01 UTC: boom\n"));
        d.errors.clear();
        d.locked_by = Some("node-a:7".into());
        d.locked_until = Some("2026-12-07 10:00:31".into());
        let out = detail(&d);
        assert!(out.contains("running on node-a:7 (lease until 2026-12-07 10:00:31 UTC)\n"));
        assert!(out.ends_with("errors     none\n"));
    }

    #[test]
    fn every_action_is_an_operator_action_in_the_audit_contract() {
        for act in [Act::Retry, Act::Cancel, Act::Discard] {
            assert!(audit_contract::OPS_ACTIONS.contains(&act.action()));
        }
    }
}
