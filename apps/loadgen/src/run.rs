//! `loadgen run`: drives a running `kizuna` with a seeded population.
//!
//! 1. **Baseline**: the server's memory before anything connects.
//! 2. **Connect**: `--connections` sessions, `--ramp` a second; each says
//!    hello with its person's token and subscribes to its workspace's
//!    channels (the first `--channels-per-workspace`).
//! 3. **Idle** (`--settle`): every connection open, heartbeats only; the
//!    memory now, less the baseline, per connection, is what a connection
//!    costs (ADR 037).
//! 4. **Send** (`--duration` at `--rate` messages a second in all): the
//!    channels take turns, and in each its subscribers take turns sending,
//!    so every session sends about `rate / connections` a second.
//! 5. **Drain** (up to `--drain`): until every subscriber heard every
//!    message and every send has its reply.
//! 6. **Verdict**: latency percentiles, the ledger ([`crate::ledger`]),
//!    the server's memory and CPU, judged against the budget.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};

use crate::phases::{self, Ask};
use crate::report::{Budget, Report};
use crate::server::Source;
use crate::session;

/// What to run.
#[derive(Debug, Clone)]
pub struct Options {
    /// `http://host:port`.
    pub server: String,
    pub population: PathBuf,
    pub connections: usize,
    /// Messages a second, in all.
    pub rate: f64,
    pub duration: Duration,
    /// New connections a second.
    pub ramp: u32,
    /// Use only the first this many channels of each workspace.
    pub channels_per_workspace: usize,
    pub settle: Duration,
    pub drain: Duration,
    /// How long a session keeps asking to subscribe while refused.
    pub subscribe_for: Duration,
    /// Where the server's memory and CPU come from (`None`: not measured).
    pub sampling: Option<Source>,
    pub json: Option<PathBuf>,
    pub budget: Budget,
    /// Refuse unless every session shares one channel (`two-clients`).
    pub one_channel: bool,
}

pub async fn run(o: Options) -> Result<Report> {
    let stage = phases::stage(&Ask {
        server: &o.server,
        population: &o.population,
        connections: o.connections,
        rate: o.rate,
        duration: o.duration,
        channels_per_workspace: o.channels_per_workspace,
        one_channel: o.one_channel,
        sampling: o.sampling.clone(),
    })?;

    // 1–2. Baseline; connect, at the ramp.
    let (target, shared, subscribe_for) = (
        stage.target.clone(),
        Arc::clone(&stage.shared),
        o.subscribe_for,
    );
    let mut connected = phases::connect(&stage, o.ramp, &mut |plan, ready, rx, stop| {
        tokio::spawn(session::run(
            plan,
            target.clone(),
            shared.clone(),
            subscribe_for,
            ready,
            rx,
            stop,
        ))
    })
    .await?;

    // 3. Idle: what the connections cost.
    tokio::time::sleep(o.settle).await;

    // 4. Send. Only to sessions that subscribed.
    let senders = std::mem::take(&mut connected.senders);
    let paced = phases::pace(&stage, &connected.ready, senders).await;

    // 5. Drain.
    let drain_until = Instant::now() + o.drain;
    while !stage.shared.settled() && Instant::now() < drain_until {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let t_end = stage.shared.start.elapsed();
    let _ = connected.stop.send(true);
    let mut outcomes = Vec::with_capacity(connected.tasks.len());
    for task in std::mem::take(&mut connected.tasks) {
        outcomes.push(task.await.context("a session task panicked")?);
    }

    // 6. Verdict.
    let merged = phases::merge(outcomes);
    let mut report = Report {
        found: phases::findings(&stage, &connected, &paced, t_end, &merged),
        budget: o.budget,
        failures: Vec::new(),
        passed: false,
    };
    report.judge();
    phases::write_json(o.json.as_ref(), &report)?;
    Ok(report)
}
