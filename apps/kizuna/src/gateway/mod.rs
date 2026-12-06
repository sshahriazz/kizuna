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
pub mod limits;
pub mod metrics;
pub mod registry;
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
    sessions: Sessions,
    heartbeat: Duration,
    idle_timeout: Duration,
}

impl Gateway {
    #[must_use]
    pub fn new(policy: Policy, config: &kizuna_config::GatewayConfig) -> Self {
        metrics::init();
        Self(Arc::new(Inner {
            policy,
            max_sessions: config.max_sessions as usize,
            ip_max_sessions: config.ip_max_sessions as usize,
            client_ip_header: config.client_ip_header.clone(),
            ip: IpLimits::new(config.ip_connects_per_minute, config.ip_connect_burst),
            sessions: Sessions::default(),
            heartbeat: Duration::from_millis(HEARTBEAT_INTERVAL_MS.into()),
            idle_timeout: session::IDLE_TIMEOUT,
        }))
    }

    /// Makes `identity` tell this gateway about sessions starting and
    /// ending (once, at start).
    pub fn hear(&self, identity: &Identity) {
        identity.listen(Arc::new(self.sessions().clone()));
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
        // Nothing to resume from yet (replay buffers come with events).
        resync: true,
        principal_id: Vec::new(),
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
                SignIn::Person(resolved) => Some(Caller {
                    principal: resolved.principal_id,
                    session: resolved.session_id,
                }),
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
            let (registered, signals) = gw.sessions().register(ip, version, platform, caller);
            let id = registered.id();
            welcome.session_id = id.as_bytes().to_vec();
            welcome.principal_id = caller
                .map(|c| c.principal.as_bytes().to_vec())
                .unwrap_or_default();
            reply(&mut socket, frame(Body::Welcome(welcome))).await;
            match caller {
                Some(c) => {
                    tracing::info!(session = %id, principal = %c.principal, "session opened")
                }
                None => tracing::info!(session = %id, "session opened (signed out)"),
            }
            let started = tokio::time::Instant::now();
            let reason = session::run(
                socket,
                session::Context {
                    heartbeat: gw.0.heartbeat,
                    idle_timeout: gw.0.idle_timeout,
                    stopping: state.shutdown.stopping(),
                    signals,
                    commands: session::Commands {
                        caller,
                        identity: state.identity.clone(),
                        sessions: gw.sessions().clone(),
                        workspaces: state.workspaces.clone(),
                        connection: registered.id(),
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
            drop(registered);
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
mod tests {
    use super::*;

    fn policy(min: &str) -> Policy {
        Policy {
            min_client_version: semver::Version::parse(min).unwrap(),
            release_url: "https://example.com/releases".to_owned(),
        }
    }

    fn hello(version: &str) -> Hello {
        Hello {
            client_version: version.to_owned(),
            ..Hello::default()
        }
    }

    #[test]
    fn a_current_app_is_welcomed_with_the_servers_terms() {
        let Admission::Welcome(w) = admit(&policy("0.2.0"), PROTOCOL, &hello("0.2.0")) else {
            panic!("welcomed");
        };
        assert_eq!(w.protocol, PROTOCOL);
        assert_eq!(w.min_client_version, "0.2.0");
        assert_eq!(w.heartbeat_interval_ms, HEARTBEAT_INTERVAL_MS);
        assert_eq!(w.server_version, kizuna_build_info::LONG_VERSION);
        assert!(matches!(
            admit(&policy("0.2.0"), PROTOCOL, &hello("1.0.0")),
            Admission::Welcome(_)
        ));
    }

    #[test]
    fn an_old_app_or_old_protocol_must_update() {
        let expected = Admission::UpdateRequired(UpdateRequired {
            min_client_version: "0.2.0".to_owned(),
            release_url: "https://example.com/releases".to_owned(),
            protocol: PROTOCOL,
        });
        assert_eq!(admit(&policy("0.2.0"), PROTOCOL, &hello("0.1.9")), expected);
        // A dev build of an older release is older; of the minimum, it's fine.
        assert_eq!(
            admit(&policy("0.2.0"), PROTOCOL, &hello("0.1.9-dev.4")),
            expected
        );
        assert!(matches!(
            admit(&policy("0.2.0"), PROTOCOL, &hello("0.2.0-dev.3")),
            Admission::Welcome(_)
        ));
        if let Some(older) = PROTOCOL.checked_sub(1) {
            assert_eq!(admit(&policy("0.2.0"), older, &hello("9.0.0")), expected);
        }
    }

    #[test]
    fn a_newer_protocol_or_a_bad_version_is_refused() {
        assert_eq!(
            admit(&policy("0.1.0"), PROTOCOL + 1, &hello("0.1.0")),
            Admission::Refused(close_code::PROTOCOL, "this server is older than the app")
        );
        for bad in ["", "1", "v0.1.0", "latest"] {
            assert!(
                matches!(
                    admit(&policy("0.1.0"), PROTOCOL, &hello(bad)),
                    Admission::Refused(close_code::POLICY, _)
                ),
                "{bad:?}"
            );
        }
    }

    /// Over a real socket: the router, the upgrade, the handshake and the
    /// session.
    mod socket {
        use futures_util::{SinkExt as _, StreamExt as _};
        use kizuna_config::GatewayConfig;
        use kizuna_contract_envelope::v1::reply;
        use kizuna_contract_envelope::{Command, Device, ErrorCode, Heartbeat, Reply, WS_PATH};
        use kizuna_health::Monitor;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

        use super::*;

        type Client = tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >;

        fn config() -> GatewayConfig {
            GatewayConfig {
                max_sessions: 100,
                ip_connects_per_minute: 600,
                ip_connect_burst: 100,
                ip_max_sessions: 100,
                client_ip_header: None,
            }
        }

        struct Node {
            url: String,
            shutdown: kizuna_kernel::Shutdown,
            gateway: Gateway,
        }

        /// Serves the real router on a spare port.
        async fn serve_with(min: &str, config: GatewayConfig, timing: Option<(u64, u64)>) -> Node {
            let mut state = AppState::basic(Monitor::new(Vec::new(), Duration::from_secs(1)));
            let mut gateway = Gateway::new(policy(min), &config);
            if let Some((beat, idle)) = timing {
                gateway =
                    gateway.with_timing(Duration::from_millis(beat), Duration::from_millis(idle));
            }
            state.gateway = gateway.clone();
            let shutdown = state.shutdown.clone();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}{WS_PATH}", listener.local_addr().unwrap());
            let app =
                crate::http::router(state).into_make_service_with_connect_info::<SocketAddr>();
            tokio::spawn(axum::serve(listener, app).into_future());
            Node {
                url,
                shutdown,
                gateway,
            }
        }

        async fn serve(min: &str) -> Node {
            serve_with(min, config(), None).await
        }

        async fn connect(url: &str) -> Client {
            tokio_tungstenite::connect_async(url).await.unwrap().0
        }

        async fn send(ws: &mut Client, f: &Frame) {
            ws.send(WsMessage::Binary(encode(f).into())).await.unwrap();
        }

        /// A signed-out app's hello.
        async fn send_hello(ws: &mut Client, v: u32, version: &str) {
            send_hello_as(ws, v, version, b"").await;
        }

        async fn send_hello_as(ws: &mut Client, v: u32, version: &str, token: &[u8]) {
            let mut f = frame(Body::Hello(Hello {
                client_version: version.to_owned(),
                device: Some(Device {
                    platform: "macos".into(),
                    os_version: "26.2".into(),
                    channel: "dev".into(),
                }),
                session_token: token.to_vec(),
                ..Hello::default()
            }));
            f.v = v;
            send(ws, &f).await;
        }

        fn signed_out(bodies: &[Body]) -> Option<SignedOutReason> {
            bodies.iter().find_map(|b| match b {
                Body::Control(Control {
                    action: Some(control::Action::SignedOut(s)),
                }) => Some(s.reason()),
                _ => None,
            })
        }

        #[tokio::test]
        async fn a_signed_out_app_may_connect_and_ping() {
            let node = serve("0.1.0").await;
            let (mut ws, w) = open(&node.url).await;
            assert!(w.principal_id.is_empty(), "nobody signed in");
            assert_eq!(node.gateway.sessions().list()[0].principal, None);
            send(&mut ws, &command(1, "gateway.ping")).await;
            assert!(matches!(
                next_reply(&mut ws).await.result,
                Some(reply::Result::Ok(_))
            ));
        }

        #[tokio::test]
        async fn a_token_that_isnt_ours_is_told_to_sign_in_again() {
            let node = serve("0.1.0").await;
            let mut ws = connect(&node.url).await;
            send_hello_as(&mut ws, PROTOCOL, "0.1.0", b"never-logged").await;
            let (bodies, code) = rest(&mut ws).await;
            assert_eq!(signed_out(&bodies), Some(SignedOutReason::Unknown));
            assert_eq!(code, Some(CloseCode::Policy));
            assert_eq!(node.gateway.sessions().len(), 0);
        }

        #[tokio::test]
        async fn a_session_that_cant_be_checked_is_asked_to_come_back() {
            // Well-formed, so it needs the database, which isn't there.
            let node = serve("0.1.0").await;
            let mut ws = connect(&node.url).await;
            let token = format!("kzs_{}", "A".repeat(43));
            send_hello_as(&mut ws, PROTOCOL, "0.1.0", token.as_bytes()).await;
            let (bodies, code) = rest(&mut ws).await;
            assert!(
                matches!(
                    bodies.as_slice(),
                    [Body::Control(Control {
                        action: Some(control::Action::Reconnect(Reconnect {
                            after_ms: UNAVAILABLE_RETRY_MS
                        }))
                    })]
                ),
                "{bodies:?}"
            );
            assert_eq!(code, Some(CloseCode::Again));
        }

        /// A node with a real database (`KIZUNA_TEST_DATABASE_URL`, as the
        /// identity module's tests) and the fake identity server; `None`
        /// without that variable.
        struct DbNode {
            url: String,
            identity: kizuna_module_identity::Identity,
            gateway: Gateway,
            pool: sqlx::PgPool,
            admin: sqlx::postgres::PgConnectOptions,
            name: String,
            /// With a real SpiceDB ([`DbNode::start_with_spicedb`]): its
            /// access, whose relay the test runs, and what keeps it alive.
            authz: Option<(
                kizuna_module_access::Access,
                kizuna_contract_authz::testing::TestSpiceDb,
                kizuna_kernel::Kernel,
            )>,
        }

        impl DbNode {
            async fn start() -> Option<Self> {
                Self::start_with(false, false).await
            }

            /// As [`DbNode::start`], with permissions answered by a real
            /// SpiceDB (`spicedb serve-testing`); `None` without one.
            async fn start_with_spicedb() -> Option<Self> {
                Self::start_with(true, false).await
            }

            /// As [`DbNode::start_with_spicedb`], sealing messages with
            /// data keys under an in-memory KEK (OpenBao's stand-in).
            async fn start_for_messages() -> Option<Self> {
                Self::start_with(true, true).await
            }

            async fn start_with(real_authz: bool, keys: bool) -> Option<Self> {
                use sqlx::{ConnectOptions as _, Executor as _};
                let Ok(url) = std::env::var("KIZUNA_TEST_DATABASE_URL") else {
                    eprintln!("KIZUNA_TEST_DATABASE_URL not set: skipping");
                    return None;
                };
                let spicedb = if real_authz {
                    Some(kizuna_contract_authz::testing::TestSpiceDb::start().await?)
                } else {
                    None
                };
                let admin: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
                let name = format!("kizuna_test_{}", uuid::Uuid::now_v7().simple());
                let mut conn = admin.connect().await.unwrap();
                conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
                    .await
                    .unwrap();
                let pool = sqlx::postgres::PgPoolOptions::new()
                    .connect_with(admin.clone().database(&name))
                    .await
                    .unwrap();
                kizuna_module_identity::migrate(&pool).await.unwrap();
                kizuna_module_access::migrate(&pool).await.unwrap();
                kizuna_module_directory::migrate(&pool).await.unwrap();
                kizuna_module_conversation::migrate(&pool).await.unwrap();
                kizuna_module_crypto::migrate(&pool).await.unwrap();
                kizuna_module_messaging::migrate(&pool).await.unwrap();
                kizuna_module_infra::migrate(&pool).await.unwrap();
                let identity = kizuna_module_identity::Identity::new(
                    pool.clone(),
                    std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
                    kizuna_module_identity::Settings {
                        issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                        client_id: "test".into(),
                    },
                );
                let mut state = AppState::basic(Monitor::new(Vec::new(), Duration::from_secs(1)));
                state.identity = identity.clone();
                let authz = match spicedb {
                    Some(spicedb) => {
                        let kernel = kizuna_kernel::Kernel::start();
                        let clients = kizuna_contract_authz::Clients::new(
                            spicedb.channel(),
                            kizuna_contract_authz::Bearer::new("gateway").unwrap(),
                        );
                        let breaker = kernel.breaker(
                            "spicedb",
                            kizuna_kernel::BreakerConfig {
                                failures_to_open: 1_000,
                                ..kizuna_kernel::BreakerConfig::default()
                            },
                        );
                        let client = kizuna_module_access::SpiceDb::new(clients, breaker);
                        client.write_schema().await.unwrap();
                        let access = kizuna_module_access::Access::new(
                            pool.clone(),
                            client,
                            kizuna_module_access::CacheConfig::default(),
                        );
                        access.seed().await.unwrap();
                        Some((access, spicedb, kernel))
                    }
                    None => None,
                };
                let access = authz.as_ref().map_or_else(
                    || crate::authz::access_without_spicedb(pool.clone()),
                    |(access, _, _)| access.clone(),
                );
                state.workspaces = crate::workspaces::Workspaces::new(
                    pool.clone(),
                    identity.clone(),
                    access,
                    kizuna_config::DirectoryConfig {
                        workspace_creation: kizuna_config::WorkspaceCreation::Admins,
                        data_region: "main".into(),
                    },
                )
                .with_keys(keys.then(|| {
                    kizuna_module_crypto::Keys::new(
                        pool.clone(),
                        std::sync::Arc::new(kizuna_module_crypto::testing::FakeKek::new()),
                        kizuna_module_crypto::KeyCacheConfig::default(),
                    )
                }));
                let gateway = state.gateway.clone();
                gateway.hear(&identity);
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let url = format!("ws://{}{WS_PATH}", listener.local_addr().unwrap());
                let app =
                    crate::http::router(state).into_make_service_with_connect_info::<SocketAddr>();
                tokio::spawn(axum::serve(listener, app).into_future());
                Some(Self {
                    url,
                    identity,
                    gateway,
                    pool,
                    admin,
                    name,
                    authz,
                })
            }

            /// Runs the relay until SpiceDB has every committed change.
            async fn relay_all(&self) {
                let (access, _, _) = self.authz.as_ref().expect("a node with SpiceDB");
                let mut relay = access.relay();
                for _ in 0..200 {
                    relay.run_once().await.unwrap();
                    if access.status().await.unwrap().pending == 0 {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                panic!("the relay didn't finish");
            }

            async fn sign_in(&self, who: &str, device: &str) -> kizuna_module_identity::NewSession {
                self.sign_in_with(&format!("fake:{who}:{who}@example.com"), device)
                    .await
            }

            /// Signs in as a server admin (the `kizuna_admin` role).
            async fn sign_in_admin(
                &self,
                who: &str,
                device: &str,
            ) -> kizuna_module_identity::NewSession {
                self.sign_in_with(
                    &format!("fake:{who}:{who}@example.com:kizuna_admin"),
                    device,
                )
                .await
            }

            async fn sign_in_with(
                &self,
                token: &str,
                device: &str,
            ) -> kizuna_module_identity::NewSession {
                let mut info = kizuna_contract_identity_device();
                info.name = device.to_owned();
                self.identity.exchange(token, &info).await.unwrap()
            }

            /// A connection signed in with `token`, past its `Welcome`.
            async fn open_as(&self, token: &str) -> (Client, Welcome) {
                let mut ws = connect(&self.url).await;
                send_hello_as(&mut ws, PROTOCOL, "0.1.0", token.as_bytes()).await;
                match next(&mut ws).await {
                    Some(Body::Welcome(w)) => (ws, w),
                    other => panic!("welcome, got {other:?}"),
                }
            }

            async fn stop(self) {
                use sqlx::{ConnectOptions as _, Executor as _};
                self.pool.close().await;
                let mut conn = self.admin.connect().await.unwrap();
                conn.execute(sqlx::AssertSqlSafe(format!(
                    "DROP DATABASE {} WITH (FORCE)",
                    self.name
                )))
                .await
                .unwrap();
            }
        }

        /// Sign in over HTTP, connect with the session, sign out, and be
        /// told so on the next connect.
        #[tokio::test]
        async fn a_signed_in_app_is_welcomed_as_its_person_until_it_signs_out() {
            let Some(node) = DbNode::start().await else {
                return;
            };
            let session = node.sign_in("gw", "Test Mac").await;
            let (ws, w) = node.open_as(&session.token).await;
            assert_eq!(
                w.principal_id,
                uuid::Uuid::parse_str(&session.principal.id)
                    .unwrap()
                    .as_bytes()
            );
            assert_eq!(
                node.gateway.sessions().list()[0].principal.as_deref(),
                Some(session.principal.id.as_str())
            );

            // Signing out (over HTTP, or anywhere) closes its connections.
            node.identity.sign_out(session.session_id).await.unwrap();
            let mut ws = ws;
            let (bodies, code) = rest(&mut ws).await;
            assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
            assert_eq!(code, Some(CloseCode::Policy));

            let mut ws = connect(&node.url).await;
            send_hello_as(&mut ws, PROTOCOL, "0.1.0", session.token.as_bytes()).await;
            let (bodies, _) = rest(&mut ws).await;
            assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
            node.stop().await;
        }

        fn identity_command(req_id: u64, kind: &str, payload: Vec<u8>) -> Frame {
            frame(Body::Command(Command {
                req_id,
                r#type: kind.to_owned(),
                payload,
                ..Command::default()
            }))
        }

        /// The next event, skipping heartbeats.
        async fn next_event(ws: &mut Client) -> kizuna_contract_envelope::Event {
            loop {
                match next(ws).await {
                    Some(Body::Event(e)) => return e,
                    Some(Body::Heartbeat(_)) => {}
                    other => panic!("event, got {other:?}"),
                }
            }
        }

        /// A reply and an event, in whichever order they come.
        async fn reply_and_event(ws: &mut Client) -> (Reply, kizuna_contract_envelope::Event) {
            let (mut reply, mut event) = (None, None);
            while reply.is_none() || event.is_none() {
                match next(ws).await {
                    Some(Body::Reply(r)) => reply = Some(r),
                    Some(Body::Event(e)) => event = Some(e),
                    Some(Body::Heartbeat(_)) => {}
                    other => panic!("a reply and an event, got {other:?}"),
                }
            }
            (reply.unwrap(), event.unwrap())
        }

        /// Slice 4.1's done-check: a server admin creates a workspace and
        /// their other devices hear of it at once; with the default
        /// setting everyone else is refused; the list shows it.
        #[tokio::test]
        async fn an_invite_is_previewed_signed_out_and_accepted_signed_in() {
            use kizuna_contract_directory::invites::{InviteError, InviteErrorCode, InvitePreview};
            use kizuna_contract_directory::{self as directory, Message as _};
            let Some(node) = DbNode::start().await else {
                return;
            };
            let ada = node.sign_in_admin("ada", "Ada's Mac").await;
            let mac = node.sign_in("bo", "Bo's Mac").await;
            let pc = node.sign_in("bo", "Bo's PC").await;
            let (mut as_ada, _) = node.open_as(&ada.token).await;
            let (mut on_mac, _) = node.open_as(&mac.token).await;
            let (mut on_pc, _) = node.open_as(&pc.token).await;
            send(
                &mut as_ada,
                &identity_command(
                    1,
                    directory::CREATE_WORKSPACE,
                    directory::CreateWorkspace {
                        name: "Book club".into(),
                        kind: directory::Kind::Community.into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("the workspace")
            };
            let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
            let ws = uuid::Uuid::from_slice(&made.id).unwrap();
            let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
            // The invite (making one needs SpiceDB, covered in workspaces).
            kizuna_module_directory::Directory::new(node.pool.clone())
                .create_invite(&kizuna_module_directory::NewInvite {
                    code: "8XK2PQ7M4D9R",
                    workspace: ws,
                    by: ada_id,
                    expires_in_s: Some(3_600),
                    max_uses: Some(5),
                })
                .await
                .unwrap()
                .expect("made");

            // Signed out, over HTTP: where it leads.
            let base = node.url.replace("ws://", "http://").replace(WS_PATH, "");
            let http = reqwest::Client::new();
            let got = http
                .get(directory::invites::preview_url(&base, "8xk2-pq7m-4d9r"))
                .send()
                .await
                .unwrap();
            assert_eq!(got.status(), 200);
            let preview: InvitePreview = got.json().await.unwrap();
            assert_eq!(preview.workspace_name, "Book club");
            assert_eq!(preview.workspace_kind, "community");
            assert_eq!(preview.member_count, 1);
            assert!(!preview.inviter.is_empty());
            assert!(preview.expires_at_ms.is_some() && preview.problem.is_none());
            let unknown = http
                .get(directory::invites::preview_url(&base, "ZZZZZZZZZZZZ"))
                .send()
                .await
                .unwrap();
            assert_eq!(unknown.status(), 404);
            let why: InviteError = unknown.json().await.unwrap();
            assert_eq!(why.code, InviteErrorCode::Unknown);

            let accept = |req_id: u64, code: &str| {
                identity_command(
                    req_id,
                    directory::ACCEPT_INVITE,
                    directory::AcceptInvite { code: code.into() }.encode_to_vec(),
                )
            };
            // Joining needs a signed-in person.
            let (mut nobody, _) = open(&node.url).await;
            send(&mut nobody, &accept(1, "8XK2PQ7M4D9R")).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut nobody).await.result else {
                panic!("refused")
            };
            assert_eq!(e.code(), ErrorCode::Unauthenticated);
            send(&mut on_mac, &accept(2, "not a code")).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
                panic!("refused")
            };
            assert_eq!(e.code(), ErrorCode::Invalid);

            // Bo joins on his Mac; his PC hears of it.
            send(&mut on_mac, &accept(3, "8XK2-PQ7M-4D9R")).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
                panic!("joined")
            };
            assert_eq!(any.type_url, directory::WORKSPACE_TYPE);
            let joined = directory::Workspace::decode(any.value.as_slice()).unwrap();
            assert_eq!(
                (joined.name.as_str(), joined.member_count),
                ("Book club", 2)
            );
            let heard = next_event(&mut on_pc).await;
            assert_eq!(heard.r#type, directory::MEMBER_JOINED);
            let heard = directory::MemberJoined::decode(heard.payload.as_slice()).unwrap();
            assert_eq!(heard.workspace.as_ref(), Some(&joined));
            send(
                &mut on_pc,
                &identity_command(4, directory::FETCH_MY_WORKSPACES, Vec::new()),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
                panic!("Bo's list")
            };
            let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
            assert_eq!(mine.workspaces, vec![joined]);
            node.stop().await;
        }

        /// Slice 5.1's done-check: a team member creates a channel and every
        /// other member hears of it live, on every connection but the one
        /// that made it; a category reaches everyone too; someone outside
        /// can't fetch the list; the list shows the new channel.
        #[tokio::test]
        async fn a_new_channel_reaches_every_member_live() {
            use kizuna_contract_conversation::{self as conv, Message as _};
            use kizuna_contract_directory as directory;
            let Some(node) = DbNode::start_with_spicedb().await else {
                return;
            };
            let ada = node.sign_in_admin("ada", "Ada's Mac").await;
            let mac = node.sign_in("bo", "Bo's Mac").await;
            let pc = node.sign_in("bo", "Bo's PC").await;
            let cy = node.sign_in("cy", "Cy's Mac").await;
            let (mut as_ada, _) = node.open_as(&ada.token).await;
            let (mut on_mac, _) = node.open_as(&mac.token).await;
            let (mut on_pc, _) = node.open_as(&pc.token).await;
            let (mut as_cy, _) = node.open_as(&cy.token).await;

            // Ada makes a team; Bo joins it with an invite.
            send(
                &mut as_ada,
                &identity_command(
                    1,
                    directory::CREATE_WORKSPACE,
                    directory::CreateWorkspace {
                        name: "Studio".into(),
                        kind: directory::Kind::Team.into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("the workspace")
            };
            let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
            assert_eq!(made.visibility(), directory::Visibility::Private);
            let ws = uuid::Uuid::from_slice(&made.id).unwrap();
            kizuna_module_directory::Directory::new(node.pool.clone())
                .create_invite(&kizuna_module_directory::NewInvite {
                    code: "8XK2PQ7M4D9R",
                    workspace: ws,
                    by: uuid::Uuid::parse_str(&ada.principal.id).unwrap(),
                    expires_in_s: Some(3_600),
                    max_uses: Some(5),
                })
                .await
                .unwrap()
                .expect("made");
            send(
                &mut on_mac,
                &identity_command(
                    2,
                    directory::ACCEPT_INVITE,
                    directory::AcceptInvite {
                        code: "8XK2PQ7M4D9R".into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            assert!(matches!(
                next_reply(&mut on_mac).await.result,
                Some(reply::Result::Ok(_))
            ));
            assert_eq!(
                next_event(&mut on_pc).await.r#type,
                directory::MEMBER_JOINED
            );
            node.relay_all().await;

            let fetch = |req_id: u64| {
                identity_command(
                    req_id,
                    conv::FETCH_CHANNELS,
                    conv::FetchChannels {
                        workspace_id: made.id.clone(),
                    }
                    .encode_to_vec(),
                )
            };
            // Someone outside can't see the list.
            send(&mut as_cy, &fetch(3)).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message.as_str()),
                (ErrorCode::Forbidden, conv::NOT_A_MEMBER)
            );

            // Bo (a team member) makes #plans on his Mac.
            send(
                &mut on_mac,
                &identity_command(
                    4,
                    conv::CREATE_CHANNEL,
                    conv::CreateChannel {
                        workspace_id: made.id.clone(),
                        name: "plans".into(),
                        topic: "What's next".into(),
                        ..conv::CreateChannel::default()
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
                panic!("the channel")
            };
            assert_eq!(any.type_url, conv::CHANNEL_TYPE);
            let plans = conv::Channel::decode(any.value.as_slice()).unwrap();
            assert_eq!(
                (
                    plans.name.as_str(),
                    plans.topic.as_str(),
                    plans.member_count,
                    plans.is_private,
                    plans.can_post
                ),
                ("plans", "What's next", 2, false, true)
            );
            // Ada and Bo's PC hear of it; Cy doesn't.
            for ws in [&mut as_ada, &mut on_pc] {
                let heard = next_event(ws).await;
                assert_eq!(heard.r#type, conv::CHANNEL_CREATED);
                let heard = conv::ChannelCreated::decode(heard.payload.as_slice()).unwrap();
                assert_eq!(heard.channel.as_ref(), Some(&plans));
            }

            // A name in use is refused, with the contract's words.
            send(
                &mut on_pc,
                &identity_command(
                    5,
                    conv::CREATE_CHANNEL,
                    conv::CreateChannel {
                        workspace_id: made.id.clone(),
                        name: "plans".into(),
                        ..conv::CreateChannel::default()
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Error(e)) = next_reply(&mut on_pc).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message),
                (ErrorCode::Invalid, conv::channel_taken("plans"))
            );

            // Categories are Admins'; Ada (the owner) makes one and Bo
            // hears of it on both devices.
            let category = |req_id: u64| {
                identity_command(
                    req_id,
                    conv::CREATE_CATEGORY,
                    conv::CreateCategory {
                        workspace_id: made.id.clone(),
                        name: "Clients".into(),
                    }
                    .encode_to_vec(),
                )
            };
            send(&mut on_mac, &category(6)).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message.as_str()),
                (ErrorCode::Forbidden, conv::NO_CATEGORIES)
            );
            send(&mut as_ada, &category(7)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("the category")
            };
            let clients = conv::Category::decode(any.value.as_slice()).unwrap();
            for ws in [&mut on_mac, &mut on_pc] {
                let heard = next_event(ws).await;
                assert_eq!(heard.r#type, conv::CATEGORY_CREATED);
                let heard = conv::CategoryCreated::decode(heard.payload.as_slice()).unwrap();
                assert_eq!(heard.category.as_ref(), Some(&clients));
            }

            // The list, as Bo sees it.
            node.relay_all().await;
            send(&mut on_pc, &fetch(8)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
                panic!("the list")
            };
            assert_eq!(any.type_url, conv::CHANNELS_TYPE);
            let list = conv::Channels::decode(any.value.as_slice()).unwrap();
            let names: Vec<&str> = list.channels.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(names, ["general", "random", "plans"]);
            assert_eq!(list.categories, vec![clients]);
            assert_eq!(list.channel_list(), conv::ChannelList::Joined);
            assert!(list.may_create_channels && !list.may_create_categories);
            assert!(
                list.channels
                    .iter()
                    .all(|c| c.can_post && c.member_count == 2)
            );
            assert_eq!(list.channels[2], plans);
            node.stop().await;
        }

        /// Slice 6.1's done-check over sockets: a subscriber hears each
        /// message (the sender too, after its reply), a member who isn't
        /// subscribed hears only that the channel moved on, someone outside
        /// hears nothing and can't subscribe, and a subscriber banned since
        /// hears nothing more.
        #[tokio::test]
        async fn a_message_reaches_subscribers_and_members_hear_the_head() {
            use kizuna_contract_directory::{self as directory, Message as _};
            use kizuna_contract_messaging as messaging;
            let Some(node) = DbNode::start_for_messages().await else {
                return;
            };
            let ada = node.sign_in_admin("ada", "Ada's Mac").await;
            let bo = node.sign_in("bo", "Bo's Mac").await;
            let cy = node.sign_in("cy", "Cy's Mac").await;
            let (mut as_ada, _) = node.open_as(&ada.token).await;
            let (mut as_bo, _) = node.open_as(&bo.token).await;
            let (mut as_cy, _) = node.open_as(&cy.token).await;

            // Ada makes a team; Bo joins it, which says so in #general.
            send(
                &mut as_ada,
                &identity_command(
                    1,
                    directory::CREATE_WORKSPACE,
                    directory::CreateWorkspace {
                        name: "Studio".into(),
                        kind: directory::Kind::Team.into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("the workspace")
            };
            let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
            let general = made.default_channel.as_ref().unwrap().id.clone();
            node.relay_all().await;
            kizuna_module_directory::Directory::new(node.pool.clone())
                .create_invite(&kizuna_module_directory::NewInvite {
                    code: "8XK2PQ7M4D9R",
                    workspace: uuid::Uuid::from_slice(&made.id).unwrap(),
                    by: uuid::Uuid::parse_str(&ada.principal.id).unwrap(),
                    expires_in_s: Some(3_600),
                    max_uses: Some(5),
                })
                .await
                .unwrap()
                .expect("made");
            send(
                &mut as_bo,
                &identity_command(
                    2,
                    directory::ACCEPT_INVITE,
                    directory::AcceptInvite {
                        code: "8XK2PQ7M4D9R".into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            assert!(matches!(
                next_reply(&mut as_bo).await.result,
                Some(reply::Result::Ok(_))
            ));
            // Ada hears #general moved on. Bo doesn't yet: who hears is
            // checked for every message, and SpiceDB learns of his joining
            // from the relay (moments later; here, when the test runs it).
            let heard = next_event(&mut as_ada).await;
            assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
            let head = messaging::ChannelHeadAdvanced::decode(heard.payload.as_slice()).unwrap();
            assert_eq!(
                (head.channel_id.as_slice(), head.last_seq),
                (general.as_slice(), 1)
            );
            node.relay_all().await;

            let subscribe = |req_id: u64, ids: Vec<Vec<u8>>| {
                identity_command(
                    req_id,
                    messaging::SUBSCRIBE_CHANNELS,
                    messaging::SubscribeChannels { channel_ids: ids }.encode_to_vec(),
                )
            };
            // Bo subscribes to #general; Cy (outside) is refused it.
            send(&mut as_bo, &subscribe(3, vec![general.clone()])).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
                panic!("subscribed")
            };
            assert_eq!(any.type_url, messaging::SUBSCRIBED_TYPE);
            let subscribed = messaging::Subscribed::decode(any.value.as_slice()).unwrap();
            assert_eq!(
                (subscribed.channel_ids, subscribed.refused),
                (vec![general.clone()], vec![])
            );
            send(&mut as_cy, &subscribe(4, vec![general.clone()])).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_cy).await.result else {
                panic!("answered")
            };
            let subscribed = messaging::Subscribed::decode(any.value.as_slice()).unwrap();
            assert_eq!(
                (subscribed.channel_ids, subscribed.refused),
                (vec![], vec![general.clone()])
            );

            let say = |req_id: u64, text: &str| {
                identity_command(
                    req_id,
                    messaging::SEND_MESSAGE,
                    messaging::SendMessage {
                        channel_id: general.clone(),
                        body: Some(messaging::Body { text: text.into() }),
                    }
                    .encode_to_vec(),
                )
            };
            // Ada (not subscribed) says hello: her reply, then only the head.
            send(&mut as_ada, &say(5, "hello")).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("sent")
            };
            assert_eq!(any.type_url, messaging::MESSAGE_SENT_TYPE);
            let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
            assert_eq!(sent.seq, 2);
            let heard = next_event(&mut as_ada).await;
            assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
            // Bo (subscribed) gets the message, then the head.
            let heard = next_event(&mut as_bo).await;
            assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
            let posted = messaging::MessagePosted::decode(heard.payload.as_slice())
                .unwrap()
                .message
                .unwrap();
            assert_eq!(
                (
                    posted.id.as_slice(),
                    posted.seq,
                    posted.body.as_ref().unwrap().text.as_str(),
                    posted.created_at_ms,
                    posted.kind()
                ),
                (
                    sent.id.as_slice(),
                    2,
                    "hello",
                    sent.created_at_ms,
                    messaging::MessageKind::Default
                )
            );
            assert_eq!(
                posted.author_id,
                uuid::Uuid::parse_str(&ada.principal.id).unwrap().as_bytes()
            );
            assert_eq!(
                next_event(&mut as_bo).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );

            // Bo (subscribed) answers: his reply comes first, then his own
            // message and the head.
            send(&mut as_bo, &say(6, "hi")).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
                panic!("sent")
            };
            let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
            assert_eq!(sent.seq, 3);
            assert_eq!(
                next_event(&mut as_bo).await.r#type,
                messaging::MESSAGE_POSTED
            );
            assert_eq!(
                next_event(&mut as_bo).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );
            assert_eq!(
                next_event(&mut as_ada).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );

            // Cy can't post there, and heard nothing of any of it: the next
            // thing on his connection is that answer.
            send(&mut as_cy, &say(7, "let me in")).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message.as_str()),
                (ErrorCode::Forbidden, messaging::CANNOT_POST)
            );

            // Unsubscribing (an empty set) stops the messages.
            send(&mut as_bo, &subscribe(8, vec![])).await;
            assert!(matches!(
                next_reply(&mut as_bo).await.result,
                Some(reply::Result::Ok(_))
            ));
            send(&mut as_ada, &say(9, "anyone?")).await;
            assert!(matches!(
                next_reply(&mut as_ada).await.result,
                Some(reply::Result::Ok(_))
            ));
            assert_eq!(
                next_event(&mut as_ada).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );
            assert_eq!(
                next_event(&mut as_bo).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED,
                "the head only"
            );

            // Subscribed again, then banned: Bo hears nothing more, the
            // subscription notwithstanding (checked on every message).
            send(&mut as_bo, &subscribe(10, vec![general.clone()])).await;
            assert!(matches!(
                next_reply(&mut as_bo).await.result,
                Some(reply::Result::Ok(_))
            ));
            let (access, _, _) = node.authz.as_ref().unwrap();
            let principal = |s: &kizuna_module_identity::NewSession| {
                uuid::Uuid::parse_str(&s.principal.id).unwrap()
            };
            access
                .store()
                .ban(
                    uuid::Uuid::from_slice(&made.id).unwrap(),
                    principal(&bo),
                    None,
                    principal(&ada),
                )
                .await
                .unwrap();
            node.relay_all().await;
            send(&mut as_ada, &say(11, "after the ban")).await;
            assert!(matches!(
                next_reply(&mut as_ada).await.result,
                Some(reply::Result::Ok(_))
            ));
            send(&mut as_bo, &command(12, "gateway.ping")).await;
            assert_eq!(
                next_reply(&mut as_bo).await.req_id,
                12,
                "nothing before the answer: no message, no head"
            );

            // History (6.2): Ada reads the channel, oldest first, opened;
            // Bo (banned) and Cy (outside) are refused alike.
            assert_eq!(
                next_event(&mut as_ada).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED,
                "her own last message's head"
            );
            let history = |req_id: u64| {
                identity_command(
                    req_id,
                    messaging::FETCH_HISTORY,
                    messaging::FetchHistory {
                        channel_id: general.clone(),
                        ..messaging::FetchHistory::default()
                    }
                    .encode_to_vec(),
                )
            };
            send(&mut as_ada, &history(13)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
                panic!("a page")
            };
            assert_eq!(any.type_url, messaging::HISTORY_TYPE);
            let page = messaging::History::decode(any.value.as_slice()).unwrap();
            let read: Vec<(u64, Option<&str>)> = page
                .messages
                .iter()
                .map(|m| (m.seq, m.body.as_ref().map(|b| b.text.as_str())))
                .collect();
            assert_eq!(
                read,
                [
                    (1, None),
                    (2, Some("hello")),
                    (3, Some("hi")),
                    (4, Some("anyone?")),
                    (5, Some("after the ban")),
                ]
            );
            assert_eq!(page.messages[0].kind(), messaging::MessageKind::System);
            assert!(!page.more_before && !page.more_after && page.last_seq == 5);
            for (who, req_id) in [(&mut as_bo, 14), (&mut as_cy, 15)] {
                send(who, &history(req_id)).await;
                let Some(reply::Result::Error(e)) = next_reply(who).await.result else {
                    panic!("refused")
                };
                assert_eq!(
                    (e.code(), e.message.as_str()),
                    (ErrorCode::Forbidden, messaging::CANNOT_READ)
                );
            }
            node.stop().await;
        }

        /// Slice 2.6's chaos suite found it: a command waiting on the
        /// database (here a send queued behind a locked channel head, as in
        /// a Postgres restart) must not hold up the session's events, or the
        /// session falls behind and is closed. Events go out meanwhile; the
        /// next command waits its turn; the reply comes when the wait ends.
        #[tokio::test]
        async fn events_keep_coming_while_a_command_waits() {
            use kizuna_contract_directory::{self as directory, Message as _};
            use kizuna_contract_messaging as messaging;
            let Some(node) = DbNode::start_for_messages().await else {
                return;
            };
            let ada = node.sign_in_admin("ada", "Ada's Mac").await;
            let (mut waiting, _) = node.open_as(&ada.token).await;
            let (mut other, _) = node.open_as(&ada.token).await;
            send(
                &mut other,
                &identity_command(
                    1,
                    directory::CREATE_WORKSPACE,
                    directory::CreateWorkspace {
                        name: "Studio".into(),
                        kind: directory::Kind::Team.into(),
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut other).await.result else {
                panic!("the workspace")
            };
            let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
            let general = made.default_channel.as_ref().unwrap().id.clone();
            let random: uuid::Uuid = sqlx::query_scalar(
                "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND name = 'random'",
            )
            .bind(uuid::Uuid::from_slice(&made.id).unwrap())
            .fetch_one(&node.pool)
            .await
            .unwrap();
            node.relay_all().await;
            let say = |req_id: u64, channel: Vec<u8>, text: &str| {
                identity_command(
                    req_id,
                    messaging::SEND_MESSAGE,
                    messaging::SendMessage {
                        channel_id: channel,
                        body: Some(messaging::Body { text: text.into() }),
                    }
                    .encode_to_vec(),
                )
            };
            // #general has a head to lock once it has a message.
            send(&mut other, &say(2, general.clone(), "first")).await;
            assert!(matches!(
                next_reply(&mut other).await.result,
                Some(reply::Result::Ok(_))
            ));
            for ws in [&mut waiting, &mut other] {
                assert_eq!(
                    next_event(ws).await.r#type,
                    messaging::CHANNEL_HEAD_ADVANCED
                );
            }

            // The head is held: `waiting`'s send queues behind it.
            let mut hold = node.pool.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM messaging.channel_heads WHERE channel_id = $1 FOR UPDATE")
                .bind(uuid::Uuid::from_slice(&general).unwrap())
                .execute(&mut *hold)
                .await
                .unwrap();
            send(&mut waiting, &say(3, general.clone(), "stuck")).await;
            send(&mut waiting, &command(4, "gateway.ping")).await;
            let mut queued = false;
            for _ in 0..500 {
                let n: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .fetch_one(&node.pool)
                .await
                .unwrap();
                if n > 0 {
                    queued = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(queued, "the send waits on the lock");

            // Meanwhile #random moves on: the waiting session hears it
            // before any reply (its ping waits its turn).
            send(&mut other, &say(5, random.as_bytes().to_vec(), "meanwhile")).await;
            assert!(matches!(
                next_reply(&mut other).await.result,
                Some(reply::Result::Ok(_))
            ));
            let heard = next_event(&mut waiting).await;
            assert_eq!(heard.r#type, messaging::CHANNEL_HEAD_ADVANCED);
            let head = messaging::ChannelHeadAdvanced::decode(heard.payload.as_slice()).unwrap();
            assert_eq!(head.channel_id, random.as_bytes().to_vec());

            // The lock goes: the send is answered, then its head, then the
            // ping; nothing was closed.
            hold.rollback().await.unwrap();
            let answered = next_reply(&mut waiting).await;
            assert_eq!(answered.req_id, 3);
            let Some(reply::Result::Ok(any)) = answered.result else {
                panic!("sent")
            };
            assert_eq!(
                messaging::MessageSent::decode(any.value.as_slice())
                    .unwrap()
                    .seq,
                2
            );
            assert_eq!(
                next_event(&mut waiting).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );
            assert_eq!(next_reply(&mut waiting).await.req_id, 4);
            assert_eq!(node.gateway.sessions().len(), 2);
            node.stop().await;
        }

        /// Slice 6.3 on the wire: a command sent again with its key is
        /// answered as the first time and does nothing again: a workspace
        /// (the other devices hear of it once), a message whose reply was
        /// lost with its connection (sent once, heard once), signing a
        /// session out (counted once). A key reused for another command and
        /// a key that isn't 16 bytes are refused.
        #[tokio::test]
        async fn a_command_sent_again_with_its_key_runs_once() {
            use kizuna_contract_directory::{self as directory, Message as _};
            use kizuna_contract_identity::sessions;
            use kizuna_contract_messaging as messaging;
            let Some(node) = DbNode::start_for_messages().await else {
                return;
            };
            let ada = node.sign_in_admin("ada", "Ada's Mac").await;
            let pc = node.sign_in_admin("ada", "Ada's PC").await;
            let (mut mac, _) = node.open_as(&ada.token).await;
            let (mut on_pc, _) = node.open_as(&pc.token).await;
            let keyed = |req_id: u64, key: &[u8], kind: &str, payload: Vec<u8>| {
                frame(Body::Command(Command {
                    req_id,
                    idempotency_key: key.to_vec(),
                    r#type: kind.to_owned(),
                    payload,
                    ..Command::default()
                }))
            };
            let ok_of = |reply: Reply| match reply.result {
                Some(reply::Result::Ok(any)) => any,
                other => panic!("ok, got {other:?}"),
            };

            // A workspace, twice with one key: the same answer; the PC
            // hears of it once.
            let create = directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec();
            let k1 = [1u8; 16];
            send(
                &mut mac,
                &keyed(1, &k1, directory::CREATE_WORKSPACE, create.clone()),
            )
            .await;
            let first = ok_of(next_reply(&mut mac).await);
            send(
                &mut mac,
                &keyed(2, &k1, directory::CREATE_WORKSPACE, create.clone()),
            )
            .await;
            let again = ok_of(next_reply(&mut mac).await);
            assert_eq!(again, first);
            let made = directory::Workspace::decode(first.value.as_slice()).unwrap();
            assert_eq!(
                next_event(&mut on_pc).await.r#type,
                directory::WORKSPACE_CREATED
            );
            send(&mut on_pc, &command(3, "gateway.ping")).await;
            assert_eq!(next_reply(&mut on_pc).await.req_id, 3, "heard once");
            node.relay_all().await;

            // The PC listens to #general.
            let general = made.default_channel.as_ref().unwrap().id.clone();
            send(
                &mut on_pc,
                &identity_command(
                    4,
                    messaging::SUBSCRIBE_CHANNELS,
                    messaging::SubscribeChannels {
                        channel_ids: vec![general.clone()],
                    }
                    .encode_to_vec(),
                ),
            )
            .await;
            ok_of(next_reply(&mut on_pc).await);

            // The Mac sends and its connection drops before the reply.
            let hello = messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: "hello".into(),
                }),
            }
            .encode_to_vec();
            let k2 = [2u8; 16];
            send(
                &mut mac,
                &keyed(5, &k2, messaging::SEND_MESSAGE, hello.clone()),
            )
            .await;
            drop(mac);
            let heard = next_event(&mut on_pc).await;
            assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
            let posted = messaging::MessagePosted::decode(heard.payload.as_slice())
                .unwrap()
                .message
                .unwrap();
            assert_eq!(
                next_event(&mut on_pc).await.r#type,
                messaging::CHANNEL_HEAD_ADVANCED
            );
            // Back, the app sends it again: the same message.
            let (mut mac, _) = node.open_as(&ada.token).await;
            send(&mut mac, &keyed(6, &k2, messaging::SEND_MESSAGE, hello)).await;
            let any = ok_of(next_reply(&mut mac).await);
            assert_eq!(any.type_url, messaging::MESSAGE_SENT_TYPE);
            let sent = messaging::MessageSent::decode(any.value.as_slice()).unwrap();
            assert_eq!(
                (sent.id.as_slice(), sent.seq, sent.created_at_ms),
                (posted.id.as_slice(), posted.seq, posted.created_at_ms)
            );
            send(&mut on_pc, &command(7, "gateway.ping")).await;
            assert_eq!(
                next_reply(&mut on_pc).await.req_id,
                7,
                "nothing heard again: no message, no head"
            );

            // The same key with another body: refused, and nothing sent.
            let edited = messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: "hello?".into(),
                }),
            }
            .encode_to_vec();
            send(&mut mac, &keyed(14, &k2, messaging::SEND_MESSAGE, edited)).await;
            let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message.as_str()),
                (ErrorCode::Invalid, crate::workspaces::KEY_REUSED)
            );
            send(&mut on_pc, &command(15, "gateway.ping")).await;
            assert_eq!(next_reply(&mut on_pc).await.req_id, 15, "nothing heard");

            // A key used for another command; a key of 3 bytes.
            send(
                &mut mac,
                &keyed(8, &k2, directory::CREATE_WORKSPACE, create),
            )
            .await;
            let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
                panic!("refused")
            };
            assert_eq!(
                (e.code(), e.message.as_str()),
                (ErrorCode::Invalid, crate::workspaces::KEY_REUSED)
            );
            send(
                &mut mac,
                &keyed(9, &[1, 2, 3], messaging::SEND_MESSAGE, Vec::new()),
            )
            .await;
            let Some(reply::Result::Error(e)) = next_reply(&mut mac).await.result else {
                panic!("refused")
            };
            assert_eq!(e.code(), ErrorCode::Invalid);

            // Signing the PC out, twice with one key: 1 both times.
            let revoke = sessions::RevokeSession {
                target: Some(sessions::Target::SessionId(
                    pc.session_id.as_bytes().to_vec(),
                )),
            }
            .encode_to_vec();
            let k3 = [3u8; 16];
            // The reply, and the `session_revoked` events heard before it.
            async fn reply_and_events(ws: &mut Client) -> (Reply, usize) {
                let mut events = 0;
                loop {
                    match next(ws).await {
                        Some(Body::Reply(r)) => return (r, events),
                        Some(Body::Event(e)) if e.r#type == sessions::SESSION_REVOKED => {
                            events += 1
                        }
                        Some(Body::Heartbeat(_)) => {}
                        other => panic!("reply, got {other:?}"),
                    }
                }
            }
            let mut told = 0;
            for req_id in [10, 11] {
                send(
                    &mut mac,
                    &keyed(req_id, &k3, sessions::REVOKE_SESSION, revoke.clone()),
                )
                .await;
                let (reply, events) = reply_and_events(&mut mac).await;
                told += events;
                let any = ok_of(reply);
                assert_eq!(
                    sessions::SessionsRevoked::decode(any.value.as_slice())
                        .unwrap()
                        .revoked,
                    1
                );
            }
            // Without a key, it's gone already.
            send(
                &mut mac,
                &identity_command(12, sessions::REVOKE_SESSION, revoke),
            )
            .await;
            let (reply, events) = reply_and_events(&mut mac).await;
            told += events;
            let any = ok_of(reply);
            assert_eq!(
                sessions::SessionsRevoked::decode(any.value.as_slice())
                    .unwrap()
                    .revoked,
                0
            );
            send(&mut mac, &command(13, "gateway.ping")).await;
            told += reply_and_events(&mut mac).await.1;
            assert_eq!(told, 1, "the other sessions told once");
            node.stop().await;
        }

        #[tokio::test]
        async fn admins_create_workspaces_and_everyone_else_is_refused() {
            use kizuna_contract_directory::{self as directory, Message as _};
            let Some(node) = DbNode::start().await else {
                return;
            };
            let mac = node.sign_in_admin("ada", "Ada's Mac").await;
            let pc = node.sign_in_admin("ada", "Ada's PC").await;
            let bo = node.sign_in("bo", "Bo's Mac").await;
            let (mut on_mac, _) = node.open_as(&mac.token).await;
            let (mut on_pc, _) = node.open_as(&pc.token).await;
            let (mut as_bo, _) = node.open_as(&bo.token).await;
            let create = |req_id: u64, name: &str, kind: directory::Kind| {
                identity_command(
                    req_id,
                    directory::CREATE_WORKSPACE,
                    directory::CreateWorkspace {
                        name: name.to_owned(),
                        kind: kind.into(),
                    }
                    .encode_to_vec(),
                )
            };
            let fetch =
                |req_id: u64| identity_command(req_id, directory::FETCH_MY_WORKSPACES, Vec::new());
            let error_of = |reply: Reply| match reply.result {
                Some(reply::Result::Error(e)) => e,
                other => panic!("an error, got {other:?}"),
            };

            // A signed-out app may not ask.
            let (mut nobody, _) = open(&node.url).await;
            send(&mut nobody, &fetch(1)).await;
            assert_eq!(
                error_of(next_reply(&mut nobody).await).code(),
                ErrorCode::Unauthenticated
            );

            // Bo isn't an admin: told so before trying, refused if he tries.
            send(&mut as_bo, &fetch(2)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
                panic!("Bo's list")
            };
            assert_eq!(any.type_url, directory::MY_WORKSPACES_TYPE);
            let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
            assert!(mine.workspaces.is_empty());
            let policy = mine.policy.unwrap();
            assert_eq!(
                policy.workspace_creation(),
                directory::WorkspaceCreation::Admins
            );
            assert!(!policy.may_create_workspaces);
            send(&mut as_bo, &create(3, "Bo's place", directory::Kind::Team)).await;
            let refused = error_of(next_reply(&mut as_bo).await);
            assert_eq!(refused.code(), ErrorCode::Forbidden);
            assert_eq!(refused.message, directory::ADMINS_ONLY);

            // A bad name is refused with why.
            send(&mut on_mac, &create(4, "   ", directory::Kind::Team)).await;
            let bad = error_of(next_reply(&mut on_mac).await);
            assert_eq!(bad.code(), ErrorCode::Invalid);
            assert_eq!(bad.message, "Give the workspace a name.");

            // Ada creates one on her Mac; her PC hears of it.
            send(
                &mut on_mac,
                &create(5, "  Design guild ", directory::Kind::Community),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
                panic!("the workspace")
            };
            assert_eq!(any.type_url, directory::WORKSPACE_TYPE);
            let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
            assert_eq!(made.name, "Design guild");
            assert_eq!(made.slug, "design-guild");
            assert_eq!(made.kind(), directory::Kind::Community);
            assert_eq!(made.member_count, 1);
            assert_eq!(
                made.owner_id,
                uuid::Uuid::parse_str(&mac.principal.id).unwrap().as_bytes()
            );
            assert_eq!(made.default_channel.as_ref().unwrap().name, "general");
            let heard = next_event(&mut on_pc).await;
            assert_eq!(heard.r#type, directory::WORKSPACE_CREATED);
            let heard = directory::WorkspaceCreated::decode(heard.payload.as_slice()).unwrap();
            assert_eq!(heard.workspace.as_ref(), Some(&made));

            // Both devices list it; Bo still has none.
            send(&mut on_pc, &fetch(6)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
                panic!("Ada's list")
            };
            let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
            assert_eq!(mine.workspaces, vec![made.clone()]);
            assert!(mine.policy.unwrap().may_create_workspaces);
            send(&mut as_bo, &fetch(7)).await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
                panic!("Bo's list")
            };
            assert!(
                directory::MyWorkspaces::decode(any.value.as_slice())
                    .unwrap()
                    .workspaces
                    .is_empty()
            );

            // Everything SpiceDB needs is in the outbox, in one change.
            let (changes, ops): (i64, i64) = sqlx::query_as(
                "SELECT count(DISTINCT aggregate_seq), count(*) FROM access.authz_outbox WHERE aggregate_id = $1",
            )
            .bind(uuid::Uuid::from_slice(&made.id).unwrap())
            .fetch_one(&node.pool)
            .await
            .unwrap();
            assert_eq!(changes, 1, "one transaction");
            assert!(
                ops > 10,
                "owner, member, #general, roles, grants, access: {ops}"
            );
            node.stop().await;
        }

        /// Slice 3.3's done-check: a revoked device is disconnected in
        /// under a second, and the person's other devices hear of it.
        #[tokio::test]
        async fn sessions_are_listed_and_a_revoked_device_is_signed_out_at_once() {
            use kizuna_contract_identity::sessions::{self, Message as _};
            let Some(node) = DbNode::start().await else {
                return;
            };
            let mac = node.sign_in("ana", "Ana's Mac").await;
            let pc = node.sign_in("ana", "Ana's PC").await;
            let (mut on_mac, _) = node.open_as(&mac.token).await;
            let (mut on_pc, _) = node.open_as(&pc.token).await;

            // A signed-out app may not ask.
            let (mut nobody, _) = open(&node.url).await;
            send(
                &mut nobody,
                &identity_command(1, sessions::FETCH_SESSIONS, Vec::new()),
            )
            .await;
            let Some(reply::Result::Error(e)) = next_reply(&mut nobody).await.result else {
                panic!("unauthenticated")
            };
            assert_eq!(e.code(), ErrorCode::Unauthenticated);

            send(
                &mut on_mac,
                &identity_command(2, sessions::FETCH_SESSIONS, Vec::new()),
            )
            .await;
            let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
                panic!("the list")
            };
            assert_eq!(any.type_url, sessions::SESSION_LIST_TYPE);
            let list = sessions::SessionList::decode(any.value.as_slice()).unwrap();
            let names: Vec<_> = list
                .sessions
                .iter()
                .map(|s| s.device_name.as_str())
                .collect();
            assert_eq!(names, ["Ana's Mac", "Ana's PC"], "this device first");
            assert!(list.sessions[0].is_current && !list.sessions[1].is_current);

            // Malformed: refused, nothing happens.
            send(
                &mut on_mac,
                &identity_command(3, sessions::REVOKE_SESSION, vec![0xff]),
            )
            .await;
            let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
                panic!("invalid")
            };
            assert_eq!(e.code(), ErrorCode::Invalid);

            // Revoke the PC from the Mac.
            let revoke = sessions::RevokeSession {
                target: Some(sessions::Target::SessionId(
                    pc.session_id.as_bytes().to_vec(),
                )),
            };
            let asked = std::time::Instant::now();
            send(
                &mut on_mac,
                &identity_command(4, sessions::REVOKE_SESSION, revoke.encode_to_vec()),
            )
            .await;
            let (bodies, code) = rest(&mut on_pc).await;
            let took = asked.elapsed();
            assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
            assert_eq!(code, Some(CloseCode::Policy));
            assert!(took < Duration::from_secs(1), "disconnected in {took:?}");

            // The Mac: the reply, and the event.
            let (answer, event) = reply_and_event(&mut on_mac).await;
            assert_eq!(
                (event.r#type.as_str(), event.session_seq),
                (sessions::SESSION_REVOKED, 1)
            );
            assert_eq!(
                sessions::SessionRevoked::decode(event.payload.as_slice())
                    .unwrap()
                    .session_id,
                pc.session_id.as_bytes().to_vec()
            );
            let Some(reply::Result::Ok(any)) = answer.result else {
                panic!("revoked")
            };
            assert_eq!(
                sessions::SessionsRevoked::decode(any.value.as_slice())
                    .unwrap()
                    .revoked,
                1
            );

            // A new sign-in elsewhere is announced to the Mac.
            let _phone = node.sign_in("ana", "Ana's Phone").await;
            let event = next_event(&mut on_mac).await;
            assert_eq!(
                (event.r#type.as_str(), event.session_seq),
                (sessions::SESSION_OPENED, 2)
            );
            let opened = sessions::SessionOpened::decode(event.payload.as_slice()).unwrap();
            assert_eq!(opened.session.unwrap().device_name, "Ana's Phone");

            // Every other session: the phone; the Mac stays.
            let all = sessions::RevokeSession {
                target: Some(sessions::Target::AllOthers(true)),
            };
            send(
                &mut on_mac,
                &identity_command(5, sessions::REVOKE_SESSION, all.encode_to_vec()),
            )
            .await;
            let (answer, _) = reply_and_event(&mut on_mac).await;
            let Some(reply::Result::Ok(any)) = answer.result else {
                panic!("revoked")
            };
            assert_eq!(
                sessions::SessionsRevoked::decode(any.value.as_slice())
                    .unwrap()
                    .revoked,
                1
            );
            node.stop().await;
        }

        fn kizuna_contract_identity_device() -> kizuna_contract_identity::DeviceInfo {
            kizuna_contract_identity::DeviceInfo {
                name: "Test Mac".into(),
                platform: kizuna_contract_identity::Platform::Macos,
                app_version: "0.1.0".into(),
                device_id: None,
            }
        }

        /// Hello, and the `Welcome`.
        async fn open(url: &str) -> (Client, Welcome) {
            let mut ws = connect(url).await;
            send_hello(&mut ws, PROTOCOL, "0.1.0").await;
            match next(&mut ws).await {
                Some(Body::Welcome(w)) => (ws, w),
                other => panic!("welcome, got {other:?}"),
            }
        }

        /// The next frame's body; `None` once closed.
        async fn next(ws: &mut Client) -> Option<Body> {
            while let Some(Ok(msg)) = ws.next().await {
                if let WsMessage::Binary(b) = msg {
                    return decode(&b).unwrap().body;
                }
            }
            None
        }

        /// The next reply, skipping heartbeats.
        async fn next_reply(ws: &mut Client) -> Reply {
            loop {
                match next(ws).await {
                    Some(Body::Reply(r)) => return r,
                    Some(Body::Heartbeat(_)) => {}
                    other => panic!("reply, got {other:?}"),
                }
            }
        }

        /// Every frame until the close, and the close code.
        async fn rest(ws: &mut Client) -> (Vec<Body>, Option<CloseCode>) {
            let mut bodies = Vec::new();
            while let Some(Ok(msg)) = ws.next().await {
                match msg {
                    WsMessage::Binary(b) => bodies.extend(decode(&b).unwrap().body),
                    WsMessage::Close(c) => return (bodies, c.map(|c| c.code)),
                    _ => {}
                }
            }
            (bodies, None)
        }

        fn command(req_id: u64, kind: &str) -> Frame {
            frame(Body::Command(Command {
                req_id,
                r#type: kind.to_owned(),
                ..Command::default()
            }))
        }

        async fn eventually(what: &str, check: impl Fn() -> bool) {
            for _ in 0..200 {
                if check() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("never: {what}");
        }

        #[tokio::test]
        async fn a_current_app_gets_a_session_that_answers_ping() {
            let node = serve("0.1.0").await;
            let (mut ws, w) = open(&node.url).await;
            assert_eq!(
                (w.protocol, w.min_client_version.as_str()),
                (PROTOCOL, "0.1.0")
            );
            assert_eq!(w.session_id.len(), 16, "a UUIDv7");
            assert!(w.resync, "nothing to resume yet");
            assert_eq!(node.gateway.sessions().len(), 1);

            send(&mut ws, &command(7, "gateway.ping")).await;
            let r = next_reply(&mut ws).await;
            assert_eq!(r.req_id, 7);
            let Some(reply::Result::Ok(any)) = r.result else {
                panic!("ok, got {r:?}")
            };
            assert_eq!(any.type_url, session::EMPTY_TYPE_URL);

            ws.close(None).await.unwrap();
            let sessions = node.gateway.sessions().clone();
            eventually("the session is gone", || sessions.len() == 0).await;
        }

        #[tokio::test]
        async fn a_command_the_server_lacks_is_unavailable_with_an_error_id() {
            let node = serve("0.1.0").await;
            let (mut ws, _) = open(&node.url).await;
            send(&mut ws, &command(9, "messaging.send")).await;
            let r = next_reply(&mut ws).await;
            let Some(reply::Result::Error(e)) = r.result else {
                panic!("error, got {r:?}")
            };
            assert_eq!(e.code(), ErrorCode::Unavailable);
            assert_eq!(e.error_id.len(), 32);
        }

        #[tokio::test]
        async fn the_server_sends_heartbeats_and_closes_a_silent_client() {
            let node = serve_with("0.1.0", config(), Some((30, 120))).await;
            let (mut ws, _) = open(&node.url).await;
            assert!(matches!(next(&mut ws).await, Some(Body::Heartbeat(_))));
            // The client says nothing more: it is closed as idle.
            let (_, code) = rest(&mut ws).await;
            assert_eq!(code, Some(CloseCode::Away));
            let sessions = node.gateway.sessions().clone();
            eventually("the session is gone", || sessions.len() == 0).await;
        }

        #[tokio::test]
        async fn a_client_that_heartbeats_stays() {
            let node = serve_with("0.1.0", config(), Some((30, 120))).await;
            let (mut ws, _) = open(&node.url).await;
            for _ in 0..10 {
                send(&mut ws, &frame(Body::Heartbeat(Heartbeat::default()))).await;
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            assert_eq!(node.gateway.sessions().len(), 1, "still open after 300 ms");
        }

        #[tokio::test]
        async fn a_client_over_its_limit_is_slowed_and_others_are_not() {
            let node = serve("0.1.0").await;
            let (mut greedy, _) = open(&node.url).await;
            let (mut other, _) = open(&node.url).await;
            let burst = limits::class_of("gateway.ping").burst;
            let mut limited = None;
            for i in 0..u64::from(burst) + 3 {
                send(&mut greedy, &command(i, "gateway.ping")).await;
                if let Some(reply::Result::Error(e)) = next_reply(&mut greedy).await.result {
                    limited = Some((i, e));
                    break;
                }
            }
            let (at, e) = limited.expect("rate limited");
            assert_eq!(at, u64::from(burst), "after the burst");
            assert_eq!(e.code(), ErrorCode::RateLimited);
            assert!(e.retry_after_ms > 0 && e.retry_after_ms <= 1_000, "{e:?}");
            // The other session is unaffected, and the greedy one stays open.
            send(&mut other, &command(1, "gateway.ping")).await;
            assert!(matches!(
                next_reply(&mut other).await.result,
                Some(reply::Result::Ok(_))
            ));
            assert_eq!(node.gateway.sessions().len(), 2);
        }

        #[tokio::test]
        async fn a_flooding_client_is_closed() {
            let node = serve("0.1.0").await;
            let (mut ws, _) = open(&node.url).await;
            let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
            for _ in 0..limits::FRAMES.burst * 3 {
                if ws
                    .send(WsMessage::Binary(beat.clone().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Policy));
        }

        #[tokio::test]
        async fn an_operator_can_close_a_session_and_the_client_hears_why() {
            let node = serve("0.1.0").await;
            let (mut ws, w) = open(&node.url).await;
            let id = uuid::Uuid::from_slice(&w.session_id).unwrap();
            assert!(node.gateway.sessions().close(id));
            assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Restart));
        }

        /// Chaos tooling (slice 2.6): a killed session vanishes with no
        /// close frame, as a crashed session task would leave it, and
        /// leaves the registry; the others are untouched.
        #[tokio::test]
        async fn a_killed_session_vanishes_without_a_close_frame() {
            let node = serve("0.1.0").await;
            let (mut ws, w) = open(&node.url).await;
            let (mut other, _) = open(&node.url).await;
            let id = uuid::Uuid::from_slice(&w.session_id).unwrap();
            assert!(node.gateway.sessions().kill(id));
            assert!(!node.gateway.sessions().kill(id), "only once");
            assert_eq!(rest(&mut ws).await.1, None, "no close frame");
            eventually("the session leaves", || node.gateway.sessions().len() == 1).await;
            send(&mut other, &command(1, "gateway.ping")).await;
            assert!(next_reply(&mut other).await.result.is_some());
        }

        #[tokio::test]
        async fn stopping_asks_every_session_to_come_back_later() {
            let node = serve("0.1.0").await;
            let (mut ws, _) = open(&node.url).await;
            let _ = node.shutdown.run().await;
            let (bodies, code) = rest(&mut ws).await;
            assert!(bodies.contains(&Body::Control(Control {
                action: Some(control::Action::Reconnect(Reconnect {
                    after_ms: session::DRAIN_SPREAD_MS
                })),
            })));
            assert_eq!(code, Some(CloseCode::Away));
        }

        #[tokio::test]
        async fn a_full_node_and_a_busy_address_turn_new_clients_away() {
            let full = serve_with(
                "0.1.0",
                GatewayConfig {
                    max_sessions: 1,
                    ..config()
                },
                None,
            )
            .await;
            let (_first, _) = open(&full.url).await;
            let mut second = connect(&full.url).await;
            let (bodies, code) = rest(&mut second).await;
            assert_eq!(bodies, vec![reconnect(FULL_RETRY_MS).body.unwrap()]);
            assert_eq!(code, Some(CloseCode::Again));

            let busy = serve_with(
                "0.1.0",
                GatewayConfig {
                    ip_max_sessions: 1,
                    ..config()
                },
                None,
            )
            .await;
            let (_first, _) = open(&busy.url).await;
            let refused = tokio_tungstenite::connect_async(&busy.url)
                .await
                .unwrap_err();
            let tokio_tungstenite::tungstenite::Error::Http(response) = refused else {
                panic!("HTTP 429, got {refused:?}")
            };
            assert_eq!(response.status(), 429);
            assert!(response.headers().contains_key("retry-after"));

            let hasty = serve_with(
                "0.1.0",
                GatewayConfig {
                    ip_connect_burst: 2,
                    ip_connects_per_minute: 1,
                    ..config()
                },
                None,
            )
            .await;
            let _a = connect(&hasty.url).await;
            let _b = connect(&hasty.url).await;
            assert!(tokio_tungstenite::connect_async(&hasty.url).await.is_err());
        }

        #[tokio::test]
        async fn a_too_old_app_is_told_where_to_update() {
            let node = serve("0.3.0").await;
            let mut ws = connect(&node.url).await;
            send_hello(&mut ws, PROTOCOL, "0.2.9").await;
            let (bodies, code) = rest(&mut ws).await;
            let [
                Body::Control(Control {
                    action: Some(control::Action::UpdateRequired(u)),
                }),
            ] = bodies.as_slice()
            else {
                panic!("update required, got {bodies:?}")
            };
            assert_eq!(u.min_client_version, "0.3.0");
            assert_eq!(u.release_url, "https://example.com/releases");
            assert_eq!(code, Some(CloseCode::Policy));
            assert_eq!(node.gateway.sessions().len(), 0);
        }

        #[tokio::test]
        async fn garbage_text_and_unexpected_frames_are_closed() {
            let node = serve("0.1.0").await;
            let url = &node.url;
            let mut ws = connect(url).await;
            ws.send(WsMessage::Binary(vec![0xff, 0xff, 0xff].into()))
                .await
                .unwrap();
            assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

            let mut ws = connect(url).await;
            ws.send(WsMessage::Text("hello".into())).await.unwrap();
            assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Unsupported)));

            let mut ws = connect(url).await;
            send(&mut ws, &frame(Body::Heartbeat(Heartbeat::default()))).await;
            assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

            let mut ws = connect(url).await;
            send_hello(&mut ws, PROTOCOL + 1, "0.1.0").await;
            assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

            // Inside a session: text, garbage, a second Hello.
            let (mut ws, _) = open(url).await;
            ws.send(WsMessage::Text("hi".into())).await.unwrap();
            assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Unsupported));
            let (mut ws, _) = open(url).await;
            ws.send(WsMessage::Binary(vec![0xff].into())).await.unwrap();
            assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Protocol));
            let (mut ws, _) = open(url).await;
            send_hello(&mut ws, PROTOCOL, "0.1.0").await;
            assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Protocol));
        }

        #[tokio::test]
        async fn oversized_frames_are_refused() {
            let node = serve("0.1.0").await;
            let mut ws = connect(&node.url).await;
            let big = vec![0u8; MAX_FRAME_BYTES + 1];
            let _ = ws.send(WsMessage::Binary(big.into())).await;
            assert!(rest(&mut ws).await.0.is_empty());
        }

        #[tokio::test(start_paused = true)]
        async fn a_silent_socket_is_closed_after_the_hello_timeout() {
            let node = serve("0.1.0").await;
            let mut ws = connect(&node.url).await;
            assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Policy)));
        }

        #[tokio::test]
        async fn a_draining_node_asks_new_apps_to_reconnect_later() {
            let node = serve("0.1.0").await;
            let _ = node.shutdown.run().await;
            let mut ws = connect(&node.url).await;
            let (bodies, code) = rest(&mut ws).await;
            assert_eq!(bodies, vec![reconnect(DRAINING_RETRY_MS).body.unwrap()]);
            assert_eq!(code, Some(CloseCode::Away));
        }
    }

    #[test]
    fn long_versions_are_cut_for_logs() {
        assert_eq!(truncated("0.1.0"), "0.1.0");
        assert_eq!(truncated(&"é".repeat(100)).chars().count(), MAX_VERSION_LEN);
    }
}
