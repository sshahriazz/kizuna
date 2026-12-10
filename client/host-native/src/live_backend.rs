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
//!   time, and wakes it when it asks.
//! - **The app's side** ([`LiveBackend`]) numbers the commands, hands them
//!   over through a channel, and takes the events back at
//!   [`Backend::poll`]; [`Backend::news`] wakes it when there are some. A
//!   retried command with an id never sent is refused here.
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

use std::sync::{Arc, mpsc as std_mpsc};
use std::time::Instant;

use tokio::sync::{Notify, mpsc};

use self::driver::Driver;
use crate::gateway::{client_info, endpoint, ws_url};
use kizuna_client_core::backend::{
    Backend, Command, CommandId, Event, Refusal, SignedOutReason, Status,
};
use kizuna_client_core::time::Moment;

mod driver;
mod socket;

/// From the app to the socket thread.
enum ToConn {
    Send(CommandId, Command),
    /// Retry (slice 6.3): a command sent before, under its own id.
    Resend(CommandId, Command),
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
        let url = ws_url(base_url)?;
        endpoint(&url)?;
        let (to_conn, rx) = mpsc::unbounded_channel();
        let (tx, events) = std_mpsc::channel();
        let news = Arc::new(Notify::new());
        let out = Out {
            tx,
            news: news.clone(),
        };
        let driver = Driver::new(
            url,
            client_info(client_version),
            session_token.clone(),
            rx,
            out,
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("can't start the connection ({e})"))?;
        std::thread::Builder::new()
            .name("kizuna-live".to_owned())
            .spawn(move || runtime.block_on(driver.run()))
            .map_err(|e| format!("can't start the connection ({e})"))?;
        Ok(Self {
            to_conn,
            events,
            news,
            status: Status::Connecting,
            next_id: 1,
            local: Vec::new(),
            session: session_token,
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
        let from_conn: Vec<FromConn> = self.events.try_iter().collect();
        for from in from_conn {
            events.extend(from.at(now, read, &mut self.session));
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

    fn news(&self) -> Option<Arc<Notify>> {
        Some(self.news.clone())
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
    tx: std_mpsc::Sender<FromConn>,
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
        let _ = self.tx.send(from);
        self.news.notify_one();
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
