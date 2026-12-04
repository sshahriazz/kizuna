//! The connection to the server as GPUI state (software design §6.1,
//! "Stores"; slice 1.11).
//!
//! [`Session`] owns the app's [`Backend`] and drives it from GPUI: it polls
//! when the backend says something is due (a timer) or has news (the live
//! connection's frames), applies what happened and tells the views
//! ([`SessionEvent`]). Views send commands through it and match the
//! replies by [`CommandId`].
//!
//! The backend is the simulated [`MockBackend`] ([`init_mock`]), or, when a
//! server is configured, the real connection with the mock answering what
//! the server can't yet ([`init_live`], slice 2.3).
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
//! - **The status bar** reads [`Session::status`], what is waiting to send,
//!   the round trip and, after a command was refused for going too fast,
//!   the "Slow down" countdown ([`Session::slow_down`]).
//! - **A build too old** for the server hears [`SessionEvent::UpdateRequired`]
//!   (the app shows its update screen).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
pub use kizuna_client_core::backend::{
    Backend, BackendError, Command, CommandId, Event, HybridBackend, LiveBackend, MockBackend,
    Network, Reply, ServerInfo, Simulation, Status,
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
    /// A connection opened: who the server is.
    Welcome(ServerInfo),
    /// The server won't accept this build; it stops connecting until
    /// [`Session::retry_now`].
    UpdateRequired {
        min_client_version: String,
        release_url: String,
    },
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
    /// Wakes the session when the live connection has news.
    listener: Option<Task<()>>,
    /// Who the server is (live, once connected).
    server: Option<ServerInfo>,
    /// The real server, not the simulation (Developer → Network faults
    /// don't apply).
    live: bool,
    /// Refused for going too fast: nothing more until then.
    slow_until: Option<Instant>,
    /// Redraws the "Slow down" countdown each second.
    slow_ticker: Option<Task<()>>,
}

impl EventEmitter<SessionEvent> for Session {}

struct Current(Entity<Session>);

impl Global for Current {}

/// Starts the app's session on `backend` (once, at start).
pub fn init(backend: Box<dyn Backend>, cx: &mut App) -> Entity<Session> {
    let session = cx.new(|cx| {
        let mut s = Session::new(backend);
        s.listen(cx);
        s.pump(cx);
        s
    });
    cx.set_global(Current(session.clone()));
    session
}

/// Starts the app's session on the server at `base_url` (`http(s)://…`),
/// connecting now; the mock answers what the server can't yet.
///
/// # Errors
/// `base_url` is not a server address, or the connection can't start.
pub fn init_live(base_url: &str, cx: &mut App) -> Result<Entity<Session>, String> {
    let live = LiveBackend::start(base_url)?;
    let session = init(Box::new(HybridBackend::new(live)), cx);
    session.update(cx, |s, _| s.live = true);
    Ok(session)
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
            listener: None,
            server: None,
            live: false,
            slow_until: None,
            slow_ticker: None,
        }
    }

    /// Talking to a real server (else the simulation).
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Who the server said it is when the connection last opened.
    #[must_use]
    pub fn server(&self) -> Option<&ServerInfo> {
        self.server.as_ref()
    }

    /// How long until commands may go again, after one was refused for
    /// going too fast (`None`: they may now).
    #[must_use]
    pub fn slow_down(&self, now: Instant) -> Option<Duration> {
        self.slow_until
            .map(|until| until.saturating_duration_since(now))
            .filter(|left| !left.is_zero())
    }

    /// Connect now instead of waiting for the next attempt (Retry; also
    /// after "Update required", to ask again).
    pub fn retry_now(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.backend.retry_now(now);
        self.pump(cx);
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

    /// Polls whenever the backend says it has news (a live connection).
    fn listen(&mut self, cx: &mut Context<Self>) {
        self.listener = self.backend.news().map(|news| {
            cx.spawn(async move |this, cx| {
                loop {
                    news.notified().await;
                    if this.update(cx, |s, cx| s.pump(cx)).is_err() {
                        return;
                    }
                }
            })
        });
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
            Event::Reply(id, result) => {
                self.pending.remove(id);
                self.queued.remove(id);
                if let Err(BackendError::RateLimited { retry_after }) = result {
                    self.slowed(*retry_after, cx);
                }
            }
            Event::Welcome(info) => self.server = Some(info.clone()),
            Event::UpdateRequired { .. } => {}
        }
        cx.emit(match event {
            Event::Status(s) => SessionEvent::Status(s),
            Event::Queued(id) => SessionEvent::Queued(id),
            Event::Reply(id, r) => SessionEvent::Reply(id, r),
            Event::Welcome(info) => SessionEvent::Welcome(info),
            Event::UpdateRequired {
                min_client_version,
                release_url,
            } => SessionEvent::UpdateRequired {
                min_client_version,
                release_url,
            },
        });
        cx.notify();
    }

    /// A command was refused for going too fast: say so once, and count
    /// down until commands may go again.
    fn slowed(&mut self, retry_after: Duration, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let already = self.slow_down(now).is_some();
        let until = now + retry_after;
        self.slow_until = Some(self.slow_until.map_or(until, |u| u.max(until)));
        if !already {
            let secs = seconds(retry_after);
            let unit = if secs == 1 { "second" } else { "seconds" };
            self.announce(
                format!("Slow down. You can send again in {secs} {unit}."),
                true,
                cx,
            );
        }
        self.slow_ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                let left = this
                    .update(cx, |s, cx| {
                        let now = cx.background_executor().now();
                        cx.notify();
                        let left = s.slow_down(now);
                        if left.is_none() {
                            s.slow_until = None;
                        }
                        left
                    })
                    .ok()
                    .flatten();
                let Some(left) = left else { return };
                // Wake as the shown second changes.
                let step = Duration::from_nanos(u64::from(left.subsec_nanos()));
                let step = if step.is_zero() {
                    Duration::from_secs(1)
                } else {
                    step
                };
                cx.background_executor().timer(step).await;
            }
        }));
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

/// Whole seconds left, rounded up (what a countdown shows).
#[must_use]
pub fn seconds(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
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
