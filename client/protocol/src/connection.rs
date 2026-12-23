//! The connection to the server's gateway as a sans-IO state machine
//! (ADR 038, plan step C3.2; docs/02 §9.2, §9.3): what the live
//! backend's socket thread decides, without the socket, the clock or the
//! thread. The host opens, writes and closes sockets when told, passes in
//! what the socket did and the time (`now`), and wakes it at
//! [`Connection::next_wake`].
//!
//! - **Connect:** [`Output::Open`]; once the socket is up
//!   ([`Connection::opened`]) a `Hello` with this build and the session
//!   token; `Welcome` brings [`Event::Welcome`] and `Connected` (the first
//!   round trip is `Hello` → `Welcome`). No `Welcome` within
//!   [`CONNECT_TIMEOUT`] of the `Open` is a lost attempt.
//! - **Heartbeats:** every interval the server named, a `Heartbeat` and a
//!   ping (the round trip shown in the status bar). A server silent for
//!   2½ intervals at a beat is gone: reconnect.
//! - **Reconnect:** full-jitter backoff ([`BACKOFF_BASE`] doubling, up to
//!   [`BACKOFF_MAX`]); a server that says when (`Control.Reconnect`, HTTP
//!   429 `Retry-After`) is believed. [`Connection::retry_now`] skips the
//!   wait.
//! - **Outbox:** commands sent while not connected are `Queued` and go out
//!   once it is (but those the app's rule, [`Connection::queue_only`],
//!   lets go now or not at all); commands without an answer when the connection dropped go
//!   again, with the same idempotency key (the run's prefix ‖ the id; a
//!   send kept from an earlier run keeps that run's, O4), those the app's
//!   rule allows ([`Connection::resend_only`]: a command the server
//!   doesn't dedupe may have run, so it is answered "the connection
//!   stopped" instead, D11). At
//!   most [`MAX_UNANSWERED`] wait or are on their way: one more is refused
//!   at once, never queued (C11).
//! - **Retry** ([`Connection::resend`], slice 6.3): a command the server
//!   refused goes again under its own id, so with its own key: a send that
//!   did commit (its answer lost) is answered with its first result.
//! - **Too old:** `Control.UpdateRequired` brings [`Event::UpdateRequired`]
//!   (then `Suspended`: no connection, no attempts) and it stops trying
//!   until [`Connection::retry_now`].
//! - **Signed in:** `Hello` carries the session token
//!   ([`Connection::set_session`], which reconnects at once; commands
//!   typed as the person before are refused, never sent as the new one).
//!   A token the server no longer takes (`Control.SignedOut`) brings
//!   [`Event::SignedOut`], and it connects again signed out (ping only).
//! - **Resume** (slice 2.4, O1): `Hello` asks to resume the last session,
//!   so a blip replays what was missed, then [`Event::Replayed`]; the
//!   heartbeat's heads go to the app as [`Event::Heads`] (see `resume.rs`).
//! - **Resync:** the server's queue for this session overflowed and it
//!   skipped events (`Control.Resync`): [`Event::Resync`], and the app
//!   asks again for what it holds; the connection stays as it is.
//! - **Sleep, wake, a new network** ([`Connection::lifecycle`], plan step
//!   C5.2): asleep, it lets the socket go and times nothing; awake, it
//!   connects at once, the backoff starting over; a network change checks
//!   an open connection with a ping ([`CHECK_TIMEOUT`]) and replaces one
//!   that doesn't answer at once.
//!
//! Each socket it asks for has its own [`Socket`] id; what the host says
//! about a socket it has already let go of is ignored.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::time::Duration;

use kizuna_client_core::backend::{
    Command, CommandId, Event, IdempotencyKey, SignedOutReason, Status,
};
use kizuna_client_core::time::Moment;
use kizuna_contract_envelope::{Frame, encode};

pub use self::commands::idempotency_key;
use self::jitter::Jitter;
pub use self::jitter::{BACKOFF_BASE, BACKOFF_MAX, backoff_ceiling};
pub use self::lifecycle::CHECK_TIMEOUT;
pub use self::resume::ResumeTicket;
use crate::wire::ClientInfo;

mod commands;
mod jitter;
mod lifecycle;
mod resume;
mod session;
mod sign_in;

/// Opening a connection (TCP, TLS, upgrade, `Welcome`) gives up after this.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// A goodbye (close frame) to a socket already let go of is given up
/// after this, and the socket let go of at once ([`Connection::write_limit`]).
pub const GOODBYE_TIMEOUT: Duration = Duration::from_secs(1);

