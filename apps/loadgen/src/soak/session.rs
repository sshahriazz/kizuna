//! One `soak` session: a `run` session ([`crate::session`]) that comes
//! back when its connection goes, as the desktop does. Lost means closed,
//! reset, a protocol error, a read that timed out, or no heartbeat from
//! the server for 2.5 intervals. Then, until it is back or the run stops:
//!
//! 1. **Reconnect** after a jittered backoff (100 ms doubling to 2 s; or
//!    the server's `Reconnect` wait): `Hello` with its own session token,
//!    so the server knows it as the same person, and its resume token and
//!    last `session_seq` (slice 2.4). **Resumed:** what it missed follows
//!    the `Welcome` and its subscriptions stand; on to 4.
//! 2. Otherwise (**resync**) **subscribe** its channels again,
//! 3. and **catch up** on what it missed in one round trip
//!    ([`super::catch_up`]).
//! 4. **Resend** its sends that had no answer, under the same idempotency
//!    keys, so the server runs each once; then what the run asked it to
//!    send meanwhile.
//!
//! A failed step starts over from 1. Signed out or told to update ends the
//! session: that is an error, not a connection loss. Told to resync while
//! connected (it fell behind; `Control.Resync`), it catches up in place.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::SinkExt as _;
use kizuna_contract_envelope::{Control, v1::control::Action};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

use super::catch_up::{baseline, catch_up};
use crate::backoff::Backoff;
use crate::live::{Live, Next, Recovered};
use crate::session::{
    Cmd, Ended, Inbox, Opened, Outcome, Plan, Ready, Refused, Socket, Target, open, serve,
};
use crate::shared::Shared;

/// What every soak session shares besides the run's [`Shared`].
#[derive(Clone)]
pub struct Ctx {
    pub target: Target,
    pub shared: Arc<Shared>,
    pub subscribe_for: Duration,
    /// Sessions away right now.
    pub away: Arc<AtomicUsize>,
}

/// How one session fared.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    /// Times it came back.
    pub reconnects: u32,
    /// Its longest time away.
    pub longest_away: Duration,
    pub recovered: Recovered,
    /// Connected when the run stopped.
    pub connected_at_end: bool,
    /// Why the server ended it for good (signed out, update required).
    pub ended: Option<String>,
}

/// What a soak session returns.
pub struct Soaked {
    pub outcome: Outcome,
    pub stats: Stats,
}

/// How an attempt to come back went.
enum Back {
    Restored(Box<Socket>, Duration),
    Stopped,
    Ended(String),
}

