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
//! numbered (`session_seq`) and kept in its replay buffer ([`replay`]).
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

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use kizuna_contract_envelope::SignedOutReason;
use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_module_identity::{Ended, SessionEnd, SessionListener};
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
    /// full queue makes it behind (its session is told at once).
    fn push(&mut self, push: &Push) {
        let stamped = self.replay.stamp(push, Instant::now());
        if self.detached.is_some() || self.behind {
            return;
        }
        if let Err(TrySendError::Full(_)) = self.wires.events.try_send(stamped) {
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

impl Registered {
    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// The token that resumes this session (empty: it can't be resumed,
    /// signed out or no randomness).
    #[must_use]
    pub fn resume_token(&self) -> Vec<u8> {
        self.token.map(|t| t.to_vec()).unwrap_or_default()
    }

    /// The connection went but the session may come back: kept (still
    /// hearing and buffering) for `REPLAY_AGE`. A session that can't be
    /// resumed (no token) is removed.
    pub fn detach(mut self) {
        self.done = true;
        let mut table = self.sessions.table();
        let Some(entry) = table.sessions.get_mut(&self.id) else {
            return;
        };
        if entry.generation != self.generation {
            return;
        }
        if entry.token.is_none() {
            table.remove(self.id);
            return;
        }
        entry.detached = Some(Instant::now());
        entry.wires.close = None;
        entry.wires.signed_out = None;
        let ip = entry.ip;
        table.disconnect(ip);
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let mut table = self.sessions.table();
        if table
            .sessions
            .get(&self.id)
            .is_some_and(|e| e.generation == self.generation)
        {
            table.remove(self.id);
        }
    }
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

    /// Adds a session, signed in as `caller` (or not).
    pub fn register(
        &self,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
        caller: Option<Caller>,
    ) -> (Registered, Signals) {
        let id = Uuid::now_v7();
        let (wires, signals) = wires(Vec::new());
        let token = caller.and_then(|_| new_token());
        let opened_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let mut table = self.table();
        let now = Instant::now();
        table.sweep(now);
        table.sessions.insert(
            id,
            Entry {
                ip,
                client_version: client_version.to_owned(),
                platform: platform.to_owned(),
                caller,
                opened_unix_ms,
                opened: now,
                wires,
                channels: Vec::new(),
                audit_log: None,
                replay: Replay::default(),
                token,
                generation: 0,
                detached: None,
                behind: false,
            },
        );
        if let Some(token) = token {
            table.tokens.insert(token, id);
        }
        table.connect(ip);
        drop(table);
        (
            Registered {
                sessions: self.clone(),
                id,
                generation: 0,
                token,
                done: false,
            },
            signals,
        )
    }

    /// Resumes the session `token` was given for, on a new connection, if
    /// it is `caller`'s and its buffer still holds everything after `seen`
    /// (the last `session_seq` the app got): its id, and its missed events
    /// in the signals. `None` otherwise (the app resyncs); a session that
    /// can't be resumed any more is let go.
    pub fn resume(
        &self,
        token: &[u8],
        seen: u64,
        caller: Caller,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
    ) -> Option<(Registered, Signals)> {
        let token: [u8; RESUME_TOKEN_LEN] = token.try_into().ok()?;
        let now = Instant::now();
        let mut table = self.table();
        table.sweep(now);
        let id = *table.tokens.get(&token)?;
        let entry = table.sessions.get(&id)?;
        if entry.caller != Some(caller) {
            return None;
        }
        let Some(missed) = entry.replay.after(seen, now) else {
            table.remove(id);
            return None;
        };
        let fresh = new_token();
        let (wires, signals) = wires(missed);
        let entry = table.sessions.get_mut(&id)?;
        let old_ip = entry.ip;
        let was_connected = entry.detached.is_none();
        // Still connected (the app saw it die first): that one goes.
        if let Some(close) = entry.wires.close.take() {
            let _ = close.send(Ending::Replaced);
        }
        entry.wires = wires;
        entry.generation += 1;
        entry.detached = None;
        entry.behind = false;
        entry.ip = ip;
        client_version.clone_into(&mut entry.client_version);
        platform.clone_into(&mut entry.platform);
        entry.token = fresh;
        let generation = entry.generation;
        table.tokens.remove(&token);
        if let Some(fresh) = fresh {
            table.tokens.insert(fresh, id);
        }
        if was_connected {
            table.disconnect(old_ip);
        }
        table.connect(ip);
        drop(table);
        Some((
            Registered {
                sessions: self.clone(),
                id,
                generation,
                token: fresh,
                done: false,
            },
            signals,
        ))
    }

    /// Session `connection` sent what was queued after falling behind: it
    /// hears live again (and tells its app to resync).
    pub fn caught_up(&self, connection: Uuid) {
        if let Some(entry) = self.table().sessions.get_mut(&connection) {
            entry.behind = false;
        }
    }

    /// The kizuna sessions of `principal` with a connection open here.
    #[must_use]
    pub fn connected(&self, principal: Uuid) -> HashSet<Uuid> {
        self.table()
            .sessions
            .values()
            .filter(|e| e.detached.is_none())
            .filter_map(|e| e.caller)
            .filter(|c| c.principal == principal)
            .map(|c| c.session)
            .collect()
    }

    /// Sends `push` to `principal`'s connections here, except those of
    /// kizuna session `except` (the one that caused it already knows).
    pub fn push_to(&self, principal: Uuid, except: Uuid, push: &Push) {
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.principal == principal && c.session != except)
            {
                entry.push(push);
            }
        }
    }

    /// Sends `push` to the connections here of every one of `principals`
    /// (a workspace's members, say), except those of kizuna session
    /// `except` (the one that caused it already has the reply). One node
    /// for now; across nodes this goes through NATS later.
    pub fn push_to_each(&self, principals: &[Uuid], except: Uuid, push: &Push) {
        if principals.is_empty() {
            return;
        }
        let who: HashSet<Uuid> = principals.iter().copied().collect();
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.session != except && who.contains(&c.principal))
            {
                entry.push(push);
            }
        }
    }

    /// Connection `connection` hears messages of exactly `channels` from
    /// now on (checked by the caller).
    pub fn subscribe(&self, connection: Uuid, channels: &[Uuid]) {
        if let Some(entry) = self.table().sessions.get_mut(&connection) {
            entry.channels = channels.to_vec();
        }
    }

    /// The channels connection `connection` hears.
    #[cfg(test)]
    #[must_use]
    pub fn subscribed(&self, connection: Uuid) -> Vec<Uuid> {
        self.table()
            .sessions
            .get(&connection)
            .map(|e| e.channels.clone())
            .unwrap_or_default()
    }

    /// The heads of `connection`'s channels that this node knows (those
    /// published here since it started), for its heartbeat.
    #[must_use]
    pub fn heads_of(&self, connection: Uuid) -> Vec<(Uuid, u64)> {
        let table = self.table();
        table
            .sessions
            .get(&connection)
            .map(|e| {
                e.channels
                    .iter()
                    .filter_map(|c| table.heads.get(c).map(|seq| (*c, *seq)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The people signed in here (connected or waiting to be resumed),
    /// each once.
    #[must_use]
    pub fn principals(&self) -> Vec<Uuid> {
        let set: HashSet<Uuid> = self
            .table()
            .sessions
            .values()
            .filter_map(|e| e.caller.map(|c| c.principal))
            .collect();
        set.into_iter().collect()
    }

    /// A new message in `channel` (slice 6.1), in one pass over the
    /// sessions here: to those of `listeners` (the people who may see
    /// it) `message` if they subscribed to the channel, then `head`
    /// either way. A session subscribed whose person isn't a listener
    /// (since lost `see`: banned, a role removed, the channel made
    /// private) gets nothing. The channel's head (from `head.at`) is noted
    /// for heartbeats.
    pub fn publish(&self, channel: Uuid, listeners: &[Uuid], message: &Push, head: &Push) {
        let mut table = self.table();
        if let Some(at) = head.at {
            let known = table.heads.entry(at.channel).or_default();
            *known = (*known).max(at.seq);
        }
        if listeners.is_empty() {
            return;
        }
        let who: HashSet<Uuid> = listeners.iter().copied().collect();
        for entry in table.sessions.values_mut() {
            if entry.caller.is_some_and(|c| who.contains(&c.principal)) {
                if entry.channels.contains(&channel) {
                    entry.push(message);
                }
                entry.push(head);
            }
        }
    }

    /// Every connected session, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        let table = self.table();
        let mut out: Vec<SessionInfo> = table
            .sessions
            .iter()
            .filter(|(_, e)| e.detached.is_none())
            .map(|(id, e)| e.info(*id))
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id)); // UUIDv7: by opening time
        out
    }

    /// Asks session `id` to close (the client reconnects and resumes);
    /// false if there is no such connected session or it is already
    /// closing.
    pub fn close(&self, id: Uuid) -> bool {
        self.end(id, Ending::Close)
    }

    /// Drops session `id`'s connection without closing it (chaos tooling):
    /// the app sees the connection vanish, as if it had broken.
    pub fn kill(&self, id: Uuid) -> bool {
        self.end(id, Ending::Drop)
    }

    fn end(&self, id: Uuid, how: Ending) -> bool {
        let close = self
            .table()
            .sessions
            .get_mut(&id)
            .and_then(|e| e.wires.close.take());
        close.is_some_and(|c| c.send(how).is_ok())
    }
}

impl SessionListener for Sessions {
    fn opened(&self, principal: Uuid, session: &sessions::Session, _new_device: bool) {
        let push = Push::new(
            sessions::SESSION_OPENED,
            sessions::SessionOpened {
                session: Some(session.clone()),
            }
            .encode_to_vec(),
        );
        let new = Uuid::from_slice(&session.id).ok();
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.principal == principal && Some(c.session) != new)
            {
                entry.push(&push);
            }
        }
    }

    fn ended(&self, ended: &[Ended], why: SessionEnd) {
        let reason = reason_of(why);
        let mut table = self.table();
        let mut gone = Vec::new();
        for end in ended {
            let push = Push::new(
                sessions::SESSION_REVOKED,
                sessions::SessionRevoked {
                    session_id: end.session_id.as_bytes().to_vec(),
                }
                .encode_to_vec(),
            );
            for (id, entry) in &mut table.sessions {
                let Some(caller) = entry.caller else { continue };
                if caller.session == end.session_id {
                    // A detached one can't be resumed any more.
                    if entry.detached.is_some() {
                        gone.push(*id);
                    } else if let Some(tell) = entry.wires.signed_out.take() {
                        let _ = tell.send(reason);
                    }
                } else if caller.principal == end.principal_id {
                    entry.push(&push);
                }
            }
        }
        for id in gone {
            table.remove(id);
        }
    }
}

#[path = "registry_live.rs"]
mod live;

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
