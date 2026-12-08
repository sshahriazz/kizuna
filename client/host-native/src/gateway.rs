//! The version handshake with the server's WebSocket gateway (slice 2.2,
//! ADR 035): open `/ws`, send `Hello` with this build's version, read the
//! answer.
//!
//! Blocking by design, like [`crate::health`]: callers run it on a
//! background thread. `wss://` runs over rustls with the ring provider and
//! the Mozilla roots (the same TLS stack as the HTTP client), so the
//! desktop needs no C toolchain on any platform.
//!
//! The session that stays open after the answer is
//! [`crate::live_backend`]'s (slice 2.3); this one closes it, and serves
//! Diagnostics and the start-up version check.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_envelope::v1::control;
use kizuna_contract_envelope::{
    Body, Device, Hello, MAX_FRAME_BYTES, PROTOCOL, WS_PATH, decode, encode, frame,
};
use tungstenite::Message;
use tungstenite::protocol::WebSocketConfig;

/// What the server said to this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handshake {
    /// The server accepts this build.
    Accepted {
        protocol: u32,
        server_version: String,
        min_client_version: String,
        heartbeat_interval_ms: u32,
    },
    /// This build is too old: the person must update.
    UpdateRequired {
        min_client_version: String,
        release_url: String,
    },
    /// The server is restarting; try again after this long.
    TryLater { after_ms: u32 },
    /// The server closed the socket without accepting (its reason).
    Refused(String),
    /// No answer: connection refused, timeout, no gateway, bad TLS.
    Failed(String),
}

impl Handshake {
    /// One line for Diagnostics.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Accepted { protocol, .. } => format!("v{protocol} (accepted)"),
            Self::UpdateRequired {
                min_client_version, ..
            } => format!("update required: {min_client_version} or later"),
            Self::TryLater { after_ms } => format!("server restarting, retry in {after_ms} ms"),
            Self::Refused(reason) => format!("refused: {reason}"),
            Self::Failed(reason) => format!("no handshake: {reason}"),
        }
    }
}

/// The gateway URL for a server base URL (`http` → `ws`, `https` → `wss`).
///
/// # Errors
/// The base URL is not `http://` or `https://`.
pub fn ws_url(base_url: &str) -> Result<String, String> {
    let base = base_url.trim_end_matches('/');
    let (scheme, rest) = if let Some(rest) = base.strip_prefix("https://") {
        ("wss", rest)
    } else if let Some(rest) = base.strip_prefix("http://") {
        ("ws", rest)
    } else {
        return Err(format!("{base_url} is not an http:// or https:// address"));
    };
    Ok(format!("{scheme}://{rest}{WS_PATH}"))
}

/// Says hello to the gateway of `base_url` as this build
/// ([`kizuna_build_info::RELEASE`] on [`kizuna_build_info::CHANNEL`]).
#[must_use]
pub fn handshake(base_url: &str, timeout: Duration) -> Handshake {
    handshake_as(base_url, kizuna_build_info::RELEASE, timeout)
}