/// The connection's own pings (round trip) have this bit in their id, so
/// they never meet the app's commands.
pub const PING_BIT: u64 = 1 << 63;

/// The most commands the connection holds unanswered: waiting in its
/// outbox, or sent and not answered yet. One more is refused at once by
/// [`Connection::send`] (`Refusal::NotConnected`: nothing went, Retry
/// offered), so the outbox can't grow without end while the connection is
/// down or the server stops answering (C11).
///
/// What the engine has unanswered at once is a few dozen commands: on each
/// signed-in connection its lists, each open workspace's channels, the
/// subscription, the resync and a page per open channel; plus the sends
/// written while offline, one every few seconds at most. 1,024 is far past
/// that. A command is a few ids, except a send, which carries its body (at
/// most `BODY_MAX`, 8,000 characters: ≤ 32 KB): typically well under 1 MB
/// held, ~32 MB if every one were a send of the longest body.
pub const MAX_UNANSWERED: usize = 1_024;

/// One socket the connection asked the host to open. Ids only grow, so a
/// socket let go of is never confused with the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Socket(u64);

/// Randomness from the host (portable code has no source of its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entropy {
    /// With the command id, each command's idempotency key: random per
    /// run, so two runs never share keys.
    pub key_prefix: [u8; 8],
    /// Seeds the waits' jitter.
    pub jitter_seed: u64,
}

/// How a socket ended, as the host saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    /// It closed, broke, failed to open, or a write failed.
    Lost,
    /// The upgrade was refused with HTTP 429; `retry_after` is the
    /// `Retry-After` header as text (`None`: none, or not text).
    TooManyRequests { retry_after: Option<String> },
}

/// What the host does next, in order ([`Connection::poll_output`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Open a WebSocket to the server's gateway (TCP, TLS, upgrade), then
    /// say [`Connection::opened`], or [`Connection::closed`] if it can't.
    Open(Socket),
    /// Write one binary message.
    Write(Socket, Vec<u8>),
    /// Say goodbye (a close frame), then let it go.
    Close(Socket),
    /// Let it go at once, no goodbye (or stop opening it).
    Abandon(Socket),
    /// For the app (boxed: an event is far bigger than the rest).
    Event(Box<Event>),
    /// For the host's log: what this build couldn't read, and why; never
    /// its contents.
    Warn(String),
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
}

#[derive(Debug)]
enum Phase {
    /// Opening `socket`; lost at `deadline`. `hello_at`: when `Hello` went
    /// (once the socket was up).
    Opening {
        socket: Socket,
        deadline: Moment,
        hello_at: Option<Moment>,
    },
    /// Welcomed.
    Open(session::Session),
    /// Lost; connecting again at `until`, or on Retry.
    Waiting { until: Moment },
    /// Too old: nothing until Retry (or a new session).
    Stopped,
    /// The app sleeps: nothing until it wakes (or Retry).
    Suspended,
    /// The app is gone ([`Connection::stop`]).
    Done,
}

/// The connection's state; see the module docs.
pub struct Connection {
    client: ClientInfo,
    /// Secret: only ever in `Hello`.
    session_token: Option<String>,
    phase: Phase,
    /// Failed attempts in a row (the backoff's exponent).
    attempt: u32,
    /// Not sent yet, by id: they go out with the unanswered, in id order.
    /// Keyed, so "already waiting?" is a lookup, not a scan per send.
    outbox: BTreeMap<CommandId, Command>,
    /// Sent and not answered: sent again on the next connection, those
    /// [`Connection::resend_only`]'s rule allows.
    in_flight: BTreeMap<CommandId, Command>,
    /// Which unanswered commands go again on a new connection (the app's
    /// retry rules, D11); the rest are answered "the connection stopped".
    resent: fn(&Command) -> bool,
    /// Which commands may wait in the outbox ([`Connection::queue_only`]).
    waits: fn(&Command) -> bool,
    /// [`MAX_UNANSWERED`]; tests lift it.
    max_unanswered: usize,
    /// The session the next `Hello` asks to resume. Secret.
    resume: resume::Resume,
    key_prefix: [u8; 8],
    /// Commands sent under an earlier run's key (O4), by id.
    keys: BTreeMap<CommandId, IdempotencyKey>,
    jitter: Jitter,
    /// The last socket asked for.
    last_socket: u64,
    out: VecDeque<Output>,
}

