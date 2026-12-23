//! The live connection (slice 2.3; docs/02 §8, §9): one WebSocket to the
//! server's gateway, kept open, behind the same [`Backend`] calls as the
//! mock.
//!
//! `LiveBackend` is a driver and a [`Connection`] (ADR 038, plan step
//! C3.3). What the connection does (connect and `Hello`, heartbeats and
//! pings, full-jitter backoff, the outbox, sending again with the same
//! idempotency key, `UpdateRequired`, `SignedOut`) is protocol's sans-IO
//! [`Connection`], with its rules in its docs. Here:
//!
//! - **The socket thread** (`driver`) runs a small Tokio runtime of its
//!   own: it opens, reads, writes and closes the socket (`socket`) when
//!   the connection says, passes in what happened and this computer's
//!   time, and wakes it when it asks. Frames are decoded there, message
//!   bodies with them: their render form is built on this thread (C31),
//!   never on the app's.
//! - **The app's side** ([`LiveBackend`]) numbers the commands, hands them
//!   over through a channel, and takes the events back at
//!   [`Backend::poll`]; [`Backend::news`] wakes it when there are some. A
//!   retried command with an id never sent is refused here. It makes the
//!   run's random key prefix, so it can name each command's idempotency
//!   key ([`Backend::key`]) for the outbox kept across quitting (O4).
//! - **The way back is bounded** (`handover`, C11): at most
//!   [`HANDOVER_LIMIT`] events wait for the app. Past it pushes are left
//!   out, never answers, and the next poll ends with [`Event::Resync`], so
//!   the engine asks the server again instead of the queue growing.
//! - **A panic on the thread** (`supervisor`, O6) restarts it after a
//!   backoff wait, with a new connection that keeps the session, the
//!   idempotency keys and the commands not answered yet; the
//!   [`PANIC_LIMIT`]th within [`PANIC_WINDOW`] stops the restarts
//!   (`Offline`) until Retry.
//! - **Signed out:** only the session last set is reported. A
//!   `SignedOut` about an earlier token (the connection before a sign-in,
//!   heard after it) is dropped here: only the connection knows which
//!   token it said hello with, so the driver says it with the sign-out
//!   (C17).
//!
//! **Time:** the thread keeps this computer's clock; the app's
//! [`Moment`]s are its own. A reconnect's time crosses over at
//! [`Backend::poll`], as the wait left after the caller's `now`.
//!
//! [`Connection`]: kizuna_client_protocol::connection::Connection

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{Notify, mpsc};

use self::handover::Handover;
use self::supervisor::{Ceiling, Kept, RESTART_CEILING, Supervisor, fresh_runtime};
pub use self::supervisor::{PANIC_LIMIT, PANIC_WINDOW};
use crate::gateway::{client_info, endpoint, ws_url};
use kizuna_client_core::backend::{
    Answered, Backend, Command, CommandId, Event, IdempotencyKey, Lifecycle, Refusal,
    SignedOutReason, Status,
};
use kizuna_client_core::time::Moment;
use kizuna_client_engine::retry::waits_for_a_connection;
use kizuna_client_protocol::connection::idempotency_key;

mod driver;
mod handover;
mod socket;
mod supervisor;

/// The most events waiting for the app ([`Backend::poll`]) before pushes
/// are left out and the next poll resyncs (C11).
///
/// The app takes them all at each poll, so this is what arrives while the
/// main thread is busy elsewhere. A resumed session (O1) replays what it
/// missed at once, right after the welcome: at most the 2,000 events the
/// server keeps per session (`REPLAY_MAX`, apps/kizuna's
/// `gateway/replay.rs`). On top of that, 1,024 (C11's bound): a very busy
/// account hears tens of events a second, so many seconds of a stalled
/// window, and a reconnect's answers come to a few dozen. So a whole
/// replay never overflows by itself into a resync, which would throw away
/// what resuming saved. A push is a few hundred bytes held (a message with
/// its ids and words): ~1.5 MB when full, typically; the worst case, every
/// one a message of the longest body quoting another, is ~190 MB, which a
/// real account doesn't reach. Past it, one resync costs the fetches of a
/// reconnect, so erring small is cheap.
pub const HANDOVER_LIMIT: usize = 3_072;