/// [`handshake`] claiming to be `client_version` (tests, the update screen's preview).
#[must_use]
pub fn handshake_as(base_url: &str, client_version: &str, timeout: Duration) -> Handshake {
    match try_handshake(base_url, client_version, timeout) {
        Ok(answer) | Err(answer) => answer,
    }
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

fn try_handshake(
    base_url: &str,
    client_version: &str,
    timeout: Duration,
) -> Result<Handshake, Handshake> {
    let url = ws_url(base_url).map_err(Handshake::Failed)?;
    let (host, port, secure) = endpoint(&url).map_err(Handshake::Failed)?;

    let tcp = connect(&host, port, timeout).map_err(Handshake::Failed)?;
    let stream: Box<dyn Stream> = if secure {
        Box::new(tls(&host, tcp).map_err(Handshake::Failed)?)
    } else {
        Box::new(tcp)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let (mut ws, _) = tungstenite::client::client_with_config(url.as_str(), stream, Some(config))
        .map_err(|e| Handshake::Failed(handshake_error(&e)))?;

    ws.send(Message::Binary(encode(&hello(client_version, None)).into()))
        .map_err(|e| Handshake::Failed(short(&e.to_string())))?;

    let answer = loop {
        match ws.read() {
            Ok(Message::Binary(bytes)) => match decode(&bytes) {
                Ok(f) => break answer_to(f.body),
                Err(e) => break Handshake::Failed(format!("unreadable answer ({e})")),
            },
            Ok(Message::Close(close)) => {
                break Handshake::Refused(close.map_or_else(
                    || "closed without a reason".to_owned(),
                    |c| c.reason.to_string(),
                ));
            }
            Ok(_) => {}
            Err(e) => break Handshake::Failed(short(&e.to_string())),
        }
    };
    // Finish the close politely; the answer stands either way.
    let _ = ws.close(None);
    while ws.read().is_ok() {}
    Ok(answer)
}

fn answer_to(body: Option<Body>) -> Handshake {
    match body {
        Some(Body::Welcome(w)) => Handshake::Accepted {
            protocol: w.protocol,
            server_version: w.server_version,
            min_client_version: w.min_client_version,
            heartbeat_interval_ms: w.heartbeat_interval_ms,
        },
        Some(Body::Control(c)) => match c.action {
            Some(control::Action::UpdateRequired(u)) => Handshake::UpdateRequired {
                min_client_version: u.min_client_version,
                release_url: u.release_url,
            },
            Some(control::Action::Reconnect(r)) => Handshake::TryLater {
                after_ms: r.after_ms,
            },
            _ => Handshake::Failed("unexpected control frame".to_owned()),
        },
        _ => Handshake::Failed("unexpected answer to hello".to_owned()),
    }
}

fn connect(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("can't resolve {host} ({e})"))?;
    let mut last = format!("{host} has no address");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(tcp) => {
                tcp.set_read_timeout(Some(timeout))
                    .and_then(|()| tcp.set_write_timeout(Some(timeout)))
                    .map_err(|e| e.to_string())?;
                let _ = tcp.set_nodelay(true);
                return Ok(tcp);
            }
            Err(e) => last = short(&e.to_string()),
        }
    }
    Err(last)
}

/// TLS for the gateway: rustls with the ring provider and the Mozilla
/// roots (shared with [`crate::live_backend`]).
pub(crate) fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(config))
}

/// The host name TLS checks the certificate against.
pub(crate) fn server_name(host: &str) -> Result<rustls::pki_types::ServerName<'static>, String> {
    rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|e| format!("bad server name ({e})"))
}

fn tls(
    host: &str,
    tcp: TcpStream,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
    let conn = rustls::ClientConnection::new(tls_config()?, server_name(host)?)
        .map_err(|e| e.to_string())?;
    Ok(rustls::StreamOwned::new(conn, tcp))
}

/// Where `url` (`ws://` or `wss://`) points: host (no brackets), port,
/// and whether it is TLS.
pub(crate) fn endpoint(url: &str) -> Result<(String, u16, bool), String> {
    let uri: tungstenite::http::Uri = url
        .parse()
        .map_err(|e| format!("bad server address ({e})"))?;
    let secure = uri.scheme_str() == Some("wss");
    let host = uri
        .host()
        .ok_or_else(|| "the server address has no host".to_owned())?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    Ok((host, port, secure))
}

/// What this build tells the server about itself, and who is signed in.
pub(crate) fn hello(
    client_version: &str,
    session_token: Option<&str>,
) -> kizuna_contract_envelope::Frame {
    frame(Body::Hello(Hello {
        client_version: client_version.to_owned(),
        session_token: session_token.unwrap_or_default().as_bytes().to_vec(),
        device: Some(Device {
            platform: std::env::consts::OS.to_owned(),
            os_version: String::new(),
            channel: kizuna_build_info::CHANNEL.to_owned(),
        }),
        ..Hello::default()
    }))
}

fn handshake_error<S: tungstenite::handshake::HandshakeRole>(
    e: &tungstenite::HandshakeError<S>,
) -> String {
    match e {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)) => format!(
            "the server has no gateway at {WS_PATH} (HTTP {})",
            response.status().as_u16()
        ),
        tungstenite::HandshakeError::Failure(e) => short(&e.to_string()),
        tungstenite::HandshakeError::Interrupted(_) => "interrupted".to_owned(),
    }
}

pub(crate) fn short(message: &str) -> String {
    let lower = message.to_lowercase();
    if lower.contains("connection refused") {
        "connection refused (is `kizuna serve` running?)".to_owned()
    } else if lower.contains("timed out") || lower.contains("would block") {
        "timed out".to_owned()
    } else {
        message.to_owned()
    }
}

