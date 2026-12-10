//! The app's lifecycle (plan step C5.2; docs/02 §9.3): the computer
//! sleeping and waking, and the network changing, as the host hears them
//! from the OS.
//!
//! - **Asleep** ([`Lifecycle::Suspend`]): the socket is let go of (a
//!   goodbye to an open one; the server keeps the session a minute, so a
//!   short sleep resumes it), any wait is dropped, and nothing is timed:
//!   no attempts while asleep, however long. Commands wait in the outbox,
//!   and those unanswered go again once a connection opens, as after any
//!   drop.
//! - **Awake** ([`Lifecycle::Resume`]): connect at once, the backoff
//!   starting over. Monotonic clocks stop while the computer sleeps, so a
//!   socket left open would look alive for 2½ heartbeats after waking;
//!   waking from a suspend never trusts one.
//! - **A new network** ([`Lifecycle::NetworkChanged`]): an open connection
//!   may now be dead without a sign. It is checked: a ping that must be
//!   answered within [`CHECK_TIMEOUT`], or the socket is dropped and a new
//!   one opened at once. An attempt under way, or a wait for the next one,
//!   starts afresh at once: the old network's failures say nothing of the
//!   new one's. A `Resume` that finds a connection open (no `Suspend` came
//!   first) checks it the same way.
//!
//! Starting afresh says `Connecting`; a dead socket found by a check is
//! not a lost connection (`Reconnecting`) unless the new attempt fails
//! too, so a quick recovery is silent.

use std::time::Duration;

use kizuna_client_core::backend::{Command, Event, Lifecycle, Status};
use kizuna_client_core::time::Moment;

use super::{Connection, Output, Phase};
use crate::wire;

/// A network change's ping must be answered within this, or the
/// connection is dropped and a new one opened.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(3);

impl Connection {
    /// The app slept, woke, or the network changed (see the module docs).
    pub fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        match change {
            Lifecycle::Suspend => self.suspend(),
            Lifecycle::Resume if matches!(self.phase, Phase::Suspended) => self.start_again(now),
            Lifecycle::Resume | Lifecycle::NetworkChanged => self.recheck(now),
        }
    }

    /// Lets the socket go and times nothing until woken.
    fn suspend(&mut self) {
        match &self.phase {
            Phase::Opening { socket, .. } => {
                let socket = *socket;
                self.let_go(Output::Abandon(socket));
            }
            Phase::Open(session) => {
                let socket = session.socket();
                self.let_go(Output::Close(socket));
            }
            Phase::Waiting { .. } => {}
            // Too old stays so (its update screen); asleep or gone, nothing.
            Phase::Stopped | Phase::Suspended | Phase::Done => return,
        }
        self.phase = Phase::Suspended;
        self.emit(Event::Status(Status::Suspended));
    }

    /// Awake with a connection, or on a new network: an open connection is
    /// checked; an attempt, or a wait for one, starts afresh now.
    fn recheck(&mut self, now: Moment) {
        match &self.phase {
            Phase::Open(_) => self.check(now),
            Phase::Opening { socket, .. } => {
                let socket = *socket;
                self.let_go(Output::Abandon(socket));
                self.start_again(now);
            }
            Phase::Waiting { .. } => self.start_again(now),
            // Asleep: waking connects. Too old or gone: nothing.
            Phase::Suspended | Phase::Stopped | Phase::Done => {}
        }
    }

    /// A ping that must be answered by [`CHECK_TIMEOUT`] from now; one
    /// check at a time.
    fn check(&mut self, now: Moment) {
        let Phase::Open(session) = &mut self.phase else {
            return;
        };
        let socket = session.socket();
        if let Some(id) = session.start_check(now, now + CHECK_TIMEOUT) {
            self.write(socket, &wire::command_frame(id, None, &Command::Ping));
        }
    }

    /// The check's ping went unanswered: the socket is dead. Dropped (no
    /// goodbye), and a new one opened at once.
    pub(super) fn found_dead(&mut self, now: Moment) {
        let Phase::Open(session) = &self.phase else {
            return;
        };
        let socket = session.socket();
        self.let_go(Output::Abandon(socket));
        self.start_again(now);
    }
}
