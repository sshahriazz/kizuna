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
//! | otherwise | `Welcome` (session id, protocol, server version, minimum version, heartbeat), and the session starts |
//!
//! The session (slice 2.3) is one task per connection ([`session`]):
//! heartbeats both ways, commands with per-class rate limits, and a clean
//! end on idle, flood, protocol errors, an operator's close or the node
//! stopping. Sessions are anonymous until sign-in (3.1): `Hello`'s tokens
//! are ignored and never logged. [`registry`] holds the open ones.
//!
//! Metrics: [`metrics`].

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
    Body, Control, Frame, Hello, MAX_FRAME_BYTES, PROTOCOL, Reconnect, UpdateRequired, Welcome,
    decode, encode, frame,
};

use crate::http::AppState;
use limits::IpLimits;
use registry::Sessions;

/// How long a new socket may take to send its `Hello`.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// How often each side sends a heartbeat (told to the client in `Welcome`).
pub const HEARTBEAT_INTERVAL_MS: u32 = 25_000;
/// How long a client waits before reconnecting to a draining node.
pub const DRAINING_RETRY_MS: u32 = 2_000;
/// How long a client waits before trying a full node again.
pub const FULL_RETRY_MS: u32 = 15_000;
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
    let ip = limits::client_ip(peer, &headers, gw.0.client_ip_header.as_deref());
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
    metrics::handshake(admission.outcome());
    match admission {
        Admission::Welcome(mut welcome) => {
            let (registered, closed) = gw.sessions().register(ip, version, platform);
            let id = registered.id();
            welcome.session_id = id.as_bytes().to_vec();
            reply(&mut socket, frame(Body::Welcome(welcome))).await;
            tracing::info!(session = %id, "session opened");
            let started = tokio::time::Instant::now();
            let reason = session::run(
                socket,
                session::Context {
                    heartbeat: gw.0.heartbeat,
                    idle_timeout: gw.0.idle_timeout,
                    stopping: state.shutdown.stopping(),
                    closed,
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

        async fn send_hello(ws: &mut Client, v: u32, version: &str) {
            let mut f = frame(Body::Hello(Hello {
                client_version: version.to_owned(),
                device: Some(Device {
                    platform: "macos".into(),
                    os_version: "26.2".into(),
                    channel: "dev".into(),
                }),
                session_token: b"never-logged".to_vec(),
                ..Hello::default()
            }));
            f.v = v;
            send(ws, &f).await;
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
