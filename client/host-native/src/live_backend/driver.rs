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
//!
//! What must outlive a panic here is [`Kept`], borrowed: the supervisor
//! (`supervisor.rs`, O6) starts a new driver on it after one.

use kizuna_client_core::backend::{Event, Status};
use kizuna_client_protocol::connection::{Closed, Connection, Entropy, Output};

use super::ToConn;
use super::socket::{Link, News};
use super::supervisor::Kept;
use crate::clock::HostClock;

/// The socket thread's state: one connection's, on what is kept across
/// them.
pub(super) struct Driver<'k> {
    kept: &'k mut Kept,
    connection: Connection,
    clock: HostClock,
    link: Link,
    /// The app is gone: the goodbye is carried out, then the thread ends.
    stopped: bool,
}

/// What woke the driver.
enum Woken {
    /// The app asked for something (`None`: it dropped the backend).
    App(Option<ToConn>),
    Socket(News),
    /// The connection's next wake came.
    Time,
}

impl<'k> Driver<'k> {
    /// A new connection as `kept` says (its address, this build, the
    /// session, the keys' prefix and the keys kept from an earlier run of
    /// the app, O4); it starts opening when [`Driver::run`] does. The
    /// commands a connection before it took and never answered (it
    /// panicked) wait in its outbox and go once it is up, with the keys
    /// they had, as after a drop.
    pub(super) fn new(kept: &'k mut Kept) -> Self {
        let clock = HostClock::new();
        let entropy = Entropy {
            key_prefix: kept.key_prefix,
            jitter_seed: fastrand::u64(..),
        };
        let mut connection = Connection::new(
            kept.client.clone(),
            kept.session.clone(),
            entropy,
            clock.now(),
        );
        for (id, key) in &kept.keys {
            connection.keep_key(*id, *key);
        }
        // Only what the app's retry rules let go again after a drop (D11).
        connection.resend_only(kizuna_client_engine::retry::sent_again_after_a_drop);
        // A list that would be old by the next connection never waits.
        connection.queue_only(kizuna_client_engine::retry::waits_for_a_connection);
        // The session the one before it would have resumed (O6, D13), once
        // from each place: a restart that panicked again before moving on
        // starts a new session, so an event it can't take isn't replayed
        // again and again.
        if let Some(ticket) = kept.resume.take()
            && kept.resumed_at != Some(ticket.seen())
        {
            kept.resumed_at = Some(ticket.seen());
            connection.resume_from(ticket);
        }
        // On their way when it panicked: as unanswered after a drop.
        for (id, command) in &kept.unanswered {
            connection.adopt(*id, command.clone());
        }
        Self {
            kept,
            connection,
            clock,
            link: Link::Idle,
            stopped: false,
        }
    }

    /// Until the app is gone: do what the connection asks, then wait for
    /// the app, the socket or the time, and tell the connection.
    pub(super) async fn run(mut self) {
        loop {
            self.carry_out().await;
            self.keep_ticket();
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
            message = self.kept.rx.recv() => Woken::App(message),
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
            Woken::App(Some(ToConn::Send(id, command))) => {
                self.kept.take(id, &command);
                connection.send(id, command);
            }
            Woken::App(Some(ToConn::SendKeyed(id, key, command))) => {
                self.kept.keys.insert(id, key);
                self.kept.take(id, &command);
                connection.send_keyed(id, key, command);
            }
            Woken::App(Some(ToConn::Resend(id, command))) => {
                self.kept.take(id, &command);
                connection.resend(id, command);
            }
            Woken::App(Some(ToConn::RetryNow)) => connection.retry_now(now),
            Woken::App(Some(ToConn::Session(token))) => {
                self.kept.session.clone_from(&token);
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
            #[cfg(test)]
            Woken::App(Some(ToConn::Panic)) => panic!("a test's fault on the socket thread"),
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
                Output::Open(socket) => self.link.open(socket, &self.kept.url),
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
                Output::Event(event) => {
                    self.hand_over(event);
                    // Handed over: a restart never replays it.
                    self.keep_ticket();
                }
                Output::Warn(message) => warn(&message),
            }
        }
    }

    /// What a restart after a panic resumes: kept as it changes.
    fn keep_ticket(&mut self) {
        let ticket = self.connection.resume_ticket();
        if self.kept.resume != ticket {
            self.kept.resume = ticket;
        }
    }

    /// An event to the app. A reconnect's time crosses over as an
    /// `Instant` on this computer's clock: the app's `Moment`s are its own
    /// (`FromConn`). A sign-out goes with the token it was about, which
    /// the connection has forgotten (it goes on signed out). An answer
    /// takes its command off the kept ones first.
    fn hand_over(&mut self, event: Box<Event>) {
        let out = &self.kept.out;
        match *event {
            Event::Status(Status::Reconnecting { attempt, retry_at }) => {
                out.reconnecting(attempt, self.clock.instant(retry_at));
            }
            Event::SignedOut(reason) => out.signed_out(reason, self.kept.session.take()),
            Event::Reply(id, _) => {
                self.kept.unanswered.remove(&id);
                out.emit(event);
            }
            _ => out.emit(event),
        }
    }
}

/// Says what this build couldn't read: which answer or event, and why;
/// never its contents.
fn warn(message: &str) {
    log::warn!("{message}");
}