impl fmt::Debug for Connection {
    /// Neither the token nor the commands' contents.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("phase", &self.phase)
            .field("attempt", &self.attempt)
            .field("signed_in", &self.session_token.is_some())
            .field("outbox", &self.outbox.len())
            .field("in_flight", &self.in_flight.len())
            .field("resume", &self.resume)
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// Starts connecting as `client`, signed in as `session_token`
    /// (`None`: signed out): the first output is [`Output::Open`].
    #[must_use]
    pub fn new(
        client: ClientInfo,
        session_token: Option<String>,
        entropy: Entropy,
        now: Moment,
    ) -> Self {
        let mut connection = Self {
            client,
            session_token,
            phase: Phase::Done,
            attempt: 0,
            outbox: BTreeMap::new(),
            in_flight: BTreeMap::new(),
            resent: |_| true,
            waits: |_| true,
            max_unanswered: MAX_UNANSWERED,
            resume: resume::Resume::default(),
            key_prefix: entropy.key_prefix,
            keys: BTreeMap::new(),
            jitter: Jitter::new(entropy.jitter_seed),
            last_socket: 0,
            out: VecDeque::new(),
        };
        connection.connect(now);
        connection
    }

    /// The next thing for the host to do, oldest first.
    pub fn poll_output(&mut self) -> Option<Output> {
        self.out.pop_front()
    }

    /// When to call [`Connection::tick`] next: the connect timeout, the
    /// end of a wait, or the next heartbeat. `None`: nothing is timed.
    #[must_use]
    pub fn next_wake(&self) -> Option<Moment> {
        match &self.phase {
            Phase::Opening { deadline, .. } => Some(*deadline),
            Phase::Open(session) => Some(session.next_wake()),
            Phase::Waiting { until } => Some(*until),
            Phase::Stopped | Phase::Suspended | Phase::Done => None,
        }
    }

    /// How long the host may spend writing to `socket` (or saying goodbye
    /// on it) before giving up: a write given up on is
    /// [`Connection::closed`] with [`Closed::Lost`], a goodbye an abandon.
    /// While it opens: until the connect deadline (the `Hello` is part of
    /// opening). Open: one heartbeat interval, so a server that stops
    /// reading can't hold up the beats and their silence check. A socket
    /// already let go of: [`GOODBYE_TIMEOUT`].
    #[must_use]
    pub fn write_limit(&self, socket: Socket, now: Moment) -> Duration {
        match &self.phase {
            Phase::Opening {
                socket: opening,
                deadline,
                ..
            } if *opening == socket => *deadline - now,
            Phase::Open(session) if session.socket() == socket => session.heartbeat(),
            _ => GOODBYE_TIMEOUT,
        }
    }

    /// The time passed: a connect timeout, a wait over, a heartbeat due.
    pub fn tick(&mut self, now: Moment) {
        match &self.phase {
            Phase::Opening {
                socket, deadline, ..
            } if now >= *deadline => {
                let socket = *socket;
                self.let_go(Output::Abandon(socket));
                self.end(End::Lost(None), now);
            }
            Phase::Waiting { until } if now >= *until => self.reconnect(now),
            Phase::Open(session) if session.unchecked(now) => self.found_dead(now),
            Phase::Open(session) if now >= session.next_beat() => self.beat(now),
            _ => {}
        }
    }

    /// `socket` is up (upgraded): `Hello` goes.
    pub fn opened(&mut self, socket: Socket, now: Moment) {
        let Phase::Opening {
            socket: opening,
            hello_at,
            ..
        } = &mut self.phase
        else {
            return;
        };
        if *opening != socket || hello_at.is_some() {
            return;
        }
        *hello_at = Some(now);
        let hello = self.hello();
        self.write(socket, &hello);
    }

    /// A binary message arrived on `socket`.
    pub fn received(&mut self, socket: Socket, bytes: &[u8], now: Moment) {
        match &self.phase {
            Phase::Opening {
                socket: opening,
                hello_at: Some(hello_at),
                ..
            } if *opening == socket => {
                let hello_at = *hello_at;
                self.answered(socket, hello_at, bytes, now);
            }
            Phase::Open(session) if session.socket() == socket => self.on_frame(bytes, now),
            _ => {}
        }
    }

    /// Anything else arrived on `socket` (text, a WebSocket ping or pong):
    /// the server is there, nothing more.
    pub fn heard(&mut self, socket: Socket, now: Moment) {
        if let Phase::Open(session) = &mut self.phase
            && session.socket() == socket
        {
            session.heard(now);
        }
    }

