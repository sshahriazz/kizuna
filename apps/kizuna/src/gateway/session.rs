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
//! | the node is stopping | `Control.Reconnect{after_ms}`, close 1001 | `draining` |
//!
//! Commands: rate-limited per class first ([`limits`]), then run under the
//! kernel's handler wrapper (a panic answers `INTERNAL` and the session
//! carries on). Only `gateway.ping` exists so far; the rest are answered
//! `UNAVAILABLE` until their slices land.

use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, close_code};
use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Command, Control, Error, ErrorCode, Heartbeat, Reconnect, Reply, decode, frame,
};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::limits::{self, SessionLimits};
use super::{close, metrics, reply as send};

/// The client is gone when it has sent nothing for this long (it sends a
/// heartbeat every interval; this allows two to go missing).
pub const IDLE_TIMEOUT: Duration =
    Duration::from_millis(super::HEARTBEAT_INTERVAL_MS as u64 * 5 / 2);
/// A stopping node asks clients to come back within this long; each
/// waits a random part of it, so they don't all return at once.
pub const DRAIN_SPREAD_MS: u32 = 10_000;
/// The `Any` type of an empty answer (`gateway.ping`).
pub const EMPTY_TYPE_URL: &str = "type.googleapis.com/google.protobuf.Empty";
/// Close code: the service is restarting (an operator closed the session).
const SERVICE_RESTART: u16 = 1012;
/// The longest command type kept for logs.
const MAX_TYPE_LEN: usize = 64;

/// What the session needs from the node.
pub struct Context {
    pub heartbeat: Duration,
    pub idle_timeout: Duration,
    pub stopping: kizuna_kernel::Stopping,
    pub closed: oneshot::Receiver<()>,
}

/// Runs the session until it ends; returns why (a metric attribute).
pub async fn run(mut socket: WebSocket, cx: Context) -> &'static str {
    let Context {
        heartbeat,
        idle_timeout,
        stopping,
        mut closed,
    } = cx;
    let stopping = stopping.wait();
    tokio::pin!(stopping);
    let mut tick = tokio::time::interval_at(Instant::now() + heartbeat, heartbeat);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = Instant::now();
    let mut limits = SessionLimits::default();

    let reason = loop {
        tokio::select! {
            () = &mut stopping => {
                let reconnect = Control {
                    action: Some(control::Action::Reconnect(Reconnect { after_ms: DRAIN_SPREAD_MS })),
                };
                send(&mut socket, frame(Body::Control(reconnect))).await;
                close(socket, close_code::AWAY, "draining").await;
                break "draining";
            }
            _ = &mut closed => {
                close(socket, SERVICE_RESTART, "closed by an operator").await;
                break "operator";
            }
            _ = tick.tick() => {
                if last_heard.elapsed() >= idle_timeout {
                    close(socket, close_code::AWAY, "no heartbeat").await;
                    break "idle";
                }
                send(&mut socket, frame(Body::Heartbeat(Heartbeat::default()))).await;
            }
            message = socket.recv() => {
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
                    Ok(Some(Body::Command(command))) => {
                        let answer = handle(&mut limits, command).await;
                        send(&mut socket, frame(Body::Reply(answer))).await;
                    }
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

/// Answers one command: rate limit, then the handler.
async fn handle(limits: &mut SessionLimits, command: Command) -> Reply {
    let req_id = command.req_id;
    let class = limits::class_of(&command.r#type);
    if let Err(wait) = limits.command(class) {
        metrics::rate_limited(class.name);
        return error(
            req_id,
            ErrorCode::RateLimited,
            "Slow down",
            limits::retry_ms(wait),
        );
    }
    let handler = handler_name(&command.r#type);
    let ran = kizuna_kernel::handler::run(handler, async { dispatch(&command) }).await;
    match ran {
        Ok(result) => Reply {
            req_id,
            result: Some(result),
        },
        Err(panicked) => {
            let reply = error(req_id, ErrorCode::Internal, "Something went wrong", 0);
            if let Some(reply::Result::Error(e)) = &reply.result {
                tracing::error!(error = %panicked, handler, error_id = %e.error_id, "command panicked");
            }
            reply
        }
    }
}

/// The command's handler name (a metric attribute: known names only).
fn handler_name(command_type: &str) -> &'static str {
    match command_type {
        "gateway.ping" => "ws.gateway.ping",
        _ => "ws.unknown",
    }
}

fn dispatch(command: &Command) -> reply::Result {
    match command.r#type.as_str() {
        "gateway.ping" => reply::Result::Ok(Any {
            type_url: EMPTY_TYPE_URL.to_owned(),
            value: Vec::new(),
        }),
        other => {
            let e = new_error(ErrorCode::Unavailable, "This server can't do that yet", 0);
            tracing::info!(
                command = %super::truncated_to(other, MAX_TYPE_LEN),
                error_id = %e.error_id,
                "command not available yet"
            );
            reply::Result::Error(e)
        }
    }
}

fn new_error(code: ErrorCode, message: &str, retry_after_ms: u32) -> Error {
    Error {
        code: code.into(),
        message: message.to_owned(),
        retry_after_ms,
        error_id: uuid::Uuid::now_v7().simple().to_string(),
    }
}

fn error(req_id: u64, code: ErrorCode, message: &str, retry_after_ms: u32) -> Reply {
    Reply {
        req_id,
        result: Some(reply::Result::Error(new_error(
            code,
            message,
            retry_after_ms,
        ))),
    }
}
