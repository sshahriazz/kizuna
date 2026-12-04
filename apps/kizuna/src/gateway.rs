//! The WebSocket gateway at `/ws` (docs/01 §5.2, docs/02 §9.2, ADR 035).
//!
//! Slice 2.2 builds the version handshake only. The client opens the
//! socket and sends one `Hello` (binary protobuf `Frame`). The server answers
//! once and closes:
//!
//! | The client | The answer |
//! |---|---|
//! | speaks an older protocol, or its version is below `[clients] min_version` | `Control.UpdateRequired` (the app shows "Update Kizuna") |
//! | speaks a newer protocol | close `1002` (this server is older than the app) |
//! | sends no `Hello` within 5 s, text, or bytes that don't decode | close `1002`/`1003`/`1008` |
//! | otherwise | `Welcome` (protocol, server version, minimum version, heartbeat) |
//! | while the node is draining | `Control.Reconnect` |
//!
//! Sessions, heartbeats and rate limits come in slice 2.3; until then the
//! socket closes after the answer. Tokens in `Hello` are never logged.
//!
//! Metric: `kizuna.gateway.handshakes{outcome}` (outcome: `welcome`,
//! `update_required`, `refused`, `timeout`, `draining`, `panicked`).

use std::cmp::Ordering;
use std::sync::OnceLock;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::response::Response;
use kizuna_contract_envelope::v1::control;
use kizuna_contract_envelope::{
    Body, Control, Frame, Hello, MAX_FRAME_BYTES, PROTOCOL, Reconnect, UpdateRequired, Welcome,
    decode, encode, frame,
};
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;

use crate::http::AppState;

/// How long a new socket may take to send its `Hello`.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// How often a session sends a heartbeat (told to the client in `Welcome`).
pub const HEARTBEAT_INTERVAL_MS: u32 = 25_000;
/// How long a client waits before reconnecting to a draining node.
pub const DRAINING_RETRY_MS: u32 = 2_000;
/// The longest client version string kept for logs.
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
        // Sessions start in slice 2.3.
        session_id: Vec::new(),
        resync: false,
    })
}

/// `GET /ws`: upgrades, then runs the handshake on the socket.
pub async fn upgrade(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let limit = MAX_FRAME_BYTES;
    ws.max_message_size(limit)
        .max_frame_size(limit)
        .on_upgrade(move |socket| handshake(socket, state))
}

