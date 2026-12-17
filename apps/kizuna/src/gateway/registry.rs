//! The node's sessions: how many (admission), how many per IP address,
//! and a handle to close each one (operators: `kizuna ops sessions`,
//! `kizuna ops close-session`).
//!
//! It is also the identity module's [`SessionListener`] (slice 3.3): when a
//! sign-in session ends, each of its connections is told
//! `Control.SignedOut` and closed at once, and the person's other
//! connections get `identity.session_revoked`; a new sign-in sends them
//! `identity.session_opened`. One node for now; across nodes this goes
//! through NATS later.
//!
//! **Resume (slice 2.4; ADR 035).** Every event pushed to a session is
//! numbered (`session_seq`) and kept in its replay buffer ([`replay`]),
//! but typing: live-only, never replayed.
//! When a signed-in session's connection goes (broken, idle, closed by an
//! operator), its entry stays here *detached* for [`REPLAY_AGE`], still
//! hearing and buffering; the app comes back with the resume token from
//! its `Welcome` and the last `session_seq` it got ([`Sessions::resume`])
//! and gets what it missed, on a new connection, as the same session. A
//! token is good for one resume (a new one comes with each `Welcome`), and
//! only for the person and sign-in it was given to.
//!
//! **Falling behind.** A session's queue holds [`EVENT_QUEUE`] events. When
//! a push finds it full, the session is marked *behind*: what it misses is
//! not queued (it stays numbered and buffered), and the session task, told
//! at once, sends what is queued, then `Control.Resync`, and the app
//! fetches what changed in one request (`messaging.fetch_channel_deltas`).
//!
//! **Heads.** The newest seq of each channel published here, for the
//! heartbeat ([`Sessions::heads_of`]): a session hears its subscribed
//! channels' heads every interval, so even a lost *last* event is noticed.
//!
//! [`replay`]: super::replay
//! [`REPLAY_AGE`]: super::replay::REPLAY_AGE

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use kizuna_contract_envelope::SignedOutReason;
use kizuna_module_identity::SessionEnd;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{Notify, mpsc, oneshot};
use uuid::Uuid;

use super::metrics;
use super::replay::{REPLAY_AGE, Replay, Stamped};

/// Events waiting for one connection; past this the session falls behind
/// (it is told to resync). Room for a burst in a busy channel (a message
/// and its head each); the queue only takes memory as it fills.
pub const EVENT_QUEUE: usize = 64;
/// A resume token's length.
pub const RESUME_TOKEN_LEN: usize = 32;

/// Where an event belongs in a channel's order (its `Event.scope` and
/// `channel_seq`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    /// The channel's seq after this change.
    pub seq: u64,
}

/// An event for one connection: its `Event.type` and payload (encoded once,
/// shared by every connection it goes to), and where in a channel it
/// belongs, if it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Push {
    pub kind: &'static str,
    pub payload: Arc<[u8]>,
    pub at: Option<At>,
}

impl Push {
    /// An event that isn't a channel's (workspaces, sessions).
    #[must_use]
    pub fn new(kind: &'static str, payload: Vec<u8>) -> Self {
        Self {
            kind,
            payload: payload.into(),
            at: None,
        }
    }
}

/// Who is signed in on a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    pub principal: Uuid,
    /// Their kizuna session (the token's), not the connection.
    pub session: Uuid,
}

/// How a session is ended from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Closed properly (close code 1012): the app reconnects.
    Close,
    /// Dropped with no close frame, as a crashed session task would leave
    /// it (chaos tooling, slice 2.6; never in prod).
    Drop,
    /// The app resumed the session on a new connection: this one goes
    /// quietly (it was likely dead already).
    Replaced,
}

/// What a session task listens to.
pub struct Signals {
    /// An operator closed it, (chaos tooling) killed it, or it was resumed
    /// elsewhere.
    pub closed: oneshot::Receiver<Ending>,
    /// Its sign-in ended (revoked, signed out, account turned off).
    pub signed_out: oneshot::Receiver<SignedOutReason>,
    pub events: mpsc::Receiver<Stamped>,
    /// Its queue was full and events were left out: tell the app to resync.
    pub behind: Arc<Notify>,
    /// What to send before anything else: a resumed session's missed
    /// events.
    pub replay: Vec<Stamped>,
}

/// The reason a client is told for a session that ended for `why`.
#[must_use]
pub fn reason_of(why: SessionEnd) -> SignedOutReason {
    match why {
        SessionEnd::Expired => SignedOutReason::Expired,
        SessionEnd::Revoked => SignedOutReason::Revoked,
        SessionEnd::Unknown => SignedOutReason::Unknown,
        SessionEnd::AccountDisabled => SignedOutReason::AccountDisabled,
    }
}

/// What operators see of one session (never its token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub ip: String,
    pub client_version: String,
    pub platform: String,
    /// The person signed in on it; none for a signed-out app (ping only).
    #[serde(default)]
    pub principal: Option<String>,
    /// Unix time in milliseconds when it opened.
    pub opened_unix_ms: u64,
    pub age_ms: u64,
}

/// A fresh resume token (none if the system's random source fails: that
/// session can't be resumed, only resynced).
fn new_token() -> Option<[u8; RESUME_TOKEN_LEN]> {
    let mut token = [0_u8; RESUME_TOKEN_LEN];
    SystemRandom::new().fill(&mut token).ok().map(|()| token)
}

/// A connection's ends: the session task holds the other halves.
struct Wires {
    close: Option<oneshot::Sender<Ending>>,
    signed_out: Option<oneshot::Sender<SignedOutReason>>,
    events: mpsc::Sender<Stamped>,
    behind: Arc<Notify>,
}

