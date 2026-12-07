//! The WebSocket gateway at `/ws` (docs/01 §5.2, docs/02 §8 and §9.2, ADR 035).
//!
//! Before the upgrade, per-IP limits (`[gateway]`): too many new
//! connections or open sessions from one address get HTTP 429 with
//! `Retry-After` ([`limits`]).
//!
//! Then the version handshake (slice 2.2). The client's first frame is one
//! `Hello` (binary protobuf `Frame`):
//!
//! | The client | The answer |
//! |---|---|
//! | speaks an older protocol, or its version is below `[clients] min_version` | `Control.UpdateRequired`, close 1008 (the app shows "Update Kizuna") |
//! | speaks a newer protocol | close 1002 (this server is older than the app) |
//! | sends no `Hello` within 5 s, text, or bytes that don't decode | close 1002/1003/1008 |
//! | the node is draining | `Control.Reconnect`, close 1001 |
//! | the node is full (`[gateway] max_sessions`) | `Control.Reconnect`, close 1013 |
//! | its `session_token` doesn't work (unknown, expired, revoked, account off) | `Control.SignedOut` with the reason, close 1008 (the app asks to sign in again) |
//! | its `session_token` can't be checked now (database down) | `Control.Reconnect`, close 1013 |
//! | otherwise | `Welcome` (session id, protocol, server version, minimum version, heartbeat, and the person when signed in), and the session starts |
//!
//! The session (slice 2.3) is one task per connection ([`session`]):
//! heartbeats both ways, commands with per-class rate limits, and a clean
//! end on idle, flood, protocol errors, an operator's close or the node
//! stopping. A `Hello` with no session token is a signed-out app: it may
//! connect and ping, nothing else (owner decision 2026-12-05). Tokens are
//! never logged. [`registry`] holds the open ones; when a sign-in session
//! ends (revoked, signed out, the account turned off), the identity module
//! tells it ([`Gateway::hear`]) and each connection on that session is sent
//! `Control.SignedOut` and closed at once (slice 3.3).
//!
//! Channels a connection hears, and how messages reach them (slice 6.1):
//! [`channels`].
//!
//! Metrics: [`metrics`].

pub mod channels;
pub mod commands;
pub mod joins;
pub mod limits;
pub mod metrics;
pub mod presence;
pub mod registry;
pub mod replay;
pub mod session;

use std::cmp::Ordering;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use kizuna_contract_envelope::v1::control;
use kizuna_contract_envelope::{
    Body, Control, Frame, Hello, MAX_FRAME_BYTES, PROTOCOL, Reconnect, SignedOut, SignedOutReason,
    UpdateRequired, Welcome, decode, encode, frame,
};
use kizuna_module_identity::{Identity, Resolved};

use crate::http::AppState;
use limits::IpLimits;
use registry::{Caller, Sessions};

/// How long a new socket may take to send its `Hello`.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// How often each side sends a heartbeat (told to the client in `Welcome`).
pub const HEARTBEAT_INTERVAL_MS: u32 = 25_000;
/// How long a client waits before reconnecting to a draining node.
pub const DRAINING_RETRY_MS: u32 = 2_000;
/// How long a client waits before trying a full node again.
pub const FULL_RETRY_MS: u32 = 15_000;
/// How long a client waits when its session can't be checked.
pub const UNAVAILABLE_RETRY_MS: u32 = 5_000;
/// How long checking a session token may take.
const SESSION_CHECK_TIMEOUT: Duration = Duration::from_secs(3);
/// How long an address over its open-session cap waits.
const IP_SESSIONS_RETRY: Duration = Duration::from_secs(30);
/// The longest client-supplied string kept for logs.
const MAX_VERSION_LEN: usize = 64;

/// Which apps may connect (from `[clients]`).
#[derive(Debug, Clone)]
pub struct Policy {
    pub min_client_version: semver::Version,
    pub release_url: String,
}

impl Policy {
    #[must_use]
    pub fn from_config(clients: &kizuna_config::ClientsConfig) -> Self {
        Self {
            min_client_version: clients.min_version.clone(),
            release_url: clients.release_url.clone(),
        }
    }
}

/// The gateway's shared state. Cheap to clone.
#[derive(Clone)]
pub struct Gateway(Arc<Inner>);

struct Inner {
    policy: Policy,
    max_sessions: usize,
    ip_max_sessions: usize,
    client_ip_header: Option<String>,
    ip: IpLimits,
    /// Joins from Discover (slice 4.8).
    joins: Arc<joins::JoinLimits>,
    sessions: Sessions,
    presence: presence::Presence,
    heartbeat: Duration,
    idle_timeout: Duration,
}