/// From the app to the socket thread.
enum ToConn {
    Send(CommandId, Command),
    /// Under an earlier run's key (O4).
    SendKeyed(CommandId, IdempotencyKey, Command),
    /// Retry (slice 6.3): a command sent before, under its own id.
    Resend(CommandId, Command),
    RetryNow,
    /// Connect as this session from now on (`None`: signed out).
    Session(Option<String>),
    /// The app slept, woke, or the network changed (C5.2).
    Lifecycle(Lifecycle),
    /// Tests: the driver panics on it (O6).
    #[cfg(test)]
    Panic,
}

/// A connection to the server's gateway. Dropping it closes the socket
/// and ends its thread.
pub struct LiveBackend {
    to_conn: mpsc::UnboundedSender<ToConn>,
    handover: Arc<Handover>,
    news: Arc<Notify>,
    status: Status,
    next_id: CommandId,
    /// This run's: with the id, each command's idempotency key.
    key_prefix: [u8; 8],
    /// Commands sent under an earlier run's key (O4; at most a kept
    /// outbox's worth a run).
    kept_keys: BTreeMap<CommandId, IdempotencyKey>,
    /// Answers made here (the thread is gone, or the command came too
    /// late).
    local: Vec<Event>,
    /// The session last set ([`Backend::set_session`]), until the server
    /// ends it: a `SignedOut` about another is stale.
    session: Option<String>,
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
        Self::launch(base_url, client_version, session_token, RESTART_CEILING)
    }

    /// The socket thread, supervised (O6): restarts after a panic wait up
    /// to `ceiling` for the panics so far.
    fn launch(
        base_url: &str,
        client_version: &str,
        session_token: Option<String>,
        ceiling: Ceiling,
    ) -> Result<Self, String> {
        let url = ws_url(base_url)?;
        endpoint(&url)?;
        let (to_conn, rx) = mpsc::unbounded_channel();
        let handover = Arc::new(Handover::default());
        let news = Arc::new(Notify::new());
        let out = Out {
            handover: handover.clone(),
            news: news.clone(),
        };
        // Made here, so the app's side can name each command's key (O4).
        let key_prefix = fastrand::u64(..).to_be_bytes();
        let kept = Kept {
            url,
            client: client_info(client_version),
            rx,
            out,
            session: session_token.clone(),
            key_prefix,
            keys: BTreeMap::new(),
            unanswered: BTreeMap::new(),
            resume: None,
            resumed_at: None,
        };
        let runtime = fresh_runtime()?;
        std::thread::Builder::new()
            .name("kizuna-live".to_owned())
            .spawn(move || Supervisor::new(kept, ceiling).run(runtime))
            .map_err(|e| format!("can't start the connection ({e})"))?;
        Ok(Self {
            to_conn,
            handover,
            news,
            status: Status::Connecting,
            next_id: 1,
            key_prefix,
            kept_keys: BTreeMap::new(),
            local: Vec::new(),
            session: session_token,
        })
    }
}

impl Backend for LiveBackend {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        // The app decided on a connection that has changed since (it may
        // be a new one by now), and this command can't wait for the next.
        let outdated = !waits_for_a_connection(&command) && self.handover.holds_a_change();
        if outdated || self.to_conn.send(ToConn::Send(id, command)).is_err() {
            self.local
                .push(Event::Reply(id, Err(Refusal::NotConnected.into())));
        }
        id
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        let sent = id != 0 && id < self.next_id;
        let kept = self.kept_keys.get(&id).copied();
        kept.or_else(|| sent.then(|| idempotency_key(self.key_prefix, id)))
    }

    fn send_keyed(&mut self, command: Command, key: IdempotencyKey, _now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        self.kept_keys.insert(id, key);
        if self
            .to_conn
            .send(ToConn::SendKeyed(id, key, command))
            .is_err()
        {
            self.local
                .push(Event::Reply(id, Err(Refusal::NotConnected.into())));
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, _now: Moment) {
        let why = if id == 0 || id >= self.next_id {
            Refusal::NotResent
        } else if self.to_conn.send(ToConn::Resend(id, command)).is_err() {
            Refusal::NotConnected
        } else {
            return;
        };
        self.local.push(Event::Reply(id, Err(why.into())));
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.local);
        let read = Instant::now();
        let (from_conn, resync) = self.handover.take();
        for from in from_conn {
            events.extend(from.at(now, read, &mut self.session));
        }
        // Pushes were left out (or the server said so): last, once, after
        // every answer kept.
        if resync {
            events.push(Event::Resync);
        }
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
        self.session.clone_from(&token);
        let _ = self.to_conn.send(ToConn::Session(token));
    }

    fn lifecycle(&mut self, change: Lifecycle, _now: Moment) {
        let _ = self.to_conn.send(ToConn::Lifecycle(change));
    }

    fn news(&self) -> Option<Arc<Notify>> {
        Some(self.news.clone())
    }

    fn answered(&self, ids: &[CommandId]) -> Option<Answered> {
        // Those answered here (the thread is gone) wait in `local`.
        let ids: Vec<CommandId> = ids
            .iter()
            .copied()
            .filter(|id| {
                !self
                    .local
                    .iter()
                    .any(|e| matches!(e, Event::Reply(answered, _) if answered == id))
            })
            .collect();
        let handover = self.handover.clone();
        Some(Box::pin(async move { handover.answered(&ids).await }))
    }
}

