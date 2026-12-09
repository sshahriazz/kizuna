//! The client engine as GPUI state (software design §6.1, "Stores"; ADR
//! 038): the binding between the app's views and
//! [`kizuna_client_engine::Engine`].
//!
//! The engine holds the logic (what to fetch and send, the stores, who is
//! signed in, what screen readers hear); [`Session`] only drives it:
//!
//! - **Intents in.** Views call its methods ([`Session::open_channel`],
//!   [`Session::send_message`], …), each one [`Intent`] handed to the
//!   engine with the executor's clock as `now`.
//! - **Polls.** After each intent, when the backend has news (the live
//!   connection's frames) and at the engine's next wake (a GPUI timer).
//! - **Changes out.** Each poll's changed topics and notices become
//!   [`SessionEvent`]s (one per topic per poll), and the views that read
//!   the session are notified once.
//! - **Effects run here** (`effects`): what screen readers should hear
//!   ([`Session::announcement`], drawn by the app as a live region),
//!   keeping and forgetting the session in the vault (the OS keychain),
//!   wiping this device's state for the person ([`Prefs::account`]), and
//!   ending a session at the server off the UI thread. The host supplies
//!   what the engine never holds: the server's address, the vault, the
//!   state folder and the identity host.
//!
//! The backend is the simulated [`MockBackend`] ([`init_mock`]), or, when a
//! server is configured, the real connection with the mock answering what
//! the server can't yet ([`init_live`], slice 2.3), restoring the session
//! kept in the keychain before it connects.
//!
//! C16 makes this binding thin: one small entity per topic.

mod effects;
mod live;
mod reads;
mod screen_state;
mod views;

use std::sync::Arc;
use std::time::Duration;

pub use kizuna_client_store::{
    Channels, Delivery, DeviceSessions, KEEP, LOCAL_PREFIX, LocalId, MessageKey, Messages,
    NOT_SENT, Outgoing, Page, People, RECENT, Settings, Window, Workspaces,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
pub use kizuna_client_core::backend::invites::{InviteErrorCode, InvitePreview, Problem};
pub use kizuna_client_core::backend::{
    ApiError, Backend, BackendError, Category, CategoryId, Channel, ChannelHead, ChannelId,
    ChannelKind, ChannelList, ChannelRef, ChatMessage, Command, CommandId, ConversationCommand,
    ConversationReply, DeviceSession, DeviceSessionId, DirectoryCommand, DirectoryReply, ErrorCode,
    Event, History, HistoryAnchor, Id, IdError, IdentityCommand, IdentityReply, Invite, MessageId,
    MessageKind, MessagingCommand, MessagingReply, MockBackend, Network, Person, PersonId,
    Platform, Preferences, PreferencesPatch, Profile, Push, Refusal, Reply, RevokeTarget, SOMEONE,
    ServerCode, ServerInfo, SignedOutReason, Simulation, Status, Workspace, WorkspaceChannels,
    WorkspaceId, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility, channels, invite_defaults,
    invites, messages, profiles,
};
pub use kizuna_client_core::invite_preview::PreviewFailure;
pub use kizuna_client_core::time::Moment;
pub use kizuna_client_core::vault::{MemoryVault, StoredSession, Vault};
pub use kizuna_client_engine::{
    Engine, Intent, Mode, Notice, Outcome, Revision, Topic, UpdateRequired, seconds,
};
use kizuna_client_host_native::clock::HostClock;
pub use kizuna_client_host_native::keychain::Keychain;
pub use kizuna_client_host_native::prefs::Prefs;
pub use kizuna_client_host_native::{HybridBackend, LiveBackend};
pub use live::init_live;
pub use screen_state::{ScreenState, screen_state};

/// What views hear from the session: a topic that changed (once per
/// poll), or something that happened once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The connection changed ([`Topic::Connection`]).
    Status(Status),
    /// The "Slow down" countdown started or ended ([`Topic::SlowDown`]).
    SlowDown,
    /// What is waiting or unanswered changed ([`Topic::Outbox`]): read
    /// [`Session::waiting`], or [`Session::is_waiting`] for one command.
    Outbox,
    /// Who is signed in changed ([`Topic::Account`]).
    Account,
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
    /// The server no longer takes the session (expired, revoked, the
    /// account turned off): it is forgotten (the keychain entry and this
    /// device's state for the person); sign in again.
    SignedOut(SignedOutReason),
    /// The person's workspaces (or the policy) changed: [`Session::workspaces`].
    Workspaces,
    /// `workspace`'s channels or categories changed (loaded, failed, one
    /// made or pushed, or forgotten): [`Session::channels`].
    Channels { workspace: WorkspaceId },
    /// Which channel is open, the recently opened, or what this connection
    /// receives changed ([`Topic::Subscriptions`]).
    Subscriptions,
    /// `channel`'s window changed: messages arrived live (`added`: what
    /// they are known by, in the order they came), or a page arrived, was
    /// dropped or failed, or it was forgotten (`added` empty):
    /// [`Session::messages`].
    Messages {
        channel: ChannelId,
        added: Vec<MessageKey>,
    },
    /// `channel`'s head moved: [`Messages::head`].
    ChannelHead { channel: ChannelId },
    /// Your message `local` in `channel` reached the server: it is message
    /// `id` now (sent after the [`SessionEvent::Messages`] that shows it).
    Sent {
        channel: ChannelId,
        local: LocalId,
        id: MessageId,
    },
    /// Someone's name arrived, or stopped being on its way:
    /// [`Session::people`].
    People,
    /// Where the person is signed in changed: [`Session::sessions`].
    Sessions,
    /// The person's preferences changed: [`Session::settings`].
    Preferences,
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

/// What the host supplies when it runs the engine's effects (live): the
/// server's address, where the session is kept, this device's state
/// folder, and where people sign in.
#[derive(Default, Clone)]
struct Host {
    base_url: Option<String>,
    vault: Option<Arc<dyn Vault>>,
    /// Its part for the person ([`Prefs::account`]: rail order, caches) is
    /// wiped when the session ends.
    prefs: Option<Prefs>,
    /// "idm-dev.bitbound.app" (live, once the server has said).
    identity_host: Option<String>,
}

/// The engine, driven from GPUI.
pub struct Session {
    engine: Engine,
    /// The executor's clock as the engine's `now` (C6: the portable crates
    /// take a `Moment`; the conversion is here).
    clock: HostClock,
    host: Host,
    announcement: Option<Announcement>,
    /// Wakes the session at the engine's next wake.
    driver: Option<Task<()>>,
    /// Wakes the session when the live connection has news.
    listener: Option<Task<()>>,
    /// Redraws the "Slow down" countdown each second.
    slow_ticker: Option<Task<()>>,
    /// Keeping the session in the vault failed (since last asked).
    keep_failed: Option<String>,
}

impl EventEmitter<SessionEvent> for Session {}

struct Current(Entity<Session>);

impl Global for Current {}

/// Starts the app's session on `backend`, the simulation's way (nobody
/// signs in), its clock counting from now. Once, at start.
pub fn init(backend: Box<dyn Backend>, cx: &mut App) -> Entity<Session> {
    start(backend, Mode::Sample, Host::default(), cx)
}

/// Starts a session on `backend` in `mode`, with what the host supplies.
fn start(backend: Box<dyn Backend>, mode: Mode, host: Host, cx: &mut App) -> Entity<Session> {
    let clock = HostClock::starting_at(cx.background_executor().now());
    let session = cx.new(|cx| {
        let mut s = Session {
            engine: Engine::new(backend, mode),
            clock,
            host,
            announcement: None,
            driver: None,
            listener: None,
            slow_ticker: None,
            keep_failed: None,
        };
        s.listen(cx);
        s.pump(cx);
        s
    });
    cx.set_global(Current(session.clone()));
    session
}

/// Starts a session on `backend` standing in for a real server, signed in
/// as a test person (tests of what live sessions do; never the app).
#[cfg(feature = "test-support")]
pub fn init_as_server(backend: Box<dyn Backend>, cx: &mut App) -> Entity<Session> {
    // A closed port: anything that would reach it fails at once.
    init_as_server_at(backend, "http://127.0.0.1:9", cx)
}

/// [`init_as_server`], with HTTP calls (the invite preview) going to
/// `base_url` (a test's own little server).
#[cfg(feature = "test-support")]
pub fn init_as_server_at(
    backend: Box<dyn Backend>,
    base_url: &str,
    cx: &mut App,
) -> Entity<Session> {
    let account = StoredSession {
        token: "test".into(),
        session_id: "test-session".into(),
        device_id: "test-device".into(),
        principal: kizuna_client_core::sign_in::Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            username_confirmed: true,
            display_name: "Ada".into(),
        },
    };
    let host = Host {
        base_url: Some(base_url.to_owned()),
        ..Host::default()
    };
    start(
        backend,
        Mode::Live {
            account: Some(account),
        },
        host,
        cx,
    )
}