impl Gateway {
    #[must_use]
    pub fn new(policy: Policy, config: &kizuna_config::GatewayConfig) -> Self {
        metrics::init();
        let sessions = Sessions::default();
        Self(Arc::new(Inner {
            policy,
            max_sessions: config.max_sessions as usize,
            ip_max_sessions: config.ip_max_sessions as usize,
            client_ip_header: config.client_ip_header.clone(),
            ip: IpLimits::new(config.ip_connects_per_minute, config.ip_connect_burst),
            joins: Arc::default(),
            presence: presence::Presence::new(sessions.clone()),
            sessions,
            heartbeat: Duration::from_millis(HEARTBEAT_INTERVAL_MS.into()),
            idle_timeout: session::IDLE_TIMEOUT,
        }))
    }

    /// Makes `identity` tell this gateway about sessions starting and
    /// ending, recorded in `audit` first (once, at start; slice 3.5).
    pub fn hear(&self, identity: &Identity, audit: kizuna_module_audit::Audit) {
        identity.listen(crate::audit::Audited::new(self.sessions().clone(), audit));
    }

    /// The same gateway with other heartbeat timing (tests).
    #[cfg(test)]
    #[must_use]
    pub fn with_timing(self, heartbeat: Duration, idle_timeout: Duration) -> Self {
        let inner = Arc::try_unwrap(self.0).unwrap_or_else(|_| panic!("timing is set first"));
        Self(Arc::new(Inner {
            heartbeat,
            idle_timeout,
            ..inner
        }))
    }

    #[must_use]
    pub fn policy(&self) -> &Policy {
        &self.0.policy
    }

    /// The open sessions.
    #[must_use]
    pub fn sessions(&self) -> &Sessions {
        &self.0.sessions
    }

    /// Everyone's presence here (slice 8.1).
    #[must_use]
    pub fn presence(&self) -> &presence::Presence {
        &self.0.presence
    }

    /// The client's address (the configured proxy header, else the peer).
    #[must_use]
    pub fn client_ip(&self, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
        limits::client_ip(peer, headers, self.0.client_ip_header.as_deref())
    }
}

/// Who the `Hello` says is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// No session token: a signed-out app.
    SignedOut,
    /// The person behind a live session.
    Person(Resolved),
    /// The token no longer works: tell the app to sign in again.
    Ended(SignedOutReason),
    /// Can't check it now: try again shortly.
    Unavailable,
}

/// Checks `token` (empty: signed out).
pub async fn sign_in(identity: &Identity, token: &[u8]) -> SignIn {
    if token.is_empty() {
        return SignIn::SignedOut;
    }
    // Tokens are ASCII; anything else can't be one of ours.
    let Ok(token) = std::str::from_utf8(token) else {
        return SignIn::Ended(SignedOutReason::Unknown);
    };
    let checked = tokio::time::timeout(SESSION_CHECK_TIMEOUT, identity.resolve(token)).await;
    match checked {
        Ok(Ok(resolved)) => SignIn::Person(resolved),
        Ok(Err(kizuna_module_identity::Error::Unauthenticated(end))) => {
            SignIn::Ended(registry::reason_of(end))
        }
        Ok(Err(kizuna_module_identity::Error::AccountDisabled)) => {
            SignIn::Ended(SignedOutReason::AccountDisabled)
        }
        Ok(Err(err)) => {
            tracing::error!(error = %err, "session check failed");
            SignIn::Unavailable
        }
        Err(_) => {
            tracing::error!("session check timed out");
            SignIn::Unavailable
        }
    }
}

/// The answer to one `Hello`.
#[derive(Debug, Clone, PartialEq)]
pub enum Admission {
    Welcome(Welcome),
    UpdateRequired(UpdateRequired),
    /// Close the socket with this code and reason (no frame).
    Refused(u16, &'static str),
}

impl Admission {
    fn outcome(&self) -> &'static str {
        match self {
            Self::Welcome(_) => "welcome",
            Self::UpdateRequired(_) => "update_required",
            Self::Refused(..) => "refused",
        }
    }
}

/// Decides how to answer `hello`, sent in a frame of protocol `protocol`.
/// A `Welcome` has no session id yet: the session gets one as it starts.
#[must_use]
pub fn admit(policy: &Policy, protocol: u32, hello: &Hello) -> Admission {
    let update = || {
        Admission::UpdateRequired(UpdateRequired {
            min_client_version: policy.min_client_version.to_string(),
            release_url: policy.release_url.clone(),
            protocol: PROTOCOL,
        })
    };
    match protocol.cmp(&PROTOCOL) {
        Ordering::Greater => {
            return Admission::Refused(close_code::PROTOCOL, "this server is older than the app");
        }
        Ordering::Less => return update(),
        Ordering::Equal => {}
    }
    let Ok(version) = semver::Version::parse(&hello.client_version) else {
        return Admission::Refused(close_code::POLICY, "client_version is not a version");
    };
    // A pre-release build (0.2.0-dev.3) counts as its release (0.2.0).
    let release = semver::Version::new(version.major, version.minor, version.patch);
    if release < policy.min_client_version {
        return update();
    }
    Admission::Welcome(Welcome {
        protocol: PROTOCOL,
        server_version: kizuna_build_info::LONG_VERSION.to_owned(),
        min_client_version: policy.min_client_version.to_string(),
        heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        session_id: Vec::new(),
        // Set as the session starts: resumed, or asked to and couldn't.
        resync: false,
        principal_id: Vec::new(),
        resume_token: Vec::new(),
        resumed: false,
    })
}

