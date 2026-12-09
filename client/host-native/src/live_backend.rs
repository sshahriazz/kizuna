//! The live connection (slice 2.3; docs/02 §8, §9): one WebSocket to the
//! server's gateway, kept open, behind the same [`Backend`] calls as the
//! mock.
//!
//! The socket lives on its own thread with a small Tokio runtime; the app
//! talks to it through channels and is woken by [`Backend::news`]. What it
//! does:
//!
//! - **Connect:** `Hello` with this build's version; `Welcome` brings
//!   [`Event::Welcome`] and `Connected` (the first round trip is the
//!   `Hello` → `Welcome` time).
//! - **Heartbeats:** every interval the server named it sends a
//!   `Heartbeat` and a ping (the round trip shown in the status bar). A
//!   server silent for 2½ intervals is gone: reconnect.
//! - **Reconnect:** full-jitter backoff ([`BACKOFF_BASE`] doubling, up to
//!   [`BACKOFF_MAX`]); a server that says when (`Control.Reconnect`, HTTP
//!   429 `Retry-After`) is believed. Retry (`retry_now`) skips the wait.
//! - **Outbox:** commands sent while not connected are `Queued` and go out
//!   once it is; commands without an answer when the connection dropped go
//!   again, with the same idempotency key.
//! - **Retry** ([`Backend::resend`], slice 6.3): a command the server
//!   refused goes again under its own id, so with its own key (the key is
//!   the run's prefix ‖ the id): a send that did commit (its answer lost)
//!   is answered with its first result, never posted twice.
//! - **Too old:** `Control.UpdateRequired` brings
//!   [`Event::UpdateRequired`] and it stops trying until Retry.
//! - **Signed in:** `Hello` carries the session token ([`Backend::set_session`],
//!   which reconnects at once); `Welcome` names the person. A token the
//!   server no longer takes (`Control.SignedOut`) brings
//!   [`Event::SignedOut`], and it connects again signed out (ping only).
//!
//! **Time:** the thread keeps this computer's `Instant`s; the app's
//! [`Moment`]s are its own. A reconnect's time crosses over at
//! [`Backend::poll`], as the wait left after the caller's `now`.

use std::sync::{Arc, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use kizuna_client_protocol::wire::{self, Unread};
use kizuna_contract_envelope::v1::reply;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, mpsc};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite;

use self::conn::Conn;
use crate::gateway::{endpoint, ws_url};
use kizuna_client_core::backend::{
    Backend, BackendError, Command, CommandId, Event, Push, Refusal, Reply, SignedOutReason, Status,
};
use kizuna_client_core::time::Moment;

mod conn;

/// Opening a connection (TCP, TLS, upgrade, `Welcome`) gives up after this.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The first reconnect waits up to twice this; each attempt doubles it…
pub const BACKOFF_BASE: Duration = Duration::from_millis(250);
/// …up to this.
pub const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// The connection's own pings (round trip) have this bit in their id, so
/// they never meet the app's commands.
const PING_BIT: u64 = 1 << 63;

/// The bytes under the socket: plain TCP or TLS.
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
type Ws = WebSocketStream<Box<dyn Io>>;

/// From the app to the connection thread.
enum ToConn {
    Send(CommandId, Command),
    RetryNow,
    /// Connect as this session from now on (`None`: signed out).
    Session(Option<String>),
}

/// A connection to the server's gateway. Dropping it closes the socket
/// and ends its thread.
pub struct LiveBackend {
    to_conn: mpsc::UnboundedSender<ToConn>,
    events: std_mpsc::Receiver<FromConn>,
    news: Arc<Notify>,
    status: Status,
    next_id: CommandId,
    /// Answers made here (the thread is gone).
    local: Vec<Event>,
}

impl LiveBackend {
    /// Starts connecting to the server at `base_url` (`http(s)://…`) as
    /// this build.
    ///
    /// # Errors
    /// The address is not a server address, or the thread can't start.
    pub fn start(base_url: &str) -> Result<Self, String> {
        Self::start_as(base_url, kizuna_build_info::RELEASE)
    }

    /// [`LiveBackend::start`] claiming to be `client_version` (tests).
    ///
    /// # Errors
    /// As [`LiveBackend::start`].
    pub fn start_as(base_url: &str, client_version: &str) -> Result<Self, String> {
        Self::start_with(base_url, client_version, None)
    }

    /// [`LiveBackend::start_as`], signed in as `session_token` from the
    /// first `Hello`.
    ///
    /// # Errors
    /// As [`LiveBackend::start`].
    pub fn start_with(
        base_url: &str,
        client_version: &str,
        session_token: Option<String>,
    ) -> Result<Self, String> {
        let url = ws_url(base_url)?;
        endpoint(&url)?;
        let (to_conn, rx) = mpsc::unbounded_channel();
        let (tx, events) = std_mpsc::channel();
        let news = Arc::new(Notify::new());
        let out = Out {
            tx,
            news: news.clone(),
        };
        let conn = Conn::new(url, client_version.to_owned(), session_token, rx, out);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("can't start the connection ({e})"))?;
        std::thread::Builder::new()
            .name("kizuna-live".to_owned())
            .spawn(move || runtime.block_on(conn.run()))
            .map_err(|e| format!("can't start the connection ({e})"))?;
        Ok(Self {
            to_conn,
            events,
            news,
            status: Status::Connecting,
            next_id: 1,
            local: Vec::new(),
        })
    }
}

