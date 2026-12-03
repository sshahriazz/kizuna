//! The connection to the server as GPUI state (software design §6.1,
//! "Stores"; slice 1.11).
//!
//! [`Session`] owns the app's [`Backend`] (the simulated [`MockBackend`]
//! until the live one exists) and drives it from GPUI timers: it polls when
//! the backend says something is due, applies what happened and tells the
//! views ([`SessionEvent`]). Views send commands through it and match the
//! replies by [`CommandId`].
//!
//! It also keeps the rest of the UI in step with the connection:
//!
//! - **Screens** show offline or reconnecting (a banner over what was
//!   saved) through the UI kit's screen state; Developer → Screen state can
//!   still force any state.
//! - **Screen readers** hear each change ([`Session::announcement`], drawn
//!   as a live region by the app): offline, connection lost, back online,
//!   and what views add with [`Session::announce`] (a message that couldn't
//!   be sent).
//! - **The status bar** reads [`Session::status`], what is waiting to send
//!   and the round trip.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
pub use kizuna_client_core::backend::{
    Backend, BackendError, Command, CommandId, Event, MockBackend, Network, Reply, Simulation,
    Status,
};
use kizuna_ui_kit::screen::{self, ScreenState};

/// What views hear from the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The connection changed.
    Status(Status),
    /// Command accepted while not connected: it waits in the outbox.
    Queued(CommandId),
    /// The server answered.
    Reply(CommandId, Result<Reply, BackendError>),
}

/// Something screen readers should hear now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub text: SharedString,
    /// Interrupts what is being read (errors).
    pub urgent: bool,
    /// Counts announcements, so the same words can be said again.
    pub serial: u64,
}

/// The connection, and what is on its way.
pub struct Session {
    backend: Box<dyn Backend>,
    status: Status,
    /// The connection dropped (or the network went) since it was last up:
    /// coming back is news.
    was_down: bool,
    /// Sent and not yet answered.
    pending: BTreeSet<CommandId>,
    /// Of those, waiting in the outbox.
    queued: BTreeSet<CommandId>,
    announcement: Option<Announcement>,
    /// The network Developer → Network last picked.
    network: Network,
    /// Wakes the session when the backend next has something.
    driver: Option<Task<()>>,
}

impl EventEmitter<SessionEvent> for Session {}

struct Current(Entity<Session>);

impl Global for Current {}

/// Starts the app's session on `backend` (once, at start).
pub fn init(backend: Box<dyn Backend>, cx: &mut App) -> Entity<Session> {
    let session = cx.new(|cx| {
        let mut s = Session::new(backend);
        s.pump(cx);
        s
    });
    cx.set_global(Current(session.clone()));
    session
}

/// Starts the app's session on the simulated server, connecting now.
pub fn init_mock(cx: &mut App) -> Entity<Session> {
    let now = cx.background_executor().now();
    init(Box::new(MockBackend::new(now)), cx)
}

/// The app's session, once started.
#[must_use]
pub fn session(cx: &App) -> Option<Entity<Session>> {
    cx.try_global::<Current>().map(|c| c.0.clone())
}

/// The connection now (connected when there is no session: tests and the
/// Gallery have nothing to wait for).
#[must_use]
pub fn status(cx: &App) -> Status {
    session(cx).map_or(
        Status::Connected {
            rtt: Duration::ZERO,
        },
        |s| s.read(cx).status,
    )
}