/// `GET /ws`: per-IP limits, then the upgrade and the handshake.
pub async fn upgrade(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let gw = state.gateway.clone();
    let ip = gw.client_ip(peer, &headers);
    if let Err(wait) = gw.0.ip.connect(ip) {
        metrics::rate_limited("ip_connects");
        return too_many(
            wait,
            "Too many new connections from your address. Try again shortly.",
        );
    }
    if gw.sessions().count_from(ip) >= gw.0.ip_max_sessions {
        metrics::rate_limited("ip_sessions");
        return too_many(
            IP_SESSIONS_RETRY,
            "Too many open sessions from your address.",
        );
    }
    let limit = MAX_FRAME_BYTES;
    ws.max_message_size(limit)
        .max_frame_size(limit)
        // Small buffers: thousands of mostly idle sessions on a small node
        // (the defaults are 128 KiB each way per socket). Reads grow as a
        // big frame needs; writes go out at once; a client that stops
        // reading is cut off past two frames' worth.
        .read_buffer_size(READ_BUFFER)
        .write_buffer_size(0)
        .max_write_buffer_size(2 * limit)
        .on_upgrade(move |socket| handshake(socket, state, ip))
}

/// Each socket's read buffer to start with.
const READ_BUFFER: usize = 4 * 1024;

fn too_many(wait: Duration, message: &'static str) -> Response {
    let secs = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, secs.max(1).to_string())],
        message,
    )
        .into_response()
}

fn reconnect(after_ms: u32) -> Frame {
    frame(Body::Control(Control {
        action: Some(control::Action::Reconnect(Reconnect { after_ms })),
    }))
}

