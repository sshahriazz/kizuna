//! `loadgen soak`: `run`'s population, pacing and ledger, with sessions
//! that survive faults (slice 2.6's chaos scenarios: a network cut, a
//! session dropped without a close frame, Postgres or SpiceDB restarting,
//! a killed server task) and still prove that nothing was lost, duplicated
//! or delivered out of order.
//!
//! 1. **Baseline and connect**, as `run` ([`crate::phases`]); each session
//!    also notes where its channels stand.
//! 2. **Idle** a moment ([`IDLE`]).
//! 3. **Send** (`--duration` at `--rate`). A session that loses its
//!    connection comes back ([`session`]): reconnect, subscribe, catch up
//!    from history, resend unanswered sends under their keys. Sends
//!    refused with a retryable error go again under their key too.
//! 4. **Settle** (up to `--settle`): until every message is heard and
//!    answered and every session is connected again.
//! 5. **Verdict** ([`report`]).

mod catch_up;
pub mod report;
mod session;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};

use crate::phases::{self, Ask};
use crate::server::Source;
use report::{Recovery, SoakReport};
use session::Ctx;

/// Every connection open, nothing sent yet: a moment for the server's
/// idle memory and CPU to show.
const IDLE: Duration = Duration::from_secs(3);

/// What to soak.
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
    /// How long a session keeps asking to subscribe while refused.
    pub subscribe_for: Duration,
    /// The grace after sending for late catch-up and stragglers.
    pub settle: Duration,
    /// Where the server's memory and CPU come from (`None`: not measured).
    pub sampling: Option<Source>,
    pub json: Option<PathBuf>,
}

pub async fn soak(o: Options) -> Result<SoakReport> {
    let stage = phases::stage(&Ask {
        server: &o.server,
        population: &o.population,
        connections: o.connections,
        rate: o.rate,
        duration: o.duration,
        channels_per_workspace: o.channels_per_workspace,
        one_channel: false,
        sampling: o.sampling.clone(),
    })?;
    let ctx = Ctx {
        target: stage.target.clone(),
        shared: Arc::clone(&stage.shared),
        subscribe_for: o.subscribe_for,
        away: Arc::new(AtomicUsize::new(0)),
    };
    let away = Arc::clone(&ctx.away);

    // 1. Baseline; connect.
    let mut connected = phases::connect(&stage, o.ramp, &mut |plan, ready, rx, stop| {
        tokio::spawn(session::run(plan, ctx.clone(), ready, rx, stop))
    })
    .await?;

    // 2. Idle.
    tokio::time::sleep(IDLE).await;

    // 3. Send.
    let senders = std::mem::take(&mut connected.senders);
    let paced = phases::pace(&stage, &connected.ready, senders).await;

    // 4. Settle.
    let until = Instant::now() + o.settle;
    while !(stage.shared.settled() && away.load(Ordering::Relaxed) == 0) && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let t_end = stage.shared.start.elapsed();
    let _ = connected.stop.send(true);
    let mut outcomes = Vec::with_capacity(connected.tasks.len());
    let mut stats = Vec::with_capacity(connected.tasks.len());
    for task in std::mem::take(&mut connected.tasks) {
        let soaked = task.await.context("a session task panicked")?;
        outcomes.push(soaked.outcome);
        stats.push(soaked.stats);
    }

    // 5. Verdict.
    let merged = phases::merge(outcomes);
    let mut report = SoakReport {
        found: phases::findings(&stage, &connected, &paced, t_end, &merged),
        recovery: Recovery::of(&stats),
        settle_seconds: o.settle.as_secs_f64(),
        failures: Vec::new(),
        passed: false,
    };
    report.judge();
    phases::write_json(o.json.as_ref(), &report)?;
    Ok(report)
}
