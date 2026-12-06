//! The phases `run` and `soak` share, in order: [`stage`] (check the ask,
//! lay out the channels, start sampling), [`connect`] (the baseline, then
//! sessions at the ramp until each is subscribed or failed), [`pace`]
//! (send at the rate, channels taking turns), and at the end [`merge`]
//! what the sessions saw and [`findings`] from it all.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Serialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::layout::{Layout, busiest_sender, layout, target};
use crate::ledger::{self, Entry, Receipts};
use crate::population::{Person, Population};
use crate::report::{CpuUse, Findings, Memory, Shape};
use crate::server::{self, Sampler, Source};
use crate::session::{Cmd, Outcome, Plan, Ready, Target};
use crate::shared::Shared;
use crate::stats::Summary;

/// The send rate a session's bucket allows (the gateway's `messaging.send`
/// class: 5 a second), with some room.
const SESSION_RATE_LIMIT: f64 = 4.5;
/// How long the baseline is sampled before connecting.
const BASELINE: Duration = Duration::from_secs(3);
/// Commands queued per session before loadgen counts itself backlogged.
const QUEUE: usize = 64;

/// What a run asks for, as far as the shared phases go.
pub struct Ask<'a> {
    /// `http://host:port`.
    pub server: &'a str,
    pub population: &'a Path,
    pub connections: usize,
    /// Messages a second, in all.
    pub rate: f64,
    pub duration: Duration,
    /// Use only the first this many channels of each workspace.
    pub channels_per_workspace: usize,
    /// Refuse unless every session shares one channel (`two-clients`).
    pub one_channel: bool,
    pub sampling: Option<Source>,
}

/// A run ready to connect.
pub struct Stage {
    /// As asked (`http://host:port`).
    pub server: String,
    pub rate: f64,
    pub duration: Duration,
    pub target: Target,
    pub layout: Layout,
    /// The people who connect, in order.
    pub people: Vec<Person>,
    pub shared: Arc<Shared>,
    /// Messages to send.
    pub messages: usize,
    pub sampler: Option<Sampler>,
}

/// Checks `ask` against the population and lays the run out.
///
/// # Errors
/// No population, or an ask it can't serve.
#[allow(clippy::cast_precision_loss, clippy::cast_sign_loss)] // small counts
pub fn stage(ask: &Ask<'_>) -> Result<Stage> {
    let population = Population::read(ask.population)?;
    if ask.connections == 0 || ask.connections > population.people.len() {
        bail!(
            "--connections must be 1 to {} (the people seeded in {})",
            population.people.len(),
            ask.population.display()
        );
    }
    if ask.rate.is_nan() || ask.rate <= 0.0 {
        bail!("--rate must be above 0");
    }
    let target = target(ask.server)?;
    let l = layout(
        &population,
        ask.connections,
        ask.channels_per_workspace.max(1),
    );
    if ask.one_channel && (l.channels.len() != 1 || l.subscribers[0].len() != ask.connections) {
        bail!(
            "the first {} people aren't in one workspace: seed with --workspace-size {} or more",
            ask.connections,
            ask.connections
        );
    }
    let busiest = busiest_sender(&l, ask.rate);
    if busiest > SESSION_RATE_LIMIT {
        bail!(
            "at --rate {} one session would send {busiest:.1} messages a second, past the gateway's 5/s per session: lower --rate or add connections",
            ask.rate
        );
    }
    let messages = (ask.rate * ask.duration.as_secs_f64()).ceil() as usize;
    let shared = Arc::new(Shared::new(format!("{:08x}", fastrand::u32(..)), messages));
    let sampler = ask
        .sampling
        .clone()
        .map(|s| Sampler::start(s, shared.start));
    let mut people = population.people;
    people.truncate(ask.connections);
    Ok(Stage {
        server: ask.server.to_owned(),
        rate: ask.rate,
        duration: ask.duration,
        target,
        layout: l,
        people,
        shared,
        messages,
        sampler,
    })
}

/// Sessions running, and which of them subscribed.
pub struct Connected<T> {
    pub senders: Vec<mpsc::Sender<Cmd>>,
    pub tasks: Vec<JoinHandle<T>>,
    pub ready: Vec<bool>,
    pub subscribed: usize,
    pub stop: watch::Sender<bool>,
    /// Since the start: connecting began, and every session was ready.
    pub t_connect: Duration,
    pub t_ready: Duration,
}

/// A session task: given its plan, where to say it's ready, its commands
/// and the stop signal.
pub type Spawn<'a, T> = dyn FnMut(
        Plan,
        mpsc::UnboundedSender<Ready>,
        mpsc::Receiver<Cmd>,
        watch::Receiver<bool>,
    ) -> JoinHandle<T>
    + 'a;

