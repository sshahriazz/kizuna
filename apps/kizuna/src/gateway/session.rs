//! One session: the task that owns one WebSocket after `Welcome`
//! (slice 2.3; docs/02 §8, §9.2).
//!
//! It reads frames, answers commands, sends a `Heartbeat` every heartbeat
//! interval and ends when:
//!
//! | What happened | What the client gets | `kizuna.gateway.closed{reason}` |
//! |---|---|---|
//! | the client closed, or the connection broke | — | `client` |
//! | nothing from the client for [`IDLE_TIMEOUT`] | close 1001 | `idle` |
//! | too many frames ([`limits::FRAMES`]) | close 1008 | `flood` |
//! | text, an undecodable frame, a second `Hello` | close 1002/1003 | `protocol` |
//! | an operator closed it (`kizuna ops close-session`) | close 1012 | `operator` |
//! | chaos tooling dropped it (`kizuna ops kill-session`; never in prod) | nothing: the connection vanishes | `killed` |
//! | the app resumed it on a new connection (this one was likely dead) | nothing | `replaced` |
//! | its sign-in ended: revoked (here or on another device), signed out, the account turned off (slice 3.3) | `Control.SignedOut{reason}`, close 1008 | `signed_out` |
//! | the node is stopping | `Control.Reconnect{after_ms}`, close 1001 | `draining` |
//!
//! Commands: rate-limited per class first ([`limits`]), then run under the
//! kernel's handler wrapper (a panic answers `INTERNAL` and the session
//! carries on). One runs at a time, in the order sent: the socket isn't
//! read again until its reply is out. Meanwhile events and heartbeats keep
//! going out, so a command waiting on a slow dependency (a Postgres
//! restart: up to the pool's 3 s) never makes its own session fall behind
//! on events and get closed (slice 2.6's chaos suite found that). Its
//! reply goes before the events it caused, as when commands ran inline,
//! and the session ends only after it has finished. The commands
//! themselves: [`super::commands`].
//!
//! Events (slice 2.4): a resumed session first sends what its app missed
//! (from the replay buffer, [`super::replay`]), then events as they come,
//! each with its `session_seq` (numbered by the registry, gap-free unless
//! the session fell behind; 0 for typing, which is live-only and never
//! replayed) and, for a channel's, its `scope` and
//! `channel_seq`. A session that fell behind sends what is queued, then
//! `Control.Resync`. Each heartbeat carries the heads of its subscribed
//! channels.
//!
//! Idempotency (slice 6.3): the mutating commands (`revoke_session`,
//! `create_workspace`, the invites, `create_channel`, `create_category`,
//! `send_message`) run once per `idempotency_key`; sent again with it they
//! get the first answer, and nobody hears of it again
//! (`crate::workspaces::Done`, `kizuna.gateway.replays`).

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, close_code};
use kizuna_contract_envelope::v1::control;
use kizuna_contract_envelope::{
    Body, ChannelHead, Command, Control, ErrorCode, Event, Heartbeat, Reconnect, Reply, Resync,
    Scope, SignedOut, decode, frame,
};
use tokio::time::Instant;

use super::commands::{Commands, error, execute};
use super::limits::{self, SessionLimits};
use super::registry::{Ending, Signals};
use super::replay::Stamped;
use super::{close, metrics, reply as send};

/// The client is gone when it has sent nothing for this long (it sends a
/// heartbeat every interval; this allows two to go missing).
pub const IDLE_TIMEOUT: Duration =
    Duration::from_millis(super::HEARTBEAT_INTERVAL_MS as u64 * 5 / 2);
/// A stopping node asks clients to come back within this long; each
/// waits a random part of it, so they don't all return at once.
pub const DRAIN_SPREAD_MS: u32 = 10_000;
/// Close code: the service is restarting (an operator closed the session).
const SERVICE_RESTART: u16 = 1012;

/// What the session needs from the node.
pub struct Context {
    pub heartbeat: Duration,
    pub idle_timeout: Duration,
    pub stopping: kizuna_kernel::Stopping,
    pub signals: Signals,
    pub commands: Commands,
}