/// Starts the app's session on the simulated server, connecting now (its
/// wall times are this computer's, read at each command, so mock messages
/// show real dates, after a sleep too).
pub fn init_mock(cx: &mut App) -> Entity<Session> {
    // The mock starts at the clock's origin: now.
    init(
        Box::new(MockBackend::new(Moment::ZERO).with_wall_clock_source(wall_clock_ms)),
        cx,
    )
}

/// Now, as ms since the epoch (when a message was written).
fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn log_warn(message: &str) {
    eprintln!("kizuna: {message}");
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
        |s| s.read(cx).engine.status(),
    )
}

impl Session {
    /// The engine's `now`: the executor's clock, as a [`Moment`].
    fn now(&self, cx: &App) -> Moment {
        self.clock.moment(cx.background_executor().now())
    }

    /// Hands the engine `intent` now and polls: what it changed reaches
    /// views at once.
    pub fn handle(&mut self, intent: Intent, cx: &mut Context<Self>) -> Outcome {
        let outcome = self.engine.handle(intent, self.now(cx));
        self.pump(cx);
        outcome
    }

    /// Polls whenever the backend says it has news (a live connection).
    fn listen(&mut self, cx: &mut Context<Self>) {
        self.listener = self.engine.news().map(|news| {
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

    /// Polls the engine now, tells views what changed, runs its effects,
    /// then sleeps until its next wake.
    fn pump(&mut self, cx: &mut Context<Self>) {
        let now = self.now(cx);
        let update = self.engine.poll(now);
        let next_wake = update.next_wake;
        self.publish(update, cx);
        self.driver = next_wake.map(|at| {
            let wait = at.saturating_duration_since(now);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |s, cx| s.pump(cx));
            })
        });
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