impl Backend for LiveBackend {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        if self.to_conn.send(ToConn::Send(id, command)).is_err() {
            self.local
                .push(Event::Reply(id, Err(Refusal::NotConnected.into())));
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, _now: Moment) {
        let why = if id == 0 || id >= self.next_id {
            Refusal::NotResent
        } else if self.to_conn.send(ToConn::Send(id, command)).is_err() {
            Refusal::NotConnected
        } else {
            return;
        };
        self.local.push(Event::Reply(id, Err(why.into())));
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.local);
        let read = Instant::now();
        events.extend(self.events.try_iter().map(|from| from.at(now, read)));
        for event in &events {
            if let Event::Status(status) = event {
                self.status = *status;
            }
        }
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        None
    }

    fn status(&self) -> Status {
        self.status
    }

    fn retry_now(&mut self, _now: Moment) {
        let _ = self.to_conn.send(ToConn::RetryNow);
    }

    fn set_session(&mut self, token: Option<String>) {
        let _ = self.to_conn.send(ToConn::Session(token));
    }

    fn news(&self) -> Option<Arc<Notify>> {
        Some(self.news.clone())
    }
}

/// What the connection thread hands the app: an event, or the reconnect
/// it waits for, timed on this computer's clock.
enum FromConn {
    Event(Event),
    Reconnecting { attempt: u32, retry_at: Instant },
}

impl FromConn {
    /// The event, polled at the caller's `now` when this computer's clock
    /// read `read`: a reconnect is due after the wait it has left.
    fn at(self, now: Moment, read: Instant) -> Event {
        match self {
            Self::Event(event) => event,
            Self::Reconnecting { attempt, retry_at } => Event::Status(Status::Reconnecting {
                attempt,
                retry_at: now + retry_at.saturating_duration_since(read),
            }),
        }
    }
}

/// Events to the app, and the nudge to come and get them.
struct Out {
    tx: std_mpsc::Sender<FromConn>,
    news: Arc<Notify>,
}

impl Out {
    fn emit(&self, event: Event) {
        self.hand_over(FromConn::Event(event));
    }

    /// Lost; trying again (`attempt` from 1) at `retry_at`.
    fn reconnecting(&self, attempt: u32, retry_at: Instant) {
        self.hand_over(FromConn::Reconnecting { attempt, retry_at });
    }

    fn hand_over(&self, from: FromConn) {
        let _ = self.tx.send(from);
        self.news.notify_one();
    }
}

/// How a connection (or an attempt at one) ended.
#[derive(Debug)]
enum End {
    /// Gone; try again after this long (else back off).
    Lost(Option<Duration>),
    UpdateRequired {
        min_client_version: String,
        release_url: String,
    },
    /// The server no longer takes the session: go on signed out.
    SignedOut(SignedOutReason),
    /// Connect again now (the session changed).
    Restart,
    /// The app dropped the backend.
    Stop,
}

/// The app's answer to `command` from the server's (the protocol's
/// reading). One that carries a bad id isn't understood, whole: an id is
/// never guessed or left out; the log says which answer, and why.
fn result(command: &Command, answer: Option<reply::Result>) -> Result<Reply, BackendError> {
    wire::reply(command, answer).map_err(|unread| {
        if let Unread::BadId { type_url, error } = &unread {
            warn(&format!("an answer ({type_url}) with a bad id: {error}"));
        }
        unread.into()
    })
}

/// A pushed event the app knows; others (from a newer server) are
/// skipped, and so is one this build can't read (undecodable, or with a
/// bad id, which the log names): nothing waits on a push, so there is
/// nobody to tell.
fn pushed(kind: &str, payload: &[u8]) -> Option<Push> {
    wire::push(kind, payload).unwrap_or_else(|e| {
        warn(&format!("a pushed {kind} with a bad id, skipped: {e}"));
        None
    })
}

/// Says what this build couldn't read: which answer or event, and why;
/// never its contents.
fn warn(message: &str) {
    eprintln!("kizuna: {message}");
}

/// Full jitter: a random wait up to [`BACKOFF_BASE`] × 2^attempt, capped.
fn backoff(attempt: u32) -> Duration {
    let ceiling = BACKOFF_BASE
        .saturating_mul(1 << attempt.min(16))
        .min(BACKOFF_MAX);
    Duration::from_millis(fastrand::u64(0..=millis(ceiling)))
}

/// A random part of `after_ms`, so clients told together don't return
/// together.
fn spread(after_ms: u32) -> Duration {
    Duration::from_millis(fastrand::u64(0..=u64::from(after_ms)))
}

/// HTTP 429's `Retry-After` (seconds), plus up to a second of jitter.
fn retry_after(headers: &tungstenite::http::HeaderMap) -> Duration {
    let seconds = headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(1)
        .min(millis(BACKOFF_MAX) / 1000);
    Duration::from_secs(seconds) + Duration::from_millis(fastrand::u64(0..1000))
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "live_backend_test_gateway.rs"]
mod test_gateway;

#[cfg(test)]
#[path = "live_backend_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "live_backend_signed_in_tests.rs"]
mod signed_in_tests;
