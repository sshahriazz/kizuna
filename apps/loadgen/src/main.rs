//! `loadgen`: the load test of slice 6.1 (docs/02 §12.1; `just loadgen`).
//!
//! ```text
//! loadgen prepare-db --database-url postgres://localhost:5432/kizuna_loadgen
//! kizuna migrate                      # with [postgres] url pointing there
//! kizuna serve                        # its authz relay takes the seed to SpiceDB
//! loadgen seed --database-url … --people 5000 --workspace-size 50
//! loadgen run --connections 5000 --rate 200 --duration 60 --json target/loadgen/report.json
//! loadgen two-clients                 # the human check: two sessions, one channel
//! loadgen soak --connections 20 --rate 5 --duration 60 --settle 10 --json target/loadgen/soak.json
//! ```
//!
//! `soak` is `run` with sessions that come back after a fault (slice 2.6's
//! chaos scenarios, [`soak`]) and a gate of its own: nothing lost,
//! duplicated or out of order, no error but lost connections, and every
//! session connected again at the end.
//!
//! Seeding writes only to a database on this machine unless told
//! `--i-know-this-is-a-test-database` ([`safety`]). `run`, `two-clients`
//! and `soak` exit 1 when the run fails its gate ([`report`]) and 2 when
//! it can't run at all.

mod backoff;
mod layout;
mod ledger;
mod live;
mod phases;
mod population;
mod report;
mod resumption;
mod run;
mod safety;
mod seed;
mod server;
mod session;
mod shared;
mod soak;
mod stats;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

/// Where `seed` writes the population and `run` reads it.
const POPULATION: &str = "target/loadgen/population.json";

#[derive(Debug, Parser)]
#[command(
    name = "loadgen",
    about = "Load test for the Kizuna server: seed a test population, drive WebSocket sessions, check the budget"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Drop and recreate the (local) database the URL names, empty; then run
    /// `kizuna migrate` on it.
    PrepareDb(DbArgs),
    /// Seed people with sessions, team workspaces and their members into a
    /// migrated (local) database, through the modules' stores.
    Seed(SeedArgs),
    /// Connect, subscribe, send at a rate, and judge latency, ordering,
    /// loss and the server's memory and CPU.
    Run(RunArgs),
    /// The human check: two sessions in one channel (the first two people
    /// of the population, so seed with --workspace-size of 2 or more).
    TwoClients(TwoArgs),
    /// As `run`, with sessions that survive faults: each comes back when
    /// its connection goes (reconnect, subscribe, catch up from history,
    /// resend under the same keys). Passes when nothing was lost,
    /// duplicated or out of order, nothing failed but connections, and
    /// every session is connected at the end.
    Soak(SoakArgs),
}

#[derive(Debug, Args)]
struct DbArgs {
    /// A Postgres on this machine (CI's counts: it runs on the runner).
    #[arg(long, env = "LOADGEN_DATABASE_URL")]
    database_url: String,
    /// Allow a database that isn't on this machine. Only ever a throwaway
    /// test database: this writes test people and workspaces into it.
    #[arg(long)]
    i_know_this_is_a_test_database: bool,
}

#[derive(Debug, Args)]
struct SeedArgs {
    #[command(flatten)]
    db: DbArgs,
    /// People, each with a session.
    #[arg(long, default_value_t = 5_000)]
    people: usize,
    /// People per workspace (the first owns it, the rest join by invite).
    #[arg(long, default_value_t = 50)]
    workspace_size: usize,
    /// Channels per workspace beyond the team template's #general and #random.
    #[arg(long, default_value_t = 0)]
    extra_channels: usize,
    /// Transactions at once.
    #[arg(long, default_value_t = 8)]
    concurrency: usize,
    /// As the server's `[directory] data_region`.
    #[arg(long, default_value = "main")]
    data_region: String,
    /// Where the population goes (session tokens: keep it out of the repo).
    #[arg(long, default_value = POPULATION)]
    out: PathBuf,
}

/// Where the server and the population are, and what to measure.
#[derive(Debug, Args)]
struct Reach {
    /// The server, plain HTTP (`ws://…/ws` is derived).
    #[arg(long, default_value = "http://127.0.0.1:7450")]
    server: String,
    #[arg(long, default_value = POPULATION)]
    population: PathBuf,
    /// Seconds a session keeps asking to subscribe while its channels are
    /// refused (a fresh seed waits for the server's authz relay).
    #[arg(long, default_value_t = 120)]
    subscribe_for: u64,
    /// Read the server's memory and CPU from this process id (Linux
    /// `/proc`, macOS) instead of its `/diagz`.
    #[arg(long)]
    server_pid: Option<u32>,
    /// Don't sample the server's memory and CPU.
    #[arg(long)]
    no_sampling: bool,
    /// Also write the report as JSON here.
    #[arg(long)]
    json: Option<PathBuf>,
}

impl Reach {
    fn sampling(&self) -> Option<server::Source> {
        if self.no_sampling {
            None
        } else if let Some(pid) = self.server_pid {
            Some(server::Source::Pid(pid))
        } else {
            Some(server::Source::Diagz(self.server.clone()))
        }
    }
}

#[derive(Debug, Args)]
struct Common {
    #[command(flatten)]
    reach: Reach,
    /// Seconds to wait, after sending, for the last deliveries and replies.
    #[arg(long, default_value_t = 15)]
    drain: u64,
    /// The budget: delivery p99 must be under this.
    #[arg(long, default_value_t = 100.0)]
    max_p99_ms: f64,
    /// The budget: refused sends, failed or dropped connections allowed.
    #[arg(long, default_value_t = 0)]
    max_errors: u64,
}