async fn handshake(mut socket: WebSocket, state: AppState, ip: IpAddr) {
    let gw = state.gateway.clone();
    if state.shutdown.is_stopping() {
        reply(&mut socket, reconnect(DRAINING_RETRY_MS)).await;
        close(socket, close_code::AWAY, "draining").await;
        metrics::handshake("draining");
        return;
    }
    if gw.sessions().len() >= gw.0.max_sessions {
        reply(&mut socket, reconnect(FULL_RETRY_MS)).await;
        close(socket, close_code::AGAIN, "full").await;
        metrics::handshake("full");
        return;
    }
    let first = match tokio::time::timeout(HELLO_TIMEOUT, first_frame(&mut socket)).await {
        Err(_) => {
            close(socket, close_code::POLICY, "no hello").await;
            metrics::handshake("timeout");
            return;
        }
        Ok(Err((code, reason))) => {
            close(socket, code, reason).await;
            metrics::handshake("refused");
            return;
        }
        Ok(Ok(frame)) => frame,
    };
    let protocol = first.v;
    let Some(Body::Hello(hello)) = first.body else {
        close(socket, close_code::PROTOCOL, "expected hello").await;
        metrics::handshake("refused");
        return;
    };
    // Deciding is the handler: a panic fails this socket only.
    let decided =
        kizuna_kernel::handler::run("ws.hello", async { admit(gw.policy(), protocol, &hello) })
            .await;
    let admission = match decided {
        Ok(admission) => admission,
        Err(panicked) => {
            tracing::error!(error = %panicked, "ws handshake panicked");
            close(socket, close_code::ERROR, "internal error").await;
            metrics::handshake("panicked");
            return;
        }
    };
    let device = hello.device.unwrap_or_default();
    let (version, platform) = (
        truncated(&hello.client_version),
        truncated(&device.platform),
    );
    tracing::info!(
        outcome = admission.outcome(),
        protocol,
        client_version = %version,
        platform = %platform,
        channel = %truncated(&device.channel),
        "ws handshake"
    );
    if !matches!(admission, Admission::Welcome(_)) {
        metrics::handshake(admission.outcome());
    }
    match admission {
        Admission::Welcome(mut welcome) => {
            let caller = match sign_in(&state.identity, &hello.session_token).await {
                SignIn::SignedOut => None,
                SignIn::Person(resolved) => {
                    // Its place follows where it connects from (slice 3.7),
                    // off the handshake's path.
                    let identity = state.identity.clone();
                    tokio::spawn(async move {
                        if let Err(err) = identity.seen_at(resolved.session_id, ip).await {
                            tracing::warn!(error = %err, "session place not updated");
                        }
                    });
                    Some(Caller {
                        principal: resolved.principal_id,
                        session: resolved.session_id,
                    })
                }
                SignIn::Ended(reason) => {
                    let control = Control {
                        action: Some(control::Action::SignedOut(SignedOut {
                            reason: reason.into(),
                        })),
                    };
                    reply(&mut socket, frame(Body::Control(control))).await;
                    close(socket, close_code::POLICY, "signed out").await;
                    tracing::info!(reason = reason.as_str_name(), "ws handshake: signed out");
                    metrics::handshake("signed_out");
                    return;
                }
                SignIn::Unavailable => {
                    reply(&mut socket, reconnect(UNAVAILABLE_RETRY_MS)).await;
                    close(socket, close_code::AGAIN, "try again").await;
                    metrics::handshake("unavailable");
                    return;
                }
            };
            metrics::handshake("welcome");
            let resumed = match caller {
                Some(c) if !hello.resume_token.is_empty() => {
                    let back = gw.sessions().resume(
                        &hello.resume_token,
                        hello.last_session_seq,
                        c,
                        ip,
                        version,
                        platform,
                    );
                    metrics::resumed(if back.is_some() { "resumed" } else { "resync" });
                    welcome.resumed = back.is_some();
                    welcome.resync = back.is_none();
                    back
                }
                _ => None,
            };
            let (registered, signals) = match resumed {
                Some(back) => back,
                None => gw.sessions().register(ip, version, platform, caller),
            };
            let id = registered.id();
            welcome.session_id = id.as_bytes().to_vec();
            welcome.resume_token = registered.resume_token();
            let welcome_resumed = welcome.resumed;
            welcome.principal_id = caller
                .map(|c| c.principal.as_bytes().to_vec())
                .unwrap_or_default();
            reply(&mut socket, frame(Body::Welcome(welcome))).await;
            match caller {
                Some(c) => tracing::info!(
                    session = %id,
                    principal = %c.principal,
                    resumed = welcome_resumed,
                    "session opened"
                ),
                None => tracing::info!(session = %id, "session opened (signed out)"),
            }
            if let Some(c) = caller {
                gw.presence().connections_changed(c.principal);
            }
            let started = tokio::time::Instant::now();
            let reason = session::run(
                socket,
                session::Context {
                    heartbeat: gw.0.heartbeat,
                    idle_timeout: gw.0.idle_timeout,
                    stopping: state.shutdown.stopping(),
                    signals,
                    commands: commands::Commands {
                        caller,
                        identity: state.identity.clone(),
                        sessions: gw.sessions().clone(),
                        presence: gw.presence().clone(),
                        workspaces: state.workspaces.clone(),
                        connection: registered.id(),
                        ip,
                        joins: gw.0.joins.clone(),
                    },
                },
            )
            .await;
            tracing::info!(
                session = %id,
                reason,
                secs = started.elapsed().as_secs(),
                "session closed"
            );
            // The connection went but the app may come back (2.4): keep
            // the session for a resume. Ended for good otherwise.
            if matches!(reason, "client" | "idle" | "killed" | "operator") {
                registered.detach();
            } else {
                drop(registered);
            }
            if let Some(c) = caller {
                gw.presence().connections_changed(c.principal);
            }
        }
        Admission::UpdateRequired(update) => {
            let control = Control {
                action: Some(control::Action::UpdateRequired(update)),
            };
            reply(&mut socket, frame(Body::Control(control))).await;
            close(socket, close_code::POLICY, "update required").await;
        }
        Admission::Refused(code, reason) => close(socket, code, reason).await,
    }
}

/// The first data frame, decoded; pings and pongs are skipped.
async fn first_frame(socket: &mut WebSocket) -> Result<Frame, (u16, &'static str)> {
    loop {
        match socket.recv().await {
            None | Some(Err(_)) | Some(Ok(Message::Close(_))) => {
                return Err((close_code::AWAY, "closed before hello"));
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            Some(Ok(Message::Text(_))) => {
                return Err((close_code::UNSUPPORTED, "frames are binary protobuf"));
            }
            Some(Ok(Message::Binary(bytes))) => {
                return decode(&bytes).map_err(|_| (close_code::PROTOCOL, "malformed frame"));
            }
        }
    }
}

async fn reply(socket: &mut WebSocket, frame: Frame) {
    let _ = socket.send(Message::Binary(encode(&frame).into())).await;
}

async fn close(mut socket: WebSocket, code: u16, reason: &'static str) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        })))
        .await;
}

/// `s`, cut to `max` characters (client-supplied text in logs).
fn truncated_to(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((at, _)) => &s[..at],
        None => s,
    }
}

fn truncated(s: &str) -> &str {
    truncated_to(s, MAX_VERSION_LEN)
}

#[cfg(test)]
mod tests;