/// Runs one session until the run stops, coming back whenever it is lost.
pub async fn run(
    plan: Plan,
    ctx: Ctx,
    ready: mpsc::UnboundedSender<Ready>,
    commands: mpsc::Receiver<Cmd>,
    stop: watch::Receiver<bool>,
) -> Soaked {
    let shared = Arc::clone(&ctx.shared);
    let mut live = Live::new(&plan, &shared, true);
    let mut inbox = Inbox::new(commands, stop);
    let mut stats = Stats::default();
    let first = open(
        &plan,
        &ctx.target,
        &shared,
        ctx.subscribe_for,
        None,
        &mut |f| route(&mut live, f),
    )
    .await;
    let (mut ws, mut heartbeat) = match first {
        Ok(opened) => {
            live.resumption.welcomed(false, opened.resume_token);
            (opened.ws, opened.heartbeat)
        }
        Err(e) => {
            shared.counters.failed.fetch_add(1, Ordering::Relaxed);
            let _ = ready.send(Ready::Failed {
                index: plan.index,
                why: format!("{e:#}"),
            });
            return Soaked {
                outcome: live.finish(),
                stats,
            };
        }
    };
    baseline(&mut ws, &mut live).await;
    shared.counters.subscribed.fetch_add(1, Ordering::Relaxed);
    let _ = ready.send(Ready::Subscribed { index: plan.index });

    loop {
        let silence = heartbeat * 5 / 2;
        let told = match serve(&mut ws, heartbeat, &mut live, &mut inbox, Some(silence)).await {
            Ended::Stopped => {
                stats.connected_at_end = true;
                break;
            }
            Ended::Resync => {
                live.dropped();
                live.recovered.resynced_live += 1;
                match inbox.during(catch_up(&mut ws, &mut live)).await {
                    None => {
                        stats.connected_at_end = true;
                        break;
                    }
                    Some(Ok(())) => continue,
                    Some(Err(_)) => {
                        shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                }
            }
            Ended::Lost { told, .. } => told,
        };
        if let Some(action) = told.as_ref().filter(|a| ends(a)) {
            stats.ended = Some(format!("{action:?}"));
            break;
        }
        live.dropped();
        ctx.away.fetch_add(1, Ordering::Relaxed);
        let left = Instant::now();
        let back = come_back(&plan, &ctx, &mut live, &mut inbox, told.as_ref()).await;
        stats.longest_away = stats.longest_away.max(left.elapsed());
        match back {
            Back::Restored(socket, interval) => {
                ctx.away.fetch_sub(1, Ordering::Relaxed);
                stats.reconnects += 1;
                (ws, heartbeat) = (*socket, interval);
            }
            Back::Stopped => break,
            Back::Ended(why) => {
                stats.ended = Some(why);
                break;
            }
        }
    }
    stats.recovered = live.recovered;
    Soaked {
        outcome: live.finish(),
        stats,
    }
}

/// Tries to come back until it does, the run stops, or the server ends
/// the session. Sends the run asks for meanwhile wait in the inbox.
async fn come_back(
    plan: &Plan,
    ctx: &Ctx,
    live: &mut Live<'_>,
    inbox: &mut Inbox,
    told: Option<&Action>,
) -> Back {
    let mut backoff = Backoff::default();
    let mut wait = told.and_then(drain_wait).unwrap_or_else(|| backoff.next());
    loop {
        if inbox.during(tokio::time::sleep(wait)).await.is_none() {
            return Back::Stopped;
        }
        match inbox.during(restore(plan, ctx, live)).await {
            None => return Back::Stopped,
            Some(Ok((ws, heartbeat))) => return Back::Restored(Box::new(ws), heartbeat),
            Some(Err(e)) => {
                if fatal(&e) {
                    return Back::Ended(format!("{e:#}"));
                }
                let step = backoff.next();
                wait = refused_wait(&e).map_or(step, |w| w.max(step));
            }
        }
    }
}

/// Steps 1–4 on a new connection.
async fn restore(plan: &Plan, ctx: &Ctx, live: &mut Live<'_>) -> Result<(Socket, Duration)> {
    let resume = live.resumption.hello();
    let Opened {
        mut ws,
        heartbeat,
        resumed,
        resume_token,
    } = open(
        plan,
        &ctx.target,
        &ctx.shared,
        ctx.subscribe_for,
        resume,
        &mut |f| route(live, f),
    )
    .await?;
    live.resumption.welcomed(resumed, resume_token);
    if resumed {
        live.resumed();
    } else {
        live.recovered.resynced += 1;
        catch_up(&mut ws, live).await?;
    }
    for bytes in live.resend() {
        ws.send(Message::Binary(bytes.into())).await?;
    }
    Ok((ws, heartbeat))
}

/// A frame heard while opening: the session's, unless the server says to go.
fn route(live: &mut Live<'_>, f: kizuna_contract_envelope::Frame) -> Result<()> {
    match live.frame(f) {
        Next::Carry => Ok(()),
        Next::Go(action) => Err(Refused::Gone(action).into()),
    }
}

/// Whether the server's `action` ends the session for good.
fn ends(action: &Action) -> bool {
    matches!(action, Action::SignedOut(_) | Action::UpdateRequired(_))
}

/// Whether `e` means this session can't come back at all.
fn fatal(e: &anyhow::Error) -> bool {
    match e.downcast_ref::<Refused>() {
        Some(Refused::SignedOut) => true,
        Some(
            Refused::Told(Control {
                action: Some(action),
            })
            | Refused::Gone(action),
        ) => ends(action),
        _ => false,
    }
}

/// The server's `Reconnect{after_ms}`: a random part of it, so a draining
/// node's sessions don't all return at once.
fn drain_wait(action: &Action) -> Option<Duration> {
    match action {
        Action::Reconnect(r) => Some(Duration::from_millis(fastrand::u64(
            ..=u64::from(r.after_ms),
        ))),
        _ => None,
    }
}

/// The wait the server asked for when it refused the attempt, if it did.
fn refused_wait(e: &anyhow::Error) -> Option<Duration> {
    match e.downcast_ref::<Refused>()? {
        Refused::Told(Control {
            action: Some(action),
        })
        | Refused::Gone(action) => drain_wait(action),
        _ => None,
    }
}
