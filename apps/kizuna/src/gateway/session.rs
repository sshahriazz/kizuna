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
//! | an operator closed it (`kizuna ops close-session`), or it fell too far behind on events | close 1012 | `operator` |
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
//! and the session ends only after it has finished. So far: `gateway.ping`, and for a signed-in person
//! `identity.fetch_sessions` and `identity.revoke_session` (slice 3.3),
//! `directory.fetch_my_workspaces` and `directory.create_workspace` (slice
//! 4.1), the invites (4.2), and `conversation.fetch_channels`,
//! `conversation.create_channel` and `conversation.create_category` (5.1,
//! whose events go to the workspace's members), and
//! `messaging.subscribe_channels`, `messaging.send_message` and
//! `identity.fetch_profiles` (6.1; [`super::channels`]), and
//! `messaging.fetch_history` (6.2); the rest are answered
//! `UNAVAILABLE` until their slices land. Events pushed
//! to the session ([`super::registry::Push`]) go out in order, numbered by
//! `session_seq` from 1.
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
use kizuna_contract_conversation as conversation;
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Command, Control, Error, ErrorCode, Event, Heartbeat, Reconnect, Reply, SignedOut,
    decode, frame,
};
use kizuna_contract_identity::profiles;
use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_contract_messaging as messaging;
use kizuna_module_identity::{Identity, RevokeTarget};
use std::sync::Arc;

use crate::workspaces::{self, Workspaces};
use tokio::time::Instant;

use super::channels;
use super::limits::{self, SessionLimits};
use super::registry::{Caller, Ending, Sessions, Signals};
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
    pub signals: Signals,
    pub commands: Commands,
}