#[derive(Debug, Args)]
struct RunArgs {
    #[command(flatten)]
    common: Common,
    /// Sessions (the first N people of the population).
    #[arg(long, default_value_t = 5_000)]
    connections: usize,
    /// Messages a second, across all channels.
    #[arg(long, default_value_t = 200.0)]
    rate: f64,
    /// Seconds of sending.
    #[arg(long, default_value_t = 60)]
    duration: u64,
    /// New connections a second.
    #[arg(long, default_value_t = 500)]
    ramp: u32,
    /// Channels of each workspace used (from #general).
    #[arg(long, default_value_t = 2)]
    channels_per_workspace: usize,
    /// Seconds idle with every connection open, before sending (the
    /// memory per connection is measured then).
    #[arg(long, default_value_t = 10)]
    settle: u64,
}

#[derive(Debug, Args)]
struct SoakArgs {
    #[command(flatten)]
    reach: Reach,
    /// Sessions (the first N people of the population).
    #[arg(long, default_value_t = 5_000)]
    connections: usize,
    /// Messages a second, across all channels.
    #[arg(long, default_value_t = 200.0)]
    rate: f64,
    /// Seconds of sending.
    #[arg(long, default_value_t = 60)]
    duration: u64,
    /// New connections a second.
    #[arg(long, default_value_t = 500)]
    ramp: u32,
    /// Channels of each workspace used (from #general).
    #[arg(long, default_value_t = 2)]
    channels_per_workspace: usize,
    /// Seconds of grace after sending, for late catch-up: until every
    /// message is heard and answered and every session is back.
    #[arg(long, default_value_t = 10)]
    settle: u64,
}

#[derive(Debug, Args)]
struct TwoArgs {
    #[command(flatten)]
    common: Common,
    /// Messages a second, the two sessions taking turns.
    #[arg(long, default_value_t = 4.0)]
    rate: f64,
    /// Seconds of sending.
    #[arg(long, default_value_t = 30)]
    duration: u64,
}

impl Common {
    fn options(self, run: run::Options) -> run::Options {
        let sampling = self.reach.sampling();
        run::Options {
            server: self.reach.server,
            population: self.reach.population,
            subscribe_for: Duration::from_secs(self.reach.subscribe_for),
            drain: Duration::from_secs(self.drain),
            sampling,
            json: self.reach.json,
            budget: report::Budget {
                max_p99_ms: self.max_p99_ms,
                max_errors: self.max_errors,
            },
            ..run
        }
    }
}

/// Defaults the common arguments replace.
fn base(connections: usize, rate: f64, duration: u64) -> run::Options {
    run::Options {
        server: String::new(),
        population: PathBuf::new(),
        connections,
        rate,
        duration: Duration::from_secs(duration),
        ramp: 500,
        channels_per_workspace: 1,
        settle: Duration::from_secs(3),
        drain: Duration::ZERO,
        subscribe_for: Duration::ZERO,
        sampling: None,
        json: None,
        budget: report::Budget {
            max_p99_ms: 100.0,
            max_errors: 0,
        },
        one_channel: false,
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("loadgen: starting the runtime: {e}");
            return ExitCode::from(2);
        }
    };
    let outcome: Result<bool> = runtime.block_on(async move {
        match cli.command {
            Command::PrepareDb(a) => {
                seed::prepare_db(&a.database_url, a.i_know_this_is_a_test_database).await?;
                Ok(true)
            }
            Command::Seed(a) => {
                let plan = seed::Plan {
                    people: a.people,
                    workspace_size: a.workspace_size,
                    extra_channels: a.extra_channels,
                    concurrency: a.concurrency,
                    data_region: a.data_region,
                };
                seed::seed(
                    &a.db.database_url,
                    a.db.i_know_this_is_a_test_database,
                    &plan,
                    &a.out,
                )
                .await?;
                Ok(true)
            }
            Command::Run(a) => {
                let options = a.common.options(run::Options {
                    ramp: a.ramp,
                    channels_per_workspace: a.channels_per_workspace,
                    settle: Duration::from_secs(a.settle),
                    ..base(a.connections, a.rate, a.duration)
                });
                judged(run::run(options).await?)
            }
            Command::TwoClients(a) => {
                let options = a.common.options(run::Options {
                    one_channel: true,
                    ..base(2, a.rate, a.duration)
                });
                judged(run::run(options).await?)
            }
            Command::Soak(a) => {
                let options = soak::Options {
                    sampling: a.reach.sampling(),
                    server: a.reach.server,
                    population: a.reach.population,
                    connections: a.connections,
                    rate: a.rate,
                    duration: Duration::from_secs(a.duration),
                    ramp: a.ramp,
                    channels_per_workspace: a.channels_per_workspace,
                    subscribe_for: Duration::from_secs(a.reach.subscribe_for),
                    settle: Duration::from_secs(a.settle),
                    json: a.reach.json,
                };
                let report = soak::soak(options).await?;
                print!("{}", report.summary());
                Ok(report.passed)
            }
        }
    });
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("loadgen: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Prints the summary; whether the run kept its budget.
#[allow(clippy::unnecessary_wraps)] // the arms of `main` share a type
fn judged(report: report::Report) -> Result<bool> {
    print!("{}", report.summary());
    Ok(report.passed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory as _;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
