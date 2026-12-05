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
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::ledger;
use crate::population::Population;
use crate::report::{Budget, CpuUse, Memory, Report, Shape};
use crate::server::{self, Sampler, Source};
use crate::session::{self, Cmd, Plan, Ready, Target};
use crate::shared::Shared;
use crate::stats::Summary;

/// The send rate a session's bucket allows (the gateway's `messaging.send`
/// class: 5 a second), with some room.
const SESSION_RATE_LIMIT: f64 = 4.5;
/// How long the baseline is sampled before connecting.
const BASELINE: Duration = Duration::from_secs(3);
/// Commands queued per session before loadgen counts itself backlogged.
const QUEUE: usize = 64;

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

/// The channels in play and who listens to each.
struct Layout {
    /// Channel number → id.
    channels: Vec<Uuid>,
    /// Channel number → the sessions subscribed.
    subscribers: Vec<Vec<usize>>,
    /// Session → (channel number, id).
    per_session: Vec<Vec<(usize, Uuid)>>,
    workspaces: usize,
}

fn layout(p: &Population, connections: usize, per_workspace: usize) -> Layout {
    let mut l = Layout {
        channels: Vec::new(),
        subscribers: Vec::new(),
        per_session: vec![Vec::new(); connections],
        workspaces: 0,
    };
    for w in &p.workspaces {
        let members: Vec<usize> = (w.first..w.first + w.members)
            .filter(|&i| i < connections)
            .collect();
        if members.is_empty() {
            continue;
        }
        l.workspaces += 1;
        let take = w
            .channels
            .len()
            .min(per_workspace)
            .min(kizuna_contract_messaging::SUBSCRIBE_MAX);
        for &id in &w.channels[..take] {
            let n = l.channels.len();
            l.channels.push(id);
            l.subscribers.push(members.clone());
            for &s in &members {
                l.per_session[s].push((n, id));
            }
        }
    }
    l
}

/// The `ws://` URL and `host:port` of a plain-HTTP server.
fn target(server: &str) -> Result<Target> {
    let Some(rest) = server.trim_end_matches('/').strip_prefix("http://") else {
        bail!(
            "--server must be http://host:port (a local server, no TLS: ADR 037 measures plain WebSocket)"
        );
    };
    Ok(Target {
        url: format!("ws://{rest}{}", kizuna_contract_envelope::WS_PATH),
        addr: rest.to_owned(),
    })
}

/// The busiest session's send rate.
#[allow(clippy::cast_precision_loss)] // small counts
fn busiest_sender(l: &Layout, rate: f64) -> f64 {
    let per_channel = rate / l.channels.len().max(1) as f64;
    let mut each = vec![0.0; l.per_session.len()];
    for subs in &l.subscribers {
        for &s in subs {
            each[s] += per_channel / subs.len() as f64;
        }
    }
    each.into_iter().fold(0.0, f64::max)
}