/// Samples the baseline, then starts a session per person, `ramp` a
/// second, and waits until each subscribed or failed.
///
/// # Errors
/// No session could subscribe.
pub async fn connect<T>(s: &Stage, ramp: u32, spawn: &mut Spawn<'_, T>) -> Result<Connected<T>> {
    let connections = s.people.len();
    println!(
        "loadgen: {connections} sessions → {}, {} channels; baseline {BASELINE:?}",
        s.target.url,
        s.layout.channels.len()
    );
    tokio::time::sleep(BASELINE).await;
    let t_connect = s.shared.start.elapsed();
    let (ready_tx, mut ready_rx) = mpsc::unbounded_channel();
    let (stop, stop_rx) = watch::channel(false);
    let mut senders = Vec::with_capacity(connections);
    let mut tasks = Vec::with_capacity(connections);
    let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / f64::from(ramp.max(1))));
    for (index, person) in s.people.iter().enumerate() {
        tick.tick().await;
        let (tx, rx) = mpsc::channel::<Cmd>(QUEUE);
        senders.push(tx);
        let plan = Plan {
            index,
            principal: person.principal,
            token: person.token.clone(),
            channels: s.layout.per_session[index].clone(),
        };
        tasks.push(spawn(plan, ready_tx.clone(), rx, stop_rx.clone()));
    }
    drop(ready_tx);
    let mut ready = vec![false; connections];
    let mut failures = Vec::new();
    while let Some(r) = ready_rx.recv().await {
        match r {
            Ready::Subscribed { index } => ready[index] = true,
            Ready::Failed { index, why } => failures.push((index, why)),
        }
        if ready.iter().filter(|r| **r).count() + failures.len() == connections {
            break;
        }
    }
    let t_ready = s.shared.start.elapsed();
    let subscribed = ready.iter().filter(|r| **r).count();
    println!(
        "  {subscribed} of {connections} subscribed in {:.1?}",
        t_ready - t_connect
    );
    for (index, why) in failures.iter().take(5) {
        eprintln!("  session {index}: {why}");
    }
    if subscribed == 0 {
        bail!("no session could subscribe");
    }
    Ok(Connected {
        senders,
        tasks,
        ready,
        subscribed,
        stop,
        t_connect,
        t_ready,
    })
}

/// What [`pace`] did.
pub struct Paced {
    /// Channel number → the sessions that subscribed to it.
    pub subscribers: Vec<Vec<usize>>,
    /// Since the start: sending began and ended.
    pub t_send: Duration,
    pub t_sent: Duration,
}

/// Sends every message at `rate`: the channels take turns, and in each
/// its subscribers take turns sending. Only sessions that subscribed send
/// or count as listeners. Drops the senders at the end.
#[allow(clippy::cast_precision_loss)] // small counts
pub async fn pace(s: &Stage, ready: &[bool], senders: Vec<mpsc::Sender<Cmd>>) -> Paced {
    let t_send = s.shared.start.elapsed();
    let subscribers: Vec<Vec<usize>> = s
        .layout
        .subscribers
        .iter()
        .map(|subs| subs.iter().copied().filter(|&i| ready[i]).collect())
        .collect();
    let live: Vec<usize> = (0..s.layout.channels.len())
        .filter(|&c| !subscribers[c].is_empty())
        .collect();
    println!(
        "  sending {} messages at {}/s for {:?}",
        s.messages, s.rate, s.duration
    );
    let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / s.rate));
    let mut turn = vec![0_usize; s.layout.channels.len()];
    for n in 0..s.messages {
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
            &s.shared.counters.queued
        } else {
            &s.shared.counters.backlogged
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
    let t_sent = s.shared.start.elapsed();
    drop(senders);
    Paced {
        subscribers,
        t_send,
        t_sent,
    }
}

/// What every session saw, together.
#[derive(Default)]
pub struct Merged {
    pub acknowledged: Vec<(usize, Entry)>,
    pub streams: Vec<Receipts>,
    pub unanswered: u64,
}

#[must_use]
pub fn merge(outcomes: impl IntoIterator<Item = Outcome>) -> Merged {
    let mut m = Merged::default();
    for o in outcomes {
        m.acknowledged.extend(o.acknowledged);
        m.streams.extend(o.receipts);
        m.unanswered += o.unanswered;
    }
    m
}

/// The findings of a run that ended at `t_end`.
#[allow(clippy::cast_precision_loss)] // small counts
#[must_use]
pub fn findings(
    s: &Stage,
    c: &Connected<impl Sized>,
    p: &Paced,
    t_end: Duration,
    merged: &Merged,
) -> Findings {
    let samples = s.sampler.as_ref().map(Sampler::samples).unwrap_or_default();
    let baseline_rss = server::median_rss(&samples, Duration::ZERO, c.t_connect);
    let connected_rss = server::median_rss(&samples, c.t_ready + Duration::from_secs(1), p.t_send);
    let counts = s.shared.counts();
    Findings {
        shape: Shape {
            server: s.server.clone(),
            connections: s.people.len(),
            workspaces: s.layout.workspaces,
            channels: s.layout.channels.len(),
            subscribers_per_channel: p.subscribers.iter().map(Vec::len).sum::<usize>() as f64
                / p.subscribers.len().max(1) as f64,
            target_rate: s.rate,
            achieved_rate: counts.sent as f64 / (p.t_sent - p.t_send).as_secs_f64().max(1e-9),
            send_seconds: (p.t_sent - p.t_send).as_secs_f64(),
            connect_seconds: (c.t_ready - c.t_connect).as_secs_f64(),
        },
        delivery: Summary::of(&s.shared.delivery.merged()),
        fanout: Summary::of(&s.shared.fanout.merged()),
        ack: Summary::of(&s.shared.ack.merged()),
        verdict: ledger::verify(&merged.acknowledged, &merged.streams),
        counts,
        unanswered: merged.unanswered,
        memory: Memory {
            baseline_rss,
            connected_rss,
            per_connection: baseline_rss
                .zip(connected_rss)
                .map(|(b, c2)| c2.saturating_sub(b) / c.subscribed as u64),
            peak_rss: server::peak_rss(&samples, Duration::ZERO, t_end),
        },
        cpu: CpuUse {
            idle: server::cpu(&samples, c.t_ready + Duration::from_secs(1), p.t_send),
            sending: server::cpu(&samples, p.t_send, p.t_sent),
        },
    }
}

/// Writes `report` to `path` as JSON, if asked.
///
/// # Errors
/// The file can't be written.
pub fn write_json(path: Option<&PathBuf>, report: &impl Serialize) -> Result<()> {
    let Some(path) = path else { return Ok(()) };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(report)?)
        .with_context(|| format!("writing {}", path.display()))
}