/// The protocol this build speaks (for Diagnostics).
pub const CLIENT_PROTOCOL: u32 = PROTOCOL;

#[cfg(test)]
mod tests {
    use super::*;
    use kizuna_contract_envelope::{Control, Frame, UpdateRequired, Welcome};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A one-socket gateway: reads the hello, then sends `answer` (if any) and closes.
    fn gateway(answer: Option<Frame>) -> (String, mpsc::Receiver<Hello>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            if let Ok(Message::Binary(b)) = ws.read()
                && let Some(Body::Hello(h)) = decode(&b).unwrap().body
            {
                let _ = tx.send(h);
            }
            if let Some(f) = answer {
                ws.send(Message::Binary(encode(&f).into())).unwrap();
            }
            let _ = ws.close(None);
            while ws.read().is_ok() {}
        });
        (url, rx)
    }

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn ws_urls_follow_the_http_scheme() {
        assert_eq!(
            ws_url("http://127.0.0.1:7400").unwrap(),
            "ws://127.0.0.1:7400/ws"
        );
        assert_eq!(
            ws_url("https://kizuna-dev.bitbound.app/").unwrap(),
            "wss://kizuna-dev.bitbound.app/ws"
        );
        assert!(ws_url("ftp://example.com").is_err());
    }

    #[test]
    fn a_welcome_is_accepted_and_hello_names_this_build() {
        let (url, hello) = gateway(Some(frame(Body::Welcome(Welcome {
            protocol: PROTOCOL,
            server_version: "0.1.0 (abc)".into(),
            min_client_version: "0.1.0".into(),
            heartbeat_interval_ms: 25_000,
            ..Welcome::default()
        }))));
        assert_eq!(
            handshake(&url, T),
            Handshake::Accepted {
                protocol: PROTOCOL,
                server_version: "0.1.0 (abc)".into(),
                min_client_version: "0.1.0".into(),
                heartbeat_interval_ms: 25_000,
            }
        );
        let hello = hello.recv().unwrap();
        assert_eq!(hello.client_version, kizuna_build_info::RELEASE);
        let device = hello.device.unwrap();
        assert_eq!(device.platform, std::env::consts::OS);
        assert_eq!(device.channel, kizuna_build_info::CHANNEL);
        assert!(hello.session_token.is_empty());
    }

    #[test]
    fn update_required_carries_the_version_and_the_link() {
        let (url, _) = gateway(Some(frame(Body::Control(Control {
            action: Some(control::Action::UpdateRequired(UpdateRequired {
                min_client_version: "0.4.0".into(),
                release_url: "https://example.com/releases".into(),
                protocol: PROTOCOL,
            })),
        }))));
        assert_eq!(
            handshake(&url, T),
            Handshake::UpdateRequired {
                min_client_version: "0.4.0".into(),
                release_url: "https://example.com/releases".into(),
            }
        );
    }

    #[test]
    fn a_close_without_an_answer_is_refused() {
        let (url, _) = gateway(None);
        assert!(matches!(handshake(&url, T), Handshake::Refused(_)));
    }

    #[test]
    fn no_server_or_no_gateway_fails_with_a_reason() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let Handshake::Failed(reason) = handshake(&format!("http://127.0.0.1:{port}"), T) else {
            panic!("failed");
        };
        assert!(reason.contains("refused"), "{reason}");

        // An HTTP server without /ws (an older kizuna).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = tcp.read(&mut buf);
            let _ = tcp.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
        });
        let Handshake::Failed(reason) = handshake(&url, T) else {
            panic!("failed");
        };
        assert!(reason.contains("HTTP 404"), "{reason}");
    }

    #[test]
    fn summaries_read_well() {
        assert_eq!(
            Handshake::Accepted {
                protocol: 0,
                server_version: String::new(),
                min_client_version: String::new(),
                heartbeat_interval_ms: 0
            }
            .summary(),
            "v0 (accepted)"
        );
        assert_eq!(
            Handshake::UpdateRequired {
                min_client_version: "0.2.0".into(),
                release_url: String::new()
            }
            .summary(),
            "update required: 0.2.0 or later"
        );
    }
}