async fn handshake(mut socket: WebSocket, state: AppState) {
    if state.shutdown.is_stopping() {
        let reconnect = Control {
            action: Some(control::Action::Reconnect(Reconnect {
                after_ms: DRAINING_RETRY_MS,
            })),
        };
        reply(&mut socket, frame(Body::Control(reconnect))).await;
        close(socket, close_code::AWAY, "draining").await;
        record("draining");
        return;
    }
    let first = match tokio::time::timeout(HELLO_TIMEOUT, first_frame(&mut socket)).await {
        Err(_) => {
            close(socket, close_code::POLICY, "no hello").await;
            record("timeout");
            return;
        }
        Ok(Err((code, reason))) => {
            close(socket, code, reason).await;
            record("refused");
            return;
        }
        Ok(Ok(frame)) => frame,
    };
    let protocol = first.v;
    let Some(Body::Hello(hello)) = first.body else {
        close(socket, close_code::PROTOCOL, "expected hello").await;
        record("refused");
        return;
    };
    // Deciding is the handler: a panic fails this socket only.
    let decided = kizuna_kernel::handler::run("ws.hello", async {
        admit(&state.gateway, protocol, &hello)
    })
    .await;
    let admission = match decided {
        Ok(admission) => admission,
        Err(panicked) => {
            tracing::error!(error = %panicked, "ws handshake panicked");
            close(socket, close_code::ERROR, "internal error").await;
            record("panicked");
            return;
        }
    };
    let device = hello.device.unwrap_or_default();
    tracing::info!(
        outcome = admission.outcome(),
        protocol,
        client_version = %truncated(&hello.client_version),
        platform = %truncated(&device.platform),
        channel = %truncated(&device.channel),
        "ws handshake"
    );
    record(admission.outcome());
    match admission {
        Admission::Welcome(welcome) => {
            reply(&mut socket, frame(Body::Welcome(welcome))).await;
            close(socket, close_code::NORMAL, "no sessions yet").await;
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

fn truncated(s: &str) -> &str {
    match s.char_indices().nth(MAX_VERSION_LEN) {
        Some((at, _)) => &s[..at],
        None => s,
    }
}

fn record(outcome: &'static str) {
    static HANDSHAKES: OnceLock<Counter<u64>> = OnceLock::new();
    HANDSHAKES
        .get_or_init(|| {
            opentelemetry::global::meter("kizuna")
                .u64_counter("kizuna.gateway.handshakes")
                .with_description("WebSocket version handshakes, by outcome")
                .build()
        })
        .add(1, &[KeyValue::new("outcome", outcome)]);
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

    /// Over a real socket: the router, the upgrade and the frames.
    mod socket {
        use futures_util::{SinkExt as _, StreamExt as _};
        use kizuna_contract_envelope::{Device, WS_PATH};
        use kizuna_health::Monitor;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

        use super::*;

        type Client = tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >;

        /// Serves the real router on a spare port; the state's shutdown handle.
        async fn serve(min: &str) -> (String, kizuna_kernel::Shutdown) {
            let mut state = AppState::basic(Monitor::new(Vec::new(), Duration::from_secs(1)));
            state.gateway = policy(min);
            let shutdown = state.shutdown.clone();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}{WS_PATH}", listener.local_addr().unwrap());
            tokio::spawn(axum::serve(listener, crate::http::router(state)).into_future());
            (url, shutdown)
        }

        async fn connect(url: &str) -> Client {
            tokio_tungstenite::connect_async(url).await.unwrap().0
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
            ws.send(WsMessage::Binary(encode(&f).into())).await.unwrap();
        }

        /// The answer frame (if any) and the close code.
        async fn answer(ws: &mut Client) -> (Option<Body>, Option<CloseCode>) {
            let mut body = None;
            while let Some(Ok(msg)) = ws.next().await {
                match msg {
                    WsMessage::Binary(b) => body = decode(&b).unwrap().body,
                    WsMessage::Close(c) => return (body, c.map(|c| c.code)),
                    _ => {}
                }
            }
            (body, None)
        }

        #[tokio::test]
        async fn a_current_app_gets_welcome_then_a_normal_close() {
            let (url, _) = serve("0.1.0").await;
            let mut ws = connect(&url).await;
            send_hello(&mut ws, PROTOCOL, "0.1.0").await;
            let (body, code) = answer(&mut ws).await;
            let Some(Body::Welcome(w)) = body else {
                panic!("welcome, got {body:?}")
            };
            assert_eq!(
                (w.protocol, w.min_client_version.as_str()),
                (PROTOCOL, "0.1.0")
            );
            assert_eq!(code, Some(CloseCode::Normal));
        }

        #[tokio::test]
        async fn a_too_old_app_is_told_where_to_update() {
            let (url, _) = serve("0.3.0").await;
            let mut ws = connect(&url).await;
            send_hello(&mut ws, PROTOCOL, "0.2.9").await;
            let (body, code) = answer(&mut ws).await;
            let Some(Body::Control(Control {
                action: Some(control::Action::UpdateRequired(u)),
            })) = body
            else {
                panic!("update required, got {body:?}")
            };
            assert_eq!(u.min_client_version, "0.3.0");
            assert_eq!(u.release_url, "https://example.com/releases");
            assert_eq!(code, Some(CloseCode::Policy));
        }

        #[tokio::test]
        async fn garbage_text_and_non_hello_frames_are_closed_without_an_answer() {
            let (url, _) = serve("0.1.0").await;
            let mut ws = connect(&url).await;
            ws.send(WsMessage::Binary(vec![0xff, 0xff, 0xff].into()))
                .await
                .unwrap();
            assert_eq!(answer(&mut ws).await, (None, Some(CloseCode::Protocol)));

            let mut ws = connect(&url).await;
            ws.send(WsMessage::Text("hello".into())).await.unwrap();
            assert_eq!(answer(&mut ws).await, (None, Some(CloseCode::Unsupported)));

            let mut ws = connect(&url).await;
            let heartbeat = encode(&frame(Body::Heartbeat(Default::default())));
            ws.send(WsMessage::Binary(heartbeat.into())).await.unwrap();
            assert_eq!(answer(&mut ws).await, (None, Some(CloseCode::Protocol)));

            let mut ws = connect(&url).await;
            send_hello(&mut ws, PROTOCOL + 1, "0.1.0").await;
            assert_eq!(answer(&mut ws).await, (None, Some(CloseCode::Protocol)));
        }

        #[tokio::test]
        async fn oversized_frames_are_refused() {
            let (url, _) = serve("0.1.0").await;
            let mut ws = connect(&url).await;
            let big = vec![0u8; MAX_FRAME_BYTES + 1];
            let _ = ws.send(WsMessage::Binary(big.into())).await;
            assert_eq!(answer(&mut ws).await.0, None);
        }

        #[tokio::test(start_paused = true)]
        async fn a_silent_socket_is_closed_after_the_hello_timeout() {
            let (url, _) = serve("0.1.0").await;
            let mut ws = connect(&url).await;
            assert_eq!(answer(&mut ws).await, (None, Some(CloseCode::Policy)));
        }

        #[tokio::test]
        async fn a_draining_node_asks_the_app_to_reconnect_later() {
            let (url, shutdown) = serve("0.1.0").await;
            let _ = shutdown.run().await;
            let mut ws = connect(&url).await;
            let (body, code) = answer(&mut ws).await;
            assert_eq!(
                body,
                Some(Body::Control(Control {
                    action: Some(control::Action::Reconnect(Reconnect {
                        after_ms: DRAINING_RETRY_MS
                    })),
                }))
            );
            assert_eq!(code, Some(CloseCode::Away));
        }
    }

    #[test]
    fn long_versions_are_cut_for_logs() {
        assert_eq!(truncated("0.1.0"), "0.1.0");
        assert_eq!(truncated(&"é".repeat(100)).chars().count(), MAX_VERSION_LEN);
    }
}