impl Session {
    fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            status: backend.status(),
            backend,
            was_down: false,
            pending: BTreeSet::new(),
            queued: BTreeSet::new(),
            announcement: None,
            network: Network::Normal,
            driver: None,
        }
    }

    /// The connection now.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Commands waiting in the outbox for the connection.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.queued.len()
    }

    /// Commands sent and not yet answered (the outbox's included).
    #[must_use]
    pub fn unanswered(&self) -> usize {
        self.pending.len()
    }

    /// What screen readers should hear now, if anything.
    #[must_use]
    pub fn announcement(&self) -> Option<&Announcement> {
        self.announcement.as_ref()
    }

    /// Sends `command`; its [`SessionEvent::Reply`] carries the id returned.
    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) -> CommandId {
        let now = cx.background_executor().now();
        let id = self.backend.send(command, now);
        self.pending.insert(id);
        self.pump(cx);
        id
    }

    /// Developer → Network: simulates `simulation` (false if the backend
    /// can't, a live one).
    pub fn simulate(&mut self, simulation: Simulation, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let done = self.backend.simulate(simulation, now);
        if done && let Simulation::Network(network) = simulation {
            self.network = network;
        }
        self.pump(cx);
        done
    }

    /// The network Developer → Network last picked.
    #[must_use]
    pub fn network(&self) -> Network {
        self.network
    }

    /// Tells screen readers `text` (`urgent`: interrupting).
    pub fn announce(
        &mut self,
        text: impl Into<SharedString>,
        urgent: bool,
        cx: &mut Context<Self>,
    ) {
        let serial = self.announcement.as_ref().map_or(1, |a| a.serial + 1);
        self.announcement = Some(Announcement {
            text: text.into(),
            urgent,
            serial,
        });
        cx.notify();
    }

    /// Applies what the backend has up to now, then sleeps until it next
    /// has something.
    fn pump(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        for event in self.backend.poll(now) {
            self.apply(event, cx);
        }
        self.driver = self.backend.next_wake().map(|at| {
            let wait = at.saturating_duration_since(now);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |s, cx| s.pump(cx));
            })
        });
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match &event {
            Event::Status(status) => self.status_changed(*status, cx),
            Event::Queued(id) => {
                self.queued.insert(*id);
            }
            Event::Reply(id, _) => {
                self.pending.remove(id);
                self.queued.remove(id);
            }
        }
        cx.emit(match event {
            Event::Status(s) => SessionEvent::Status(s),
            Event::Queued(id) => SessionEvent::Queued(id),
            Event::Reply(id, r) => SessionEvent::Reply(id, r),
        });
        cx.notify();
    }

    fn status_changed(&mut self, status: Status, cx: &mut Context<Self>) {
        let before = self.status;
        self.status = status;
        match status {
            Status::Offline => {
                self.was_down = true;
                self.announce(
                    "You're offline. Messages you send wait and go out when you're back.",
                    false,
                    cx,
                );
            }
            Status::Reconnecting { attempt: 1, .. } => {
                self.was_down = true;
                self.announce(
                    "Lost the connection to the server. Reconnecting…",
                    false,
                    cx,
                );
            }
            Status::Connected { .. } if self.was_down => {
                self.was_down = false;
                let waiting = self.queued.len();
                let text = match waiting {
                    0 => "Connected again.".to_owned(),
                    1 => "Connected again. Sending 1 waiting message.".to_owned(),
                    n => format!("Connected again. Sending {n} waiting messages."),
                };
                self.announce(text, false, cx);
            }
            _ => {}
        }
        // The outbox goes out on connecting: those commands are in flight.
        if status.is_connected() && !before.is_connected() {
            self.queued.clear();
        }
        screen::set_connection_state(screen_state(status, self.was_down), cx);
    }
}

/// What screens show for `status`: content, with a banner while offline or
/// reconnecting (connecting again after being down counts as
/// reconnecting; connecting at start shows what was saved).
#[must_use]
pub fn screen_state(status: Status, was_down: bool) -> ScreenState {
    match status {
        Status::Offline => ScreenState::Offline,
        Status::Reconnecting { .. } => ScreenState::Reconnecting,
        Status::Connecting if was_down => ScreenState::Reconnecting,
        Status::Connecting | Status::Connected { .. } => ScreenState::Populated,
    }
}

/// The connection in words: the status bar's pill.
#[must_use]
pub fn status_label(status: Status) -> String {
    match status {
        Status::Connecting => "Connecting…".into(),
        Status::Connected { .. } => "Connected".into(),
        Status::Reconnecting { attempt: 1, .. } => "Reconnecting…".into(),
        Status::Reconnecting { attempt, .. } => format!("Reconnecting (try {attempt})…"),
        Status::Offline => "Offline".into(),
    }
}

#[cfg(test)]
mod tests;