    /// `socket` is gone (or never opened): back off and try again.
    pub fn closed(&mut self, socket: Socket, how: Closed, now: Moment) {
        let current = match &self.phase {
            Phase::Opening { socket, .. } => *socket,
            Phase::Open(session) => session.socket(),
            _ => return,
        };
        if current != socket {
            return;
        }
        // Writes to it can't happen any more.
        self.out.retain(|o| o.socket() != Some(socket));
        let after = match how {
            Closed::Lost => None,
            Closed::TooManyRequests { retry_after } => {
                Some(self.jitter.retry_after(retry_after.as_deref()))
            }
        };
        self.end(End::Lost(after), now);
    }

    /// Retry: a wait ends now (still counting attempts), and a build told
    /// it is too old (or asleep: the person is there) tries again.
    /// Connected or connecting, nothing changes.
    pub fn retry_now(&mut self, now: Moment) {
        match &self.phase {
            Phase::Waiting { .. } => self.reconnect(now),
            Phase::Stopped | Phase::Suspended => self.start_again(now),
            Phase::Opening { .. } | Phase::Open(_) | Phase::Done => {}
        }
    }

    /// The app is gone: say goodbye to an open connection, stop opening
    /// one, and do nothing more.
    pub fn stop(&mut self) {
        match &self.phase {
            Phase::Opening { socket, .. } => {
                let socket = *socket;
                self.let_go(Output::Abandon(socket));
            }
            Phase::Open(session) => {
                let socket = session.socket();
                self.let_go(Output::Close(socket));
            }
            Phase::Waiting { .. } | Phase::Stopped | Phase::Suspended | Phase::Done => {}
        }
        self.phase = Phase::Done;
    }

    /// A new socket, and `Open` for it.
    fn connect(&mut self, now: Moment) {
        self.last_socket = self.last_socket.wrapping_add(1);
        let socket = Socket(self.last_socket);
        self.phase = Phase::Opening {
            socket,
            deadline: now + CONNECT_TIMEOUT,
            hello_at: None,
        };
        self.out.push_back(Output::Open(socket));
    }

    /// From a stop: `Connecting`, and a first attempt.
    fn start_again(&mut self, now: Moment) {
        self.attempt = 0;
        self.reconnect(now);
    }

    /// `Connecting`, and the next attempt (a wait over, or Retry).
    fn reconnect(&mut self, now: Moment) {
        self.emit(Event::Status(Status::Connecting));
        self.connect(now);
    }

    /// What comes after a connection (or an attempt) ends; its socket is
    /// already let go of.
    fn end(&mut self, end: End, now: Moment) {
        match end {
            End::Restart => self.start_again(now),
            End::SignedOut(reason) => {
                self.session_token = None;
                self.forget_resume();
                self.emit(Event::SignedOut(reason));
                self.start_again(now);
            }
            End::UpdateRequired {
                min_client_version,
                release_url,
            } => {
                self.emit(Event::UpdateRequired {
                    min_client_version,
                    release_url,
                });
                // Not connected, and not trying (F-C9): Retry starts over.
                self.emit(Event::Status(Status::Suspended));
                self.phase = Phase::Stopped;
            }
            End::Lost(after) => {
                self.attempt = self.attempt.saturating_add(1);
                let delay = after.unwrap_or_else(|| self.jitter.backoff(self.attempt));
                let until = now + delay;
                self.emit(Event::Status(Status::Reconnecting {
                    attempt: self.attempt,
                    retry_at: until,
                }));
                self.phase = Phase::Waiting { until };
            }
        }
    }

    fn write(&mut self, socket: Socket, frame: &Frame) {
        self.out.push_back(Output::Write(socket, encode(frame)));
    }

    /// Closes or abandons a socket.
    fn let_go(&mut self, how: Output) {
        self.out.push_back(how);
    }

    fn emit(&mut self, event: Event) {
        self.out.push_back(Output::Event(Box::new(event)));
    }

    fn warn(&mut self, message: String) {
        self.out.push_back(Output::Warn(message));
    }
}

impl Output {
    /// The socket it acts on, if any.
    #[must_use]
    pub fn socket(&self) -> Option<Socket> {
        match self {
            Self::Open(s) | Self::Write(s, _) | Self::Close(s) | Self::Abandon(s) => Some(*s),
            Self::Event(_) | Self::Warn(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