/// Runs the session until it ends; returns why (a metric attribute).
pub async fn run(mut socket: WebSocket, cx: Context) -> &'static str {
    let Context {
        heartbeat,
        idle_timeout,
        stopping,
        signals,
        commands,
    } = cx;
    let Signals {
        mut closed,
        mut signed_out,
        mut events,
        behind,
        replay,
    } = signals;
    // A oneshot can't be polled once it has answered.
    let mut may_sign_out = true;
    let stopping = stopping.wait();
    tokio::pin!(stopping);
    let mut tick = tokio::time::interval_at(Instant::now() + heartbeat, heartbeat);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = Instant::now();
    let mut limits = SessionLimits::default();
    // The command running now, if any (see the module docs).
    let mut running: Option<Running<'_>> = None;

    for missed in replay {
        send(&mut socket, frame(Body::Event(event(missed)))).await;
    }

    let reason = loop {
        tokio::select! {
            // The reply first, then the events its command caused.
            biased;
            answer = async { running.as_mut().expect("guarded").await }, if running.is_some() => {
                running = None;
                send(&mut socket, frame(Body::Reply(answer))).await;
            }
            () = &mut stopping => {
                finish(&mut socket, running.take()).await;
                let reconnect = Control {
                    action: Some(control::Action::Reconnect(Reconnect { after_ms: DRAIN_SPREAD_MS })),
                };
                send(&mut socket, frame(Body::Control(reconnect))).await;
                close(socket, close_code::AWAY, "draining").await;
                break "draining";
            }
            how = &mut closed => {
                if let Ok(gone @ (Ending::Drop | Ending::Replaced)) = how {
                    // Chaos tooling: the connection gone with no close
                    // frame, as when it breaks. A command already running
                    // still finishes (its delivery to others must not
                    // depend on the sender's socket); its reply is lost.
                    if let Some(running) = running.take() {
                        running.await;
                    }
                    drop(socket);
                    break if gone == Ending::Drop { "killed" } else { "replaced" };
                }
                finish(&mut socket, running.take()).await;
                close(socket, SERVICE_RESTART, "closed by an operator").await;
                break "operator";
            }
            told = &mut signed_out, if may_sign_out => {
                may_sign_out = false;
                let Ok(reason) = told else { continue };
                finish(&mut socket, running.take()).await;
                let control = Control {
                    action: Some(control::Action::SignedOut(SignedOut { reason: reason.into() })),
                };
                send(&mut socket, frame(Body::Control(control))).await;
                close(socket, close_code::POLICY, "signed out").await;
                break "signed_out";
            }
            Some(stamped) = events.recv() => {
                send(&mut socket, frame(Body::Event(event(stamped)))).await;
            }
            () = behind.notified() => {
                // Events were left out: send what is queued, hear live
                // again, then tell the app to fetch what it missed.
                while let Ok(stamped) = events.try_recv() {
                    send(&mut socket, frame(Body::Event(event(stamped)))).await;
                }
                commands.sessions.caught_up(commands.connection);
                let resync = Control {
                    action: Some(control::Action::Resync(Resync::default())),
                };
                send(&mut socket, frame(Body::Control(resync))).await;
            }
            _ = tick.tick() => {
                if last_heard.elapsed() >= idle_timeout {
                    close(socket, close_code::AWAY, "no heartbeat").await;
                    break "idle";
                }
                let heads = commands
                    .sessions
                    .heads_of(commands.connection)
                    .into_iter()
                    .map(|(channel, seq)| ChannelHead {
                        channel_id: channel.as_bytes().to_vec(),
                        seq,
                    })
                    .collect();
                send(&mut socket, frame(Body::Heartbeat(Heartbeat { heads }))).await;
            }
            message = socket.recv(), if running.is_none() => {
                let bytes = match message {
                    None | Some(Err(_) | Ok(Message::Close(_))) => break "client",
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                        last_heard = Instant::now();
                        continue;
                    }
                    Some(Ok(Message::Text(_))) => {
                        close(socket, close_code::UNSUPPORTED, "frames are binary protobuf").await;
                        break "protocol";
                    }
                    Some(Ok(Message::Binary(bytes))) => bytes,
                };
                last_heard = Instant::now();
                if !limits.frame() {
                    close(socket, close_code::POLICY, "too many frames").await;
                    break "flood";
                }
                match decode(&bytes).map(|f| f.body) {
                    Ok(Some(Body::Heartbeat(_))) => {}
                    Ok(Some(Body::Command(command))) => match admit(&mut limits, &command) {
                        Ok(()) => running = Some(Box::pin(execute(command, &commands))),
                        Err(refused) => send(&mut socket, frame(Body::Reply(refused))).await,
                    },
                    Ok(_) => {
                        close(socket, close_code::PROTOCOL, "unexpected frame").await;
                        break "protocol";
                    }
                    Err(_) => {
                        close(socket, close_code::PROTOCOL, "malformed frame").await;
                        break "protocol";
                    }
                }
            }
        }
    };
    metrics::closed(reason);
    reason
}

/// `stamped` as the app gets it.
fn event(stamped: Stamped) -> Event {
    let Stamped { seq, push } = stamped;
    Event {
        session_seq: seq,
        scope: push.at.map(|at| Scope {
            workspace_id: at
                .workspace
                .map(|w| w.as_bytes().to_vec())
                .unwrap_or_default(),
            channel_id: at.channel.as_bytes().to_vec(),
        }),
        channel_seq: push.at.map_or(0, |at| at.seq),
        r#type: push.kind.to_owned(),
        payload: push.payload.to_vec(),
    }
}

/// A command running in the session (see the module docs).
type Running<'a> = Pin<Box<dyn Future<Output = Reply> + Send + 'a>>;

/// Sends the reply of the command still running, if one is, before the
/// session ends: the person gets the answer to what they asked.
async fn finish(socket: &mut WebSocket, running: Option<Running<'_>>) {
    if let Some(running) = running {
        let answer = running.await;
        send(socket, frame(Body::Reply(answer))).await;
    }
}

/// The rate limit: `Err` is the reply when the command's class is over it.
fn admit(limits: &mut SessionLimits, command: &Command) -> Result<(), Reply> {
    let class = limits::class_of(&command.r#type);
    limits.command(class).map_err(|wait| {
        metrics::rate_limited(class.name);
        error(
            command.req_id,
            ErrorCode::RateLimited,
            "Slow down",
            limits::retry_ms(wait),
        )
    })
}