/// New wires and the session task's halves.
fn wires(replay: Vec<Stamped>) -> (Wires, Signals) {
    let (close, closed) = oneshot::channel();
    let (signed_out_tx, signed_out) = oneshot::channel();
    let (events_tx, events) = mpsc::channel(EVENT_QUEUE);
    let behind = Arc::new(Notify::new());
    (
        Wires {
            close: Some(close),
            signed_out: Some(signed_out_tx),
            events: events_tx,
            behind: Arc::clone(&behind),
        },
        Signals {
            closed,
            signed_out,
            events,
            behind,
            replay,
        },
    )
}

struct Entry {
    ip: IpAddr,
    client_version: String,
    platform: String,
    caller: Option<Caller>,
    opened_unix_ms: u64,
    opened: Instant,
    wires: Wires,
    /// The channels it hears messages of (slice 6.1; at most
    /// `SUBSCRIBE_MAX`); kept while detached, gone with it.
    channels: Vec<Uuid>,
    /// The workspace whose audit log it last read (follow-up 10.5): it
    /// hears that log's new entries while it may.
    audit_log: Option<Uuid>,
    replay: Replay,
    /// Signed in only: the token that resumes it.
    token: Option<[u8; RESUME_TOKEN_LEN]>,
    /// Bumped on each resume: a session task acts on its entry only while
    /// the generation is its own.
    generation: u64,
    /// When its connection went; `None` while connected.
    detached: Option<Instant>,
    /// Events were left out of its queue; cleared once it resyncs.
    behind: bool,
}

impl Entry {
    /// Numbers and keeps `push`; queues it unless detached or behind. A
    /// full queue makes it behind (its session is told at once). A
    /// live-only one (typing) isn't kept, and a full queue drops it: it
    /// ends on its own.
    fn push(&mut self, push: &Push) {
        let stamped = self.replay.stamp(push, Instant::now());
        let live_only = stamped.live_only();
        if self.detached.is_some() || self.behind {
            return;
        }
        if let Err(TrySendError::Full(_)) = self.wires.events.try_send(stamped)
            && !live_only
        {
            self.behind = true;
            self.wires.behind.notify_one();
            metrics::rate_limited("event_queue");
        }
    }

    fn info(&self, id: Uuid) -> SessionInfo {
        SessionInfo {
            id: id.to_string(),
            ip: self.ip.to_string(),
            client_version: self.client_version.clone(),
            platform: self.platform.clone(),
            principal: self.caller.map(|c| c.principal.to_string()),
            opened_unix_ms: self.opened_unix_ms,
            age_ms: u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX),
        }
    }
}

#[derive(Default)]
struct Table {
    sessions: HashMap<Uuid, Entry>,
    /// Connected sessions (detached ones wait to be resumed).
    connected: usize,
    per_ip: HashMap<IpAddr, usize>,
    tokens: HashMap<[u8; RESUME_TOKEN_LEN], Uuid>,
    /// Each channel's newest seq published here (for heartbeats).
    heads: HashMap<Uuid, u64>,
}

impl Table {
    fn connect(&mut self, ip: IpAddr) {
        self.connected += 1;
        *self.per_ip.entry(ip).or_default() += 1;
        metrics::session_started();
    }

    fn disconnect(&mut self, ip: IpAddr) {
        self.connected = self.connected.saturating_sub(1);
        if let Some(n) = self.per_ip.get_mut(&ip) {
            *n -= 1;
            if *n == 0 {
                self.per_ip.remove(&ip);
            }
        }
        metrics::session_ended();
    }

    /// Takes `id` out for good.
    fn remove(&mut self, id: Uuid) {
        if let Some(entry) = self.sessions.remove(&id) {
            if let Some(token) = entry.token {
                self.tokens.remove(&token);
            }
            if entry.detached.is_none() {
                self.disconnect(entry.ip);
            }
        }
    }

    /// Lets go of detached sessions nobody resumed in time.
    fn sweep(&mut self, now: Instant) {
        let gone: Vec<Uuid> = self
            .sessions
            .iter()
            .filter(|(_, e)| {
                e.detached
                    .is_some_and(|at| now.saturating_duration_since(at) > REPLAY_AGE)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.remove(id);
        }
    }
}

/// Every session on this node. Cheap to clone.
#[derive(Clone, Default)]
pub struct Sessions(Arc<Mutex<Table>>);

/// A session's place in [`Sessions`]: dropping it (the session ending, a
/// panic included) removes it; [`Registered::detach`] keeps it for a
/// resume instead.
pub struct Registered {
    sessions: Sessions,
    id: Uuid,
    generation: u64,
    token: Option<[u8; RESUME_TOKEN_LEN]>,
    done: bool,
}

impl Sessions {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Connected sessions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.table().connected
    }

    /// Connected sessions from `ip`.
    #[must_use]
    pub fn count_from(&self, ip: IpAddr) -> usize {
        self.table().per_ip.get(&ip).copied().unwrap_or(0)
    }

    /// Lets go of detached sessions nobody resumed in time (also done on
    /// every new connection); the server runs it every few seconds.
    pub fn sweep(&self) {
        self.table().sweep(Instant::now());
    }
}

#[path = "registry_attach.rs"]
mod attach;

#[path = "registry_fanout.rs"]
mod fanout;
pub use fanout::Copies;

#[path = "registry_live.rs"]
mod live;

#[path = "registry_operators.rs"]
mod operators;

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "registry_publish_tests.rs"]
mod publish_tests;