/// What the socket thread hands the app: an event, the reconnect it
/// waits for, timed on this computer's clock, or the server ending the
/// session the connection used.
enum FromConn {
    /// Boxed as the connection hands it over (an event is far bigger than
    /// the rest).
    Event(Box<Event>),
    Reconnecting {
        attempt: u32,
        retry_at: Instant,
    },
    /// `token`: the session the connection said hello with.
    SignedOut {
        reason: SignedOutReason,
        token: Option<String>,
    },
}

impl FromConn {
    /// The event, polled at the caller's `now` when this computer's clock
    /// read `read`: a reconnect is due after the wait it has left. A
    /// sign-out is the app's only if it is about `session`, the one last
    /// set (which it ends); one about an earlier session is `None`.
    fn at(self, now: Moment, read: Instant, session: &mut Option<String>) -> Option<Event> {
        match self {
            Self::Event(event) => Some(*event),
            Self::Reconnecting { attempt, retry_at } => Some(Event::Status(Status::Reconnecting {
                attempt,
                retry_at: now + retry_at.saturating_duration_since(read),
            })),
            Self::SignedOut { reason, token } => (token == *session).then(|| {
                *session = None;
                Event::SignedOut(reason)
            }),
        }
    }
}

/// Events to the app, and the nudge to come and get them.
struct Out {
    handover: Arc<Handover>,
    news: Arc<Notify>,
}

impl Out {
    fn emit(&self, event: Box<Event>) {
        self.hand_over(FromConn::Event(event));
    }

    /// The server no longer takes `token`, the session this connection
    /// said hello with.
    fn signed_out(&self, reason: SignedOutReason, token: Option<String>) {
        self.hand_over(FromConn::SignedOut { reason, token });
    }

    /// Lost; trying again (`attempt` from 1) at `retry_at`.
    fn reconnecting(&self, attempt: u32, retry_at: Instant) {
        self.hand_over(FromConn::Reconnecting { attempt, retry_at });
    }

    fn hand_over(&self, from: FromConn) {
        self.handover.put(from);
        self.news.notify_one();
    }
}

#[cfg(test)]
impl LiveBackend {
    /// [`LiveBackend::start`], with restarts after a panic waiting at most
    /// 20 ms (O6's tests).
    fn start_quick(base_url: &str) -> Result<Self, String> {
        Self::launch(base_url, kizuna_build_info::RELEASE, None, |_| {
            std::time::Duration::from_millis(20)
        })
    }

    /// The socket thread panics when it reads this.
    fn panic_thread(&self) {
        let _ = self.to_conn.send(ToConn::Panic);
    }

    /// No thread: what the test puts in `handover` is what it polls, and
    /// what it sends goes nowhere (refused). `session`: the one last set.
    fn on(handover: Arc<Handover>, session: Option<String>) -> Self {
        let (to_conn, _) = mpsc::unbounded_channel();
        Self {
            to_conn,
            handover,
            news: Arc::new(Notify::new()),
            status: Status::Connecting,
            next_id: 1,
            key_prefix: [0; 8],
            kept_keys: BTreeMap::new(),
            local: Vec::new(),
            session,
        }
    }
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

#[cfg(test)]
#[path = "live_backend_burst_tests.rs"]
mod burst_tests;

#[cfg(test)]
#[path = "live_backend_lifecycle_tests.rs"]
mod lifecycle_tests;

#[cfg(test)]
#[path = "live_backend_body_tests.rs"]
mod body_tests;

#[cfg(test)]
#[path = "live_backend_resume_tests.rs"]
mod resume_tests;

#[cfg(test)]
#[path = "live_backend_panic_tests.rs"]
mod panic_tests;

#[cfg(test)]
#[path = "live_backend_tags_tests.rs"]
mod tags_tests;