/// What commands run with: who is signed in, and the modules.
pub struct Commands {
    /// `None`: a signed-out app (ping only).
    pub caller: Option<Caller>,
    pub identity: Identity,
    pub sessions: Sessions,
    pub workspaces: Workspaces,
    /// This connection (its place in [`Sessions`]): what it subscribes to.
    pub connection: uuid::Uuid,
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
    } = signals;
    let mut session_seq = 0u64;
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
                if how == Ok(Ending::Drop) {
                    // Chaos tooling: the connection gone with no close
                    // frame, as when it breaks. A command already running
                    // still finishes (its delivery to others must not
                    // depend on the sender's socket); its reply is lost.
                    if let Some(running) = running.take() {
                        running.await;
                    }
                    drop(socket);
                    break "killed";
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
            Some(push) = events.recv() => {
                session_seq += 1;
                let event = Event {
                    session_seq,
                    r#type: push.kind.to_owned(),
                    payload: push.payload.to_vec(),
                    ..Event::default()
                };
                send(&mut socket, frame(Body::Event(event))).await;
            }
            _ = tick.tick() => {
                if last_heard.elapsed() >= idle_timeout {
                    close(socket, close_code::AWAY, "no heartbeat").await;
                    break "idle";
                }
                send(&mut socket, frame(Body::Heartbeat(Heartbeat::default()))).await;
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

/// Runs an admitted command under the kernel's handler wrapper.
async fn execute(command: Command, commands: &Commands) -> Reply {
    let req_id = command.req_id;
    let handler = handler_name(&command.r#type);
    let ran = kizuna_kernel::handler::run(handler, dispatch(&command, commands)).await;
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
        sessions::FETCH_SESSIONS => "ws.identity.fetch_sessions",
        sessions::REVOKE_SESSION => "ws.identity.revoke_session",
        directory::FETCH_MY_WORKSPACES => "ws.directory.fetch_my_workspaces",
        directory::CREATE_WORKSPACE => "ws.directory.create_workspace",
        directory::CREATE_INVITE => "ws.directory.create_invite",
        directory::FETCH_INVITES => "ws.directory.fetch_invites",
        directory::REVOKE_INVITE => "ws.directory.revoke_invite",
        directory::ACCEPT_INVITE => "ws.directory.accept_invite",
        conversation::FETCH_CHANNELS => "ws.conversation.fetch_channels",
        conversation::CREATE_CHANNEL => "ws.conversation.create_channel",
        conversation::CREATE_CATEGORY => "ws.conversation.create_category",
        messaging::SUBSCRIBE_CHANNELS => "ws.messaging.subscribe_channels",
        messaging::SEND_MESSAGE => "ws.messaging.send_message",
        messaging::FETCH_HISTORY => "ws.messaging.fetch_history",
        profiles::FETCH_PROFILES => "ws.identity.fetch_profiles",
        _ => "ws.unknown",
    }
}

async fn dispatch(command: &Command, commands: &Commands) -> reply::Result {
    match command.r#type.as_str() {
        "gateway.ping" => reply::Result::Ok(Any {
            type_url: EMPTY_TYPE_URL.to_owned(),
            value: Vec::new(),
        }),
        sessions::FETCH_SESSIONS => fetch_sessions(command, commands).await,
        sessions::REVOKE_SESSION => revoke_session(command, commands).await,
        directory::FETCH_MY_WORKSPACES => fetch_my_workspaces(command, commands).await,
        directory::CREATE_WORKSPACE => create_workspace(command, commands).await,
        directory::CREATE_INVITE => create_invite(command, commands).await,
        directory::FETCH_INVITES => fetch_invites(command, commands).await,
        directory::REVOKE_INVITE => revoke_invite(command, commands).await,
        directory::ACCEPT_INVITE => accept_invite(command, commands).await,
        conversation::FETCH_CHANNELS => fetch_channels(command, commands).await,
        conversation::CREATE_CHANNEL => create_channel(command, commands).await,
        conversation::CREATE_CATEGORY => create_category(command, commands).await,
        messaging::SUBSCRIBE_CHANNELS => subscribe_channels(command, commands).await,
        messaging::SEND_MESSAGE => send_message(command, commands).await,
        messaging::FETCH_HISTORY => fetch_history(command, commands).await,
        profiles::FETCH_PROFILES => fetch_profiles(command, commands).await,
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

/// The signed-in person, or the error a signed-out app gets.
fn signed_in(commands: &Commands) -> Result<Caller, reply::Result> {
    commands.caller.ok_or_else(|| {
        reply::Result::Error(new_error(ErrorCode::Unauthenticated, "Sign in first.", 0))
    })
}

fn invalid(why: &str) -> reply::Result {
    reply::Result::Error(new_error(ErrorCode::Invalid, why, 0))
}

/// The command's idempotency key (slice 6.3): none, or 16 bytes.
fn key_of(command: &Command) -> Result<Option<workspaces::Key>, reply::Result> {
    workspaces::key(&command.idempotency_key, &command.r#type, &command.payload)
        .map_err(|err| refused(&err))
}

/// Counts a command answered from its idempotency key.
fn replayed(command: &Command, again: bool) {
    if again {
        metrics::replayed(handler_name(&command.r#type));
    }
}

/// A module's error as the client sees it (details only in the log).
fn failed(err: &kizuna_module_identity::Error) -> reply::Result {
    let code = match err.code() {
        kizuna_contract_identity::ErrorCode::Unauthenticated => ErrorCode::Unauthenticated,
        kizuna_contract_identity::ErrorCode::Invalid => ErrorCode::Invalid,
        kizuna_contract_identity::ErrorCode::RateLimited => ErrorCode::RateLimited,
        kizuna_contract_identity::ErrorCode::Unavailable => ErrorCode::Unavailable,
        _ => ErrorCode::Internal,
    };
    let e = new_error(code, &err.message(), 0);
    tracing::error!(error = %err, error_id = %e.error_id, "identity command failed");
    reply::Result::Error(e)
}

/// `identity.fetch_sessions`: the person's sessions; those with a
/// connection open here are active now.
async fn fetch_sessions(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if sessions::FetchSessions::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    let mut list = match commands
        .identity
        .fetch_sessions(caller.principal, caller.session)
        .await
    {
        Ok(list) => list,
        Err(err) => return failed(&err),
    };
    let connected = commands.sessions.connected(caller.principal);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    for s in &mut list {
        if uuid::Uuid::from_slice(&s.id).is_ok_and(|id| connected.contains(&id)) {
            s.last_seen_at_ms = now_ms;
        }
    }
    reply::Result::Ok(Any {
        type_url: sessions::SESSION_LIST_TYPE.to_owned(),
        value: sessions::SessionList { sessions: list }.encode_to_vec(),
    })
}

/// `identity.revoke_session`: one session, or every other one.
async fn revoke_session(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = sessions::RevokeSession::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let target = match asked.target {
        Some(sessions::Target::SessionId(id)) => match uuid::Uuid::from_slice(&id) {
            Ok(id) => RevokeTarget::One(id),
            Err(_) => return invalid("That isn't a session."),
        },
        Some(sessions::Target::AllOthers(true)) => RevokeTarget::AllOthers,
        Some(sessions::Target::AllOthers(false)) | None => {
            return invalid("Say which sessions to sign out.");
        }
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .revoke_sessions_once(caller.principal, caller.session, target, key)
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            reply::Result::Ok(Any {
                type_url: sessions::SESSIONS_REVOKED_TYPE.to_owned(),
                value: done.value.encode_to_vec(),
            })
        }
        Err(workspaces::Error::Unavailable(why)) => {
            let e = new_error(
                ErrorCode::Unavailable,
                "Sessions can't be reached right now. Try again shortly.",
                0,
            );
            tracing::error!(error = %why, error_id = %e.error_id, "revoking sessions failed");
            reply::Result::Error(e)
        }
        Err(err) => refused(&err),
    }
}

/// A workspace error as the client sees it (details only in the log).
fn refused(err: &workspaces::Error) -> reply::Result {
    let e = match err {
        workspaces::Error::Forbidden(why) => new_error(ErrorCode::Forbidden, why, 0),
        workspaces::Error::NotFound(why) => new_error(ErrorCode::NotFound, why, 0),
        workspaces::Error::Invalid(why) => new_error(ErrorCode::Invalid, why, 0),
        workspaces::Error::Unavailable(_) => new_error(
            ErrorCode::Unavailable,
            "Workspaces can't be reached right now. Try again shortly.",
            0,
        ),
        workspaces::Error::Down(shown, _) => new_error(ErrorCode::Unavailable, shown, 0),
    };
    match err {
        workspaces::Error::Unavailable(why) => {
            tracing::error!(error = %why, error_id = %e.error_id, "workspace command failed");
        }
        workspaces::Error::Down(_, why) => {
            tracing::warn!(error = %why, error_id = %e.error_id, "workspace command refused");
        }
        _ => {}
    }
    reply::Result::Error(e)
}

/// `directory.fetch_my_workspaces`: the person's workspaces, and whether
/// they may create one.
async fn fetch_my_workspaces(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if directory::FetchMyWorkspaces::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands.workspaces.mine(caller.principal).await {
        Ok(mine) => reply::Result::Ok(Any {
            type_url: directory::MY_WORKSPACES_TYPE.to_owned(),
            value: mine.encode_to_vec(),
        }),
        Err(err) => refused(&err),
    }
}

/// `directory.create_workspace`: a workspace owned by the caller; their
/// other connections hear `directory.workspace_created`.
async fn create_workspace(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::CreateWorkspace::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let kind = directory::Kind::try_from(asked.kind).unwrap_or(directory::Kind::Team);
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_once(caller.principal, &asked.name, kind, key)
        .await
    {
        Ok(done) if done.replayed => {
            replayed(command, true);
            ok(directory::WORKSPACE_TYPE, done.value.encode_to_vec())
        }
        Ok(workspaces::Done { value: made, .. }) => {
            let payload: Arc<[u8]> = directory::WorkspaceCreated {
                workspace: Some(made.clone()),
            }
            .encode_to_vec()
            .into();
            commands.sessions.push_to(
                caller.principal,
                caller.session,
                &super::registry::Push {
                    kind: directory::WORKSPACE_CREATED,
                    payload,
                },
            );
            reply::Result::Ok(Any {
                type_url: directory::WORKSPACE_TYPE.to_owned(),
                value: made.encode_to_vec(),
            })
        }
        Err(err) => refused(&err),
    }
}

fn ok(type_url: &str, value: Vec<u8>) -> reply::Result {
    reply::Result::Ok(Any {
        type_url: type_url.to_owned(),
        value,
    })
}

/// `directory.create_invite`: a new invite link (manage_invites).
async fn create_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::CreateInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_invite_once(
            caller.principal,
            &asked.workspace_id,
            asked.expires_in_s,
            asked.max_uses,
            key,
        )
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            ok(directory::INVITE_TYPE, done.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.fetch_invites`: a workspace's invites that still work.
async fn fetch_invites(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::FetchInvites::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .invites(caller.principal, &asked.workspace_id)
        .await
    {
        Ok(list) => ok(directory::INVITES_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `directory.revoke_invite`: stops an invite at once.
async fn revoke_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::RevokeInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .revoke_invite_once(caller.principal, &asked.workspace_id, &asked.code, key)
        .await
    {
        Ok(done) => {
            replayed(command, done.replayed);
            ok(directory::INVITE_TYPE, done.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `directory.accept_invite`: joins the invite's workspace; the joiner's
/// other connections hear `directory.member_joined`, and the members who
/// can see #general that it moved on ("joined", slice 6.1).
async fn accept_invite(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = directory::AcceptInvite::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .accept_invite_once(caller.principal, &asked.code, key)
        .await
    {
        Ok(workspaces::Joined {
            workspace,
            joined,
            posted,
            replayed: again,
        }) => {
            replayed(command, again);
            if joined {
                let payload: Arc<[u8]> = directory::MemberJoined {
                    workspace: Some(workspace.clone()),
                }
                .encode_to_vec()
                .into();
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &super::registry::Push {
                        kind: directory::MEMBER_JOINED,
                        payload,
                    },
                );
            }
            // "joined" in #general, after the joiner's own devices hear
            // they're in.
            if let Some(posted) = &posted {
                channels::deliver(&commands.sessions, &commands.workspaces, posted).await;
            }
            ok(directory::WORKSPACE_TYPE, workspace.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_channels`: a workspace's categories and the
/// channels the caller can see (members only).
async fn fetch_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::FetchChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channels(caller.principal, &asked.workspace_id)
        .await
    {
        Ok(list) => ok(conversation::CHANNELS_TYPE, list.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `conversation.create_channel` (create_channels): the members who can
/// see it hear `conversation.channel_created`, on every connection but the
/// creator's own.
async fn create_channel(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::CreateChannel::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_channel_once(caller.principal, &asked, key)
        .await
    {
        Ok(made) => {
            replayed(command, made.replayed);
            let payload: Arc<[u8]> = conversation::ChannelCreated {
                channel: Some(made.value.clone()),
            }
            .encode_to_vec()
            .into();
            commands.sessions.push_to_each(
                &made.audience,
                caller.session,
                &super::registry::Push {
                    kind: conversation::CHANNEL_CREATED,
                    payload,
                },
            );
            ok(conversation::CHANNEL_TYPE, made.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.create_category` (manage_channels): every member hears
/// `conversation.category_created`, on every connection but the creator's
/// own.
async fn create_category(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = conversation::CreateCategory::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    match commands
        .workspaces
        .create_category_once(caller.principal, &asked, key)
        .await
    {
        Ok(made) => {
            replayed(command, made.replayed);
            let payload: Arc<[u8]> = conversation::CategoryCreated {
                category: Some(made.value.clone()),
            }
            .encode_to_vec()
            .into();
            commands.sessions.push_to_each(
                &made.audience,
                caller.session,
                &super::registry::Push {
                    kind: conversation::CATEGORY_CREATED,
                    payload,
                },
            );
            ok(conversation::CATEGORY_TYPE, made.value.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.subscribe_channels`: the connection hears exactly the
/// channels asked for that the caller can see; the rest are listed as
/// refused.
async fn subscribe_channels(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::SubscribeChannels::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .subscribable(caller.principal, &asked.channel_ids)
        .await
    {
        Ok((allowed, answer)) => {
            commands.sessions.subscribe(commands.connection, &allowed);
            ok(messaging::SUBSCRIBED_TYPE, answer.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `messaging.send_message` (post): committed, then answered
/// `MessageSent`; the channel's subscribers (this connection included)
/// hear `messaging.message_posted` after the reply, and the members who
/// can see it `messaging.channel_head_advanced`.
///
/// With an `idempotency_key` (slice 6.3) a retry gets the first answer and
/// nothing is sent or delivered again.
async fn send_message(command: &Command, commands: &Commands) -> reply::Result {
    let started = std::time::Instant::now();
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::SendMessage::decode(command.payload.as_slice()) else {
        metrics::sent("invalid", started.elapsed());
        return invalid(workspaces::MALFORMED);
    };
    let key = match key_of(command) {
        Ok(key) => key,
        Err(refused) => {
            metrics::sent("invalid", started.elapsed());
            return refused;
        }
    };
    match commands
        .workspaces
        .send_message_once(caller.principal, &asked, key)
        .await
    {
        Ok(workspaces::Sent::New(posted)) => {
            metrics::sent("sent", started.elapsed());
            channels::deliver(&commands.sessions, &commands.workspaces, &posted).await;
            ok(messaging::MESSAGE_SENT_TYPE, posted.sent().encode_to_vec())
        }
        Ok(workspaces::Sent::Again(sent)) => {
            // Sent before with this key: the same answer, nothing again.
            metrics::sent("replayed", started.elapsed());
            replayed(command, true);
            ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
        }
        Err(err) => {
            let outcome = match err {
                workspaces::Error::Invalid(_) => "invalid",
                workspaces::Error::Forbidden(_) | workspaces::Error::NotFound(_) => "refused",
                workspaces::Error::Down(..) => "down",
                workspaces::Error::Unavailable(_) => "failed",
            };
            metrics::sent(outcome, started.elapsed());
            refused(&err)
        }
    }
}

/// `messaging.fetch_history` (see): a page of the channel, oldest first,
/// opened; a message whose key is destroyed comes back `unreadable`.
async fn fetch_history(command: &Command, commands: &Commands) -> reply::Result {
    let started = std::time::Instant::now();
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = messaging::FetchHistory::decode(command.payload.as_slice()) else {
        metrics::history("invalid", started.elapsed(), 0);
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_history(caller.principal, &asked)
        .await
    {
        Ok(page) => {
            let unreadable = page.messages.iter().filter(|m| m.unreadable).count();
            let reply = ok(messaging::HISTORY_TYPE, page.encode_to_vec());
            metrics::history("read", started.elapsed(), unreadable);
            reply
        }
        Err(err) => {
            let outcome = match err {
                workspaces::Error::Invalid(_) => "invalid",
                workspaces::Error::Forbidden(_) => "refused",
                workspaces::Error::NotFound(_) => "not_found",
                workspaces::Error::Down(..) => "down",
                workspaces::Error::Unavailable(_) => "failed",
            };
            metrics::history(outcome, started.elapsed(), 0);
            refused(&err)
        }
    }
}

/// `identity.fetch_profiles`: the profiles of the people asked for who
/// share a workspace with the caller (and the caller's own).
async fn fetch_profiles(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = profiles::FetchProfiles::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_profiles(caller.principal, &asked.principal_ids)
        .await
    {
        Ok(found) => ok(profiles::PROFILES_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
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
