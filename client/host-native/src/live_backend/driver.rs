//! The socket thread (ADR 038, plan step C3.3): a thin driver of
//! protocol's sans-IO [`Connection`]. It feeds in what the app asks (send,
//! resend, Retry, a new session, sleeping and waking and a new network:
//! C5.2), what the socket did, and the time (this
//! computer's monotonic clock as [`Moment`](kizuna_client_core::time::Moment)s,
//! through [`HostClock`]); it carries out what the connection asks for:
//! open, write, close or abandon a socket, hand an event to the app, log a
//! warning, and wake it when it says.
//!
//! Every decision (handshake, heartbeats and pings, backoff, the outbox,
//! sending again, `Control` frames) is the `Connection`'s alone; this file
//! only moves bytes and time.

use kizuna_client_core::backend::{Event, Status};
use kizuna_client_protocol::connection::{Closed, Connection, Entropy, Output};
use kizuna_client_protocol::wire::ClientInfo;
use tokio::sync::mpsc;

use super::socket::{Link, News};
use super::{Out, ToConn};
use crate::clock::HostClock;

/// The socket thread's state.
pub(super) struct Driver {
    /// The gateway's `ws(s)://` address.
    url: String,
    connection: Connection,
    clock: HostClock,
    link: Link,
    rx: mpsc::UnboundedReceiver<ToConn>,
    out: Out,
    /// The app is gone: the goodbye is carried out, then the thread ends.
    stopped: bool,
    /// The token the connection says hello with (a copy: the connection
    /// decides). Every `SignedOut` it emits is about the token it holds
    /// then (frames from a socket it let go of are ignored, and its output
    /// is carried out before the next new session is fed in), so the
    /// app is told which session ended (C17: the app drops one about an
    /// earlier session).
    session: Option<String>,
}

/// What woke the driver.
enum Woken {
    /// The app asked for something (`None`: it dropped the backend).
    App(Option<ToConn>),
    Socket(News),
    /// The connection's next wake came.
    Time,
}

impl Driver {
    /// A connection to `url` as `client`, signed in as `session_token`;
    /// it starts opening when [`Driver::run`] does.
    pub(super) fn new(
        url: String,
        client: ClientInfo,
        session_token: Option<String>,
        rx: mpsc::UnboundedReceiver<ToConn>,
        out: Out,
    ) -> Self {
        let clock = HostClock::new();
        let entropy = Entropy {
            key_prefix: fastrand::u64(..).to_be_bytes(),
            jitter_seed: fastrand::u64(..),
        };
        let connection = Connection::new(client, session_token.clone(), entropy, clock.now());
        Self {
            url,
            connection,
            clock,
            link: Link::Idle,
            rx,
            out,
            stopped: false,
            session: session_token,
        }
    }

    /// Until the app is gone: do what the connection asks, then wait for
    /// the app, the socket or the time, and tell the connection.
    pub(super) async fn run(mut self) {
        loop {
            self.carry_out().await;
            if self.stopped {
                return;
            }
            let woken = self.wait().await;
            self.feed(woken);
        }
    }

    /// The next thing to tell the connection.
    async fn wait(&mut self) -> Woken {
        let wake = self.connection.next_wake();
        let sleep = wake.map(|at| at.saturating_duration_since(self.clock.now()));
        tokio::select! {
            message = self.rx.recv() => Woken::App(message),
            news = self.link.next() => Woken::Socket(news),
            () = tokio::time::sleep(sleep.unwrap_or_default()), if sleep.is_some() => Woken::Time,
        }
    }

    fn feed(&mut self, woken: Woken) {
        let now = self.clock.now();
        let connection = &mut self.connection;
        match woken {
            Woken::App(None) => {
                connection.stop();
                self.stopped = true;
            }
            Woken::App(Some(ToConn::Send(id, command))) => connection.send(id, command),
            Woken::App(Some(ToConn::Resend(id, command))) => connection.resend(id, command),
            Woken::App(Some(ToConn::RetryNow)) => connection.retry_now(now),
            Woken::App(Some(ToConn::Session(token))) => {
                self.session.clone_from(&token);
                connection.set_session(token, now);
            }
            Woken::App(Some(ToConn::Lifecycle(change))) => connection.lifecycle(change, now),
            Woken::Socket(News::Opened(socket)) => connection.opened(socket, now),
            Woken::Socket(News::Received(socket, bytes)) => {
                connection.received(socket, &bytes, now)
            }
            Woken::Socket(News::Heard(socket)) => connection.heard(socket, now),
            Woken::Socket(News::Closed(socket, how)) => connection.closed(socket, how, now),
            Woken::Time => connection.tick(now),
        }
    }

    /// Everything the connection asked for, in order. A write that fails,
    /// or takes longer than the connection's `write_limit` (a server that
    /// stopped reading), loses the socket, which the connection hears at
    /// once (what it had queued for that socket goes with it); a goodbye
    /// that takes too long is given up on, and the socket let go of.
    async fn carry_out(&mut self) {
        while let Some(output) = self.connection.poll_output() {
            match output {
                Output::Open(socket) => self.link.open(socket, &self.url),
                Output::Write(socket, bytes) => {
                    let limit = self.connection.write_limit(socket, self.clock.now());
                    if !self.link.write(socket, bytes, limit).await {
                        let now = self.clock.now();
                        self.connection.closed(socket, Closed::Lost, now);
                    }
                }
                Output::Close(socket) => {
                    let limit = self.connection.write_limit(socket, self.clock.now());
                    self.link.close(socket, limit).await;
                }
                Output::Abandon(socket) => self.link.abandon(socket),
                Output::Event(event) => self.hand_over(event),
                Output::Warn(message) => warn(&message),
            }
        }
    }

    /// An event to the app. A reconnect's time crosses over as an
    /// `Instant` on this computer's clock: the app's `Moment`s are its own
    /// (`FromConn`). A sign-out goes with the token it was about, which
    /// the connection has forgotten (it goes on signed out).
    fn hand_over(&mut self, event: Box<Event>) {
        match *event {
            Event::Status(Status::Reconnecting { attempt, retry_at }) => {
                self.out.reconnecting(attempt, self.clock.instant(retry_at));
            }
            Event::SignedOut(reason) => self.out.signed_out(reason, self.session.take()),
            _ => self.out.emit(event),
        }
    }
}

/// Says what this build couldn't read: which answer or event, and why;
/// never its contents.
fn warn(message: &str) {
    eprintln!("kizuna: {message}");
}