#[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // one run, in order
pub async fn run(o: Options) -> Result<Report> {
    let population = Population::read(&o.population)?;
    if o.connections == 0 || o.connections > population.people.len() {
        bail!(
            "--connections must be 1 to {} (the people seeded in {})",
            population.people.len(),
            o.population.display()
        );
    }
    if o.rate.is_nan() || o.rate <= 0.0 {
        bail!("--rate must be above 0");
    }
    let target = target(&o.server)?;
    let l = layout(&population, o.connections, o.channels_per_workspace.max(1));
    if o.one_channel && (l.channels.len() != 1 || l.subscribers[0].len() != o.connections) {
        bail!(
            "the first {} people aren't in one workspace: seed with --workspace-size {} or more",
            o.connections,
            o.connections
        );
    }
    let busiest = busiest_sender(&l, o.rate);
    if busiest > SESSION_RATE_LIMIT {
        bail!(
            "at --rate {} one session would send {busiest:.1} messages a second, past the gateway's 5/s per session: lower --rate or add connections",
            o.rate
        );
    }
    let messages = (o.rate * o.duration.as_secs_f64()).ceil() as usize;
    let shared = Arc::new(Shared::new(format!("{:08x}", fastrand::u32(..)), messages));
    let sampler = o.sampling.clone().map(|s| Sampler::start(s, shared.start));

    // 1. Baseline.
    println!(
        "loadgen: {} sessions → {}, {} channels; baseline {BASELINE:?}",
        o.connections,
        target.url,
        l.channels.len()
    );
    tokio::time::sleep(BASELINE).await;
    let t_connect = shared.start.elapsed();

    // 2. Connect, at the ramp.
    let (ready_tx, mut ready_rx) = mpsc::unbounded_channel();
    let (stop_tx, stop_rx) = watch::channel(false);
    let mut senders = Vec::with_capacity(o.connections);
    let mut tasks = Vec::with_capacity(o.connections);
    let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / f64::from(o.ramp.max(1))));
    for (index, person) in population.people.iter().take(o.connections).enumerate() {
        tick.tick().await;
        let (tx, rx) = mpsc::channel::<Cmd>(QUEUE);
        senders.push(tx);
        let plan = Plan {
            index,
            token: person.token.clone(),
            channels: l.per_session[index].clone(),
        };
        tasks.push(tokio::spawn(session::run(
            plan,
            target.clone(),
            shared.clone(),
            o.subscribe_for,
            ready_tx.clone(),
            rx,
            stop_rx.clone(),
        )));
    }
    drop(ready_tx);
    let mut ready = vec![false; o.connections];
    let mut failures = Vec::new();
    while let Some(r) = ready_rx.recv().await {
        match r {
            Ready::Subscribed { index } => ready[index] = true,
            Ready::Failed { index, why } => failures.push((index, why)),
        }
        if ready.iter().filter(|r| **r).count() + failures.len() == o.connections {
            break;
        }
    }
    let t_ready = shared.start.elapsed();
    let subscribed = ready.iter().filter(|r| **r).count();
    println!(
        "  {subscribed} of {} subscribed in {:.1?}",
        o.connections,
        t_ready - t_connect
    );
    for (index, why) in failures.iter().take(5) {
        eprintln!("  session {index}: {why}");
    }
    if subscribed == 0 {
        bail!("no session could subscribe");
    }

    // 3. Idle: what the connections cost.
    tokio::time::sleep(o.settle).await;
    let t_send = shared.start.elapsed();

    // 4. Send. Only to sessions that subscribed.
    let subscribers: Vec<Vec<usize>> = l
        .subscribers
        .iter()
        .map(|subs| subs.iter().copied().filter(|&s| ready[s]).collect())
        .collect();
    let live: Vec<usize> = (0..l.channels.len())
        .filter(|&c| !subscribers[c].is_empty())
        .collect();
    println!(
        "  sending {messages} messages at {}/s for {:?}",
        o.rate, o.duration
    );
    let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / o.rate));
    let mut turn = vec![0_usize; l.channels.len()];
    for n in 0..messages {
        tick.tick().await;
        let channel = live[n % live.len()];
        let subs = &subscribers[channel];
        let sender = subs[turn[channel] % subs.len()];
        turn[channel] += 1;
        let cmd = Cmd::Send {
            message: n as u64,
            channel,
            subscribers: u32::try_from(subs.len()).unwrap_or(u32::MAX),
        };
        let counter = if senders[sender].try_send(cmd).is_ok() {
            &shared.counters.queued
        } else {
            &shared.counters.backlogged
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
    let t_sent = shared.start.elapsed();
    drop(senders);

    // 5. Drain.
    let drain_until = Instant::now() + o.drain;
    while !shared.settled() && Instant::now() < drain_until {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let t_end = shared.start.elapsed();
    let _ = stop_tx.send(true);
    let mut acknowledged = Vec::new();
    let mut streams = Vec::new();
    let mut unanswered = 0;
    for task in tasks {
        let outcome = task.await.context("a session task panicked")?;
        acknowledged.extend(outcome.acknowledged);
        streams.extend(outcome.receipts);
        unanswered += outcome.unanswered;
    }

    // 6. Verdict.
    let samples = sampler.map(|s| s.samples()).unwrap_or_default();
    let baseline_rss = server::median_rss(&samples, Duration::ZERO, t_connect);
    let connected_rss = server::median_rss(&samples, t_ready + Duration::from_secs(1), t_send);
    let counts = shared.counts();
    let mut report = Report {
        shape: Shape {
            server: o.server.clone(),
            connections: o.connections,
            workspaces: l.workspaces,
            channels: l.channels.len(),
            subscribers_per_channel: subscribers.iter().map(Vec::len).sum::<usize>() as f64
                / subscribers.len().max(1) as f64,
            target_rate: o.rate,
            achieved_rate: counts.sent as f64 / (t_sent - t_send).as_secs_f64().max(1e-9),
            send_seconds: (t_sent - t_send).as_secs_f64(),
            connect_seconds: (t_ready - t_connect).as_secs_f64(),
        },
        delivery: Summary::of(&shared.delivery.merged()),
        fanout: Summary::of(&shared.fanout.merged()),
        ack: Summary::of(&shared.ack.merged()),
        verdict: ledger::verify(&acknowledged, &streams),
        counts,
        unanswered,
        memory: Memory {
            baseline_rss,
            connected_rss,
            per_connection: baseline_rss
                .zip(connected_rss)
                .map(|(b, c)| c.saturating_sub(b) / subscribed as u64),
            peak_rss: server::peak_rss(&samples, Duration::ZERO, t_end),
        },
        cpu: CpuUse {
            idle: server::cpu(&samples, t_ready + Duration::from_secs(1), t_send),
            sending: server::cpu(&samples, t_send, t_sent),
        },
        budget: o.budget,
        failures: Vec::new(),
        passed: false,
    };
    report.judge();
    if let Some(path) = &o.json {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(&report)?)
            .with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::population::{Person, VERSION, Workspace};

    fn population(sizes: &[usize], channels: usize) -> Population {
        let mut first = 0;
        let workspaces = sizes
            .iter()
            .map(|&members| {
                let w = Workspace {
                    id: Uuid::now_v7(),
                    channels: (0..channels).map(|_| Uuid::now_v7()).collect(),
                    first,
                    members,
                };
                first += members;
                w
            })
            .collect();
        Population {
            version: VERSION,
            tag: "t".into(),
            people: (0..first)
                .map(|_| Person {
                    principal: Uuid::now_v7(),
                    token: String::new(),
                })
                .collect(),
            workspaces,
        }
    }

    #[test]
    fn sessions_hear_their_workspace_channels_only() {
        let p = population(&[3, 3, 3], 2);
        let l = layout(&p, 5, 1);
        assert_eq!(l.workspaces, 2, "the third workspace has nobody connected");
        assert_eq!(
            l.channels,
            [p.workspaces[0].channels[0], p.workspaces[1].channels[0]]
        );
        assert_eq!(l.subscribers, [vec![0, 1, 2], vec![3, 4]]);
        assert_eq!(l.per_session[4], [(1, p.workspaces[1].channels[0])]);
        let l = layout(&p, 9, 5);
        assert_eq!(l.channels.len(), 6);
        assert_eq!(l.per_session[0].len(), 2);
    }

    #[test]
    fn the_busiest_sender_bounds_the_rate() {
        let p = population(&[2], 1);
        let l = layout(&p, 2, 1);
        assert!((busiest_sender(&l, 4.0) - 2.0).abs() < 1e-9);
        let p = population(&[50; 100], 2);
        let l = layout(&p, 5_000, 2);
        assert!((busiest_sender(&l, 200.0) - 0.04).abs() < 1e-9);
    }

    #[test]
    fn only_plain_http_servers() {
        let t = target("http://127.0.0.1:7400/").unwrap();
        assert_eq!(t.url, "ws://127.0.0.1:7400/ws");
        assert_eq!(t.addr, "127.0.0.1:7400");
        assert!(target("https://kizuna-dev.bitbound.app").is_err());
    }
}
