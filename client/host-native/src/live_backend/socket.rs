//! The driver's one socket to the server's gateway: opening it (TCP
//! without Nagle, TLS for `wss://` over rustls with the ring provider and
//! the Mozilla roots, the WebSocket upgrade with the envelope's frame
//! limit), reading, writing and letting it go. What to do with it, and
//! when, is the `Connection`'s; this only moves bytes.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_client_protocol::connection::{Closed, Socket};
use kizuna_contract_envelope::MAX_FRAME_BYTES;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

use crate::gateway::{endpoint, server_name, tls_config};

/// The bytes under the socket: plain TCP or TLS.
pub(super) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
type Ws = WebSocketStream<Box<dyn Io>>;

/// An opening under way: the upgraded socket, or how it failed.
type Opening = Pin<Box<dyn Future<Output = Result<Box<Ws>, Closed>> + Send>>;

/// The one socket the driver holds (the `Connection` asks for one at a
/// time; asking for the next lets the last go).
pub(super) enum Link {
    /// None.
    Idle,
    /// Being opened.
    Opening(Socket, Opening),
    /// Up (boxed: a socket is far bigger than the other states).
    Open(Socket, Box<Ws>),
}

/// What happened on the socket.
pub(super) enum News {
    /// It is up (upgraded).
    Opened(Socket),
    /// A binary message.
    Received(Socket, tungstenite::Bytes),
    /// Anything else (text, a WebSocket ping or pong): the server is there.
    Heard(Socket),
    /// It closed, broke, or never opened; it is let go of.
    Closed(Socket, Closed),
}

impl Link {
    /// Starts opening `socket` to `url`, letting any other go.
    pub(super) fn open(&mut self, socket: Socket, url: &str) {
        *self = Self::Opening(socket, Box::pin(open(url.to_owned())));
    }

    /// The next thing that happens on the socket; never, with none.
    /// Cancel-safe: an opening is kept, and reading loses nothing.
    pub(super) async fn next(&mut self) -> News {
        match self {
            Self::Idle => std::future::pending::<News>().await,
            Self::Opening(socket, opening) => {
                let socket = *socket;
                let opened = opening.as_mut().await;
                match opened {
                    Ok(ws) => {
                        *self = Self::Open(socket, ws);
                        News::Opened(socket)
                    }
                    Err(how) => {
                        *self = Self::Idle;
                        News::Closed(socket, how)
                    }
                }
            }
            Self::Open(socket, ws) => {
                let socket = *socket;
                let message = ws.next().await;
                match message {
                    Some(Ok(Message::Binary(bytes))) => News::Received(socket, bytes),
                    Some(Ok(Message::Close(_)) | Err(_)) | None => {
                        *self = Self::Idle;
                        News::Closed(socket, Closed::Lost)
                    }
                    Some(Ok(_)) => News::Heard(socket),
                }
            }
        }
    }

    /// Writes one binary message on `socket` if it is the one up, taking
    /// no longer than `limit`. False: the write failed or took too long
    /// (a server that stopped reading), and the socket is let go of.
    pub(super) async fn write(&mut self, socket: Socket, bytes: Vec<u8>, limit: Duration) -> bool {
        let Self::Open(open, ws) = self else {
            return true;
        };
        if *open != socket {
            return true;
        }
        let sent = tokio::time::timeout(limit, ws.send(Message::Binary(bytes.into()))).await;
        if matches!(sent, Ok(Ok(()))) {
            return true;
        }
        *self = Self::Idle;
        false
    }

    /// Says goodbye on `socket` (a close frame), taking no longer than
    /// `limit`, then lets it go.
    pub(super) async fn close(&mut self, socket: Socket, limit: Duration) {
        if let Self::Open(open, ws) = self
            && *open == socket
        {
            // The stream's own close (a close frame), not `SinkExt`'s.
            let _ = tokio::time::timeout(limit, (**ws).close(None)).await;
        }
        self.abandon(socket);
    }

    /// Lets `socket` go at once, open or opening.
    pub(super) fn abandon(&mut self, socket: Socket) {
        if self.socket() == Some(socket) {
            *self = Self::Idle;
        }
    }

    const fn socket(&self) -> Option<Socket> {
        match self {
            Self::Idle => None,
            Self::Opening(socket, _) | Self::Open(socket, _) => Some(*socket),
        }
    }
}

/// TCP, TLS (for `wss://`) and the upgrade. The `Connection` times the
/// whole opening (its connect timeout), so none here.
async fn open(url: String) -> Result<Box<Ws>, Closed> {
    let lost = |_| Closed::Lost;
    let (host, port, secure) = endpoint(&url).map_err(lost)?;
    let tcp = tokio::net::TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|_| Closed::Lost)?;
    let _ = tcp.set_nodelay(true);
    let stream: Box<dyn Io> = if secure {
        let tls = tokio_rustls::TlsConnector::from(tls_config().map_err(lost)?)
            .connect(server_name(&host).map_err(lost)?, tcp)
            .await
            .map_err(|_| Closed::Lost)?;
        Box::new(tls)
    } else {
        Box::new(tcp)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let (ws, _) = tokio_tungstenite::client_async_with_config(url.as_str(), stream, Some(config))
        .await
        .map_err(|e| match e {
            tungstenite::Error::Http(response) if response.status().as_u16() == 429 => {
                Closed::TooManyRequests {
                    retry_after: response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned),
                }
            }
            _ => Closed::Lost,
        })?;
    Ok(Box::new(ws))
}
