//! The seam between the app and the server (software design §6.1, slice
//! 1.11): the app sends [`Command`]s and applies the [`Event`]s that come
//! back. Every screen is built against [`MockBackend`] first; the live
//! backend (WebSocket, resume, backoff) implements the same trait later.
//!
//! The trait is *sans-IO*: the caller says what time it is and asks for
//! what happened ([`Backend::poll`]), and [`Backend::next_wake`] says when
//! to ask again. That keeps backends free of any runtime, makes the mock
//! deterministic (tests drive it with a fake clock), and lets the app run
//! it wherever it likes: the desktop drives it from GPUI timers
//! (`kizuna-session`); the live backend will run on its own Tokio thread
//! behind the same calls.

use std::time::{Duration, Instant};

pub use crate::mock_backend::{MockBackend, Network, Simulation};

/// Names a command; its [`Event::Reply`] carries the same id.
pub type CommandId = u64;

/// What the app asks the server to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Post `text` in `conversation` (a channel, DM or thread key). The
    /// command id is its idempotency key: sent twice, it posts once.
    Post { conversation: String, text: String },
    /// Measure the round trip.
    Ping,
}

/// The server's answer to a command that worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Posted; `seq` is its place in the conversation.
    Posted {
        seq: u64,
    },
    Pong,
}

/// Why a command didn't work, in words for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The server failed or refused it; trying again may work.
    Server(String),
}

impl BackendError {
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Server(m) => m,
        }
    }
}

/// The connection to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Opening it (at start, or coming back online).
    Connecting,
    /// Up; `rtt` is the last round trip.
    Connected { rtt: Duration },
    /// Lost; trying again (`attempt` from 1) at `retry_at`.
    Reconnecting { attempt: u32, retry_at: Instant },
    /// No network: commands wait in the outbox.
    Offline,
}

impl Status {
    /// Commands go out now (not into the outbox).
    #[must_use]
    pub fn is_connected(self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

/// What happened since the last [`Backend::poll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The connection changed.
    Status(Status),
    /// Command accepted while not connected: it waits in the outbox and goes
    /// out when the connection is back.
    Queued(CommandId),
    /// The server answered command `CommandId`.
    Reply(CommandId, Result<Reply, BackendError>),
}

/// A server connection, real or simulated.
pub trait Backend {
    /// Sends `command` (or queues it while not connected).
    fn send(&mut self, command: Command, now: Instant) -> CommandId;

    /// What happened up to `now`, oldest first.
    fn poll(&mut self, now: Instant) -> Vec<Event>;

    /// When [`Backend::poll`] next has something (a reply, a reconnect
    /// attempt); `None` when nothing is pending.
    fn next_wake(&self) -> Option<Instant>;

    /// The connection now.
    fn status(&self) -> Status;

    /// Developer → Network: applies a simulated fault. False if this backend
    /// can't simulate (a live one).
    fn simulate(&mut self, _simulation: Simulation, _now: Instant) -> bool {
        false
    }
}
