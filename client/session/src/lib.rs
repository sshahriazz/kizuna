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
//! - **Redraws by topic** (`watch`, plan step C2.2). Each [`Topic`] a view
//!   shows has one small entity, a [`Watch`], notified when a poll reports
//!   the topic changed; the session itself is never notified for a topic.
//!   A view observes the watches of the topics it reads
//!   ([`observe_topic`], which holds the watch), so a change wakes only the
//!   views that show it; a [`Feed`] does this for a view model
//!   (`kizuna_client_view`), redrawing only when the model changed.
//! - **Events out.** Each poll's changed topics and notices also become
//!   [`SessionEvent`]s (one per topic per poll), for code that waits on
//!   what happened (a dialog for its reply).
//! - **Effects run here** (`effects`): what screen readers should hear
//!   ([`Session::announcement`], drawn by the app as a live region),
//!   keeping and forgetting the session in the vault (the OS keychain),
//!   wiping this device's state for the person ([`Prefs::account`]), and off
//!   the UI thread ending a session at the server, uploads (`transfers`) and
//!   data exports (`exports`). The host supplies what the engine never holds:
//!   the server's address, the vault, the state folder and the identity host.
//!
//! The backend is the simulated [`MockBackend`] ([`init_mock`]), or, when a
//! server is configured, the real connection ([`init_live`], `live`, slice
//! 2.3), restoring the session kept in the keychain before it connects.
//!
//! **The OS** (`os`, plan step C5.2): [`Session::follow_os`], called once
//! by the app at launch, hands the engine the computer's sleep and wake
//! and network changes ([`Lifecycle`]).
//!
//! **What this device keeps** (`local`, O4 and O5): the signed-in
//! person's local database ([`LocalStores`]), opened as the session
//! starts and after each sign-in and handed to the engine, which opens on
//! the snapshots it holds and keeps the outbox and the snapshots in it.
//!
//! **Render counts** ([`RenderCounts`], [`rendered`], plan step C2.4): the
//! harness v2's screen tests use to prove a change redraws only the views
//! that show it.

mod effects;
mod exports;
mod faces;
mod feed;
mod file_previews;
mod folders;
mod live;
mod local;
mod os;
mod pictures;
mod reads;
mod render_count;
mod save_file;
mod saves;
mod screen_state;
mod transfers;
mod views;
mod watch;

use std::sync::Arc;
use std::time::Duration;

pub use kizuna_client_store::{
    Channels, Delivery, DeviceSessions, FileSave, FileSaves, KEEP, LOCAL_PREFIX, LocalId,
    MessageKey, Messages, NOT_SENT, Outgoing, Page, People, RECENT, SaveFailure, SaveState,
    Settings, Window, Workspaces,
};

pub use feed::{Feed, FeedOf, Retime};
pub use file_previews::{Budget, Cache, PreviewFile};
pub use folders::{preview_files_folder, previews_folder};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Subscription, Task,
};
/// The computer sleeping and waking, and a new network (C5.2).
pub use kizuna_client_core::backend::Lifecycle;
pub use kizuna_client_core::backend::invites::{InviteErrorCode, InvitePreview, Problem};
pub use kizuna_client_core::backend::media::PreviewDraft;
pub use kizuna_client_core::backend::{
    Answered, ApiError, AttachmentId, Backend, BackendError, Category, CategoryId, Channel,
    ChannelHead, ChannelId, ChannelKind, ChannelList, ChannelRef, ChatMessage, Command, CommandId,
    ConversationCommand, ConversationReply, DeviceSession, DeviceSessionId, DirectoryCommand,
    DirectoryReply, ErrorCode, Event, History, HistoryAnchor, Id, IdError, IdentityCommand,
    IdentityReply, Invite, MessageId, MessageKind, MessagingCommand, MessagingReply, MockBackend,
    Network, Person, PersonId, Platform, Preferences, PreferencesPatch, Profile, Push, Refusal,
    Reply, RevokeTarget, SOMEONE, ServerCode, ServerInfo, SignedOutReason, Simulation, Status,
    Workspace, WorkspaceChannels, WorkspaceId, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility,
    channels, invite_defaults, invites, messages, profiles,
};
pub use kizuna_client_core::invite_preview::PreviewFailure;
pub use kizuna_client_core::time::Moment;
pub use kizuna_client_core::vault::{MemoryVault, StoredSession, Vault};
pub use kizuna_client_engine::{
    Engine, Intent, MediaIntent, MessagingIntent, Mode, Notice, Outcome, ReadStateIntent, Revision,
    Topic, UpdateRequired, seconds,
};
pub use kizuna_client_host_native::LiveBackend;
use kizuna_client_host_native::clock::HostClock;
pub use kizuna_client_host_native::keychain::Keychain;
pub use kizuna_client_host_native::prefs::Prefs;
pub use live::init_live;
#[cfg(feature = "test-support")]
pub use live::{init_as_server, init_as_server_at, init_as_server_keeping};
#[cfg(any(test, feature = "test-support"))]
pub use local::memory::MemoryStores;
pub use local::{LocalStores, OpenError, app_stores};
pub use pictures::{FileReader, LINK_ASK_AGAIN, LINK_WAIT, ReadFailure};
pub use render_count::{RenderCounts, rendered};
pub use screen_state::{ScreenState, screen_state};
pub use transfers::{MadeFile, MadeFiles, MadeFor, Making};
pub use watch::{Observed, Watch, observe_topic};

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
    /// Someone watched is online, idle or away now, or whom is watched
    /// changed: [`Session::presences`].
    Presence,
    /// The person's layout changed: [`Session::layout`].
    Layout,
    /// The invites to the person changed: [`Session::invitations`].
    Invitations,
    /// The person's DMs and groups changed: [`Session::dms`].
    Dms,
    /// The threads inbox, or a thread known by its root, changed:
    /// [`Session::threads`].
    Threads,
    /// `forum`'s posts or tags changed (loaded, failed, one made or
    /// changed, or forgotten): [`Session::forums`].
    Forum { forum: ChannelId },
    /// `channel`'s pins panel changed: [`Session::pins`].
    Pins { channel: ChannelId },
    /// The person's saved messages changed: [`Session::saved`].
    Saved,
    /// The person's scheduled messages changed: [`Session::scheduled`].
    Scheduled,
    /// The person's drafts changed: [`Session::drafts`].
    Drafts,
    /// The person's recent searches changed (this device's).
    RecentSearches,
    /// `workspace`'s held messages changed: [`Session::held_messages`].
    Held { workspace: WorkspaceId },
    /// Who is typing in `channel` changed: [`Session::typing_line`].
    Typing { channel: ChannelId },
    /// Where conversations are read up to, their mentions or the "New
    /// messages" divider changed: [`Session::read_states`].
    ReadStates,
    /// The inbox or its unread counts changed: [`Session::notifications`].
    Inbox,
    /// The notification preferences changed: [`Session::notifications`].
    NotificationPrefs,
    /// The server says this device may post an OS notification: post it
    /// if [`Engine::should_notify`] agrees.
    Alert(Box<kizuna_client_core::backend::Alert>),
    /// The files being uploaded changed (one attached, further along,
    /// ready, failed or removed): [`Session::uploads`].
    Uploads,
    /// Download links arrived or were refused: [`Session::downloads`].
    Downloads,
    /// A file downloaded to this device went further, was saved, failed
    /// or was forgotten: [`Session::file_saves`].
    FileSaves,
    /// `channel`'s files changed (a page arrived or failed, or the list
    /// was forgotten): [`Session::channel_files`].
    ChannelFiles { channel: ChannelId },
    /// `workspace`'s access changed (roles, what the person may do,
    /// moderation, screening, a channel's list; loaded, failed or
    /// forgotten): [`Session::access`].
    Access { workspace: WorkspaceId },
    /// The audit log shown changed (a page arrived or failed, an entry was
    /// pushed, or it was closed): [`Session::audit_log`].
    AuditLog,
    /// The person's data requests or an export's download changed:
    /// [`Session::data_requests`].
    DataRequests,
    /// Whether the person's local database can't be read changed:
    /// [`Session::local_lost`].
    LocalLost,
}

/// Something screen readers should hear now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub text: SharedString,
    /// Interrupts what is being read (errors).
    pub urgent: bool,
    /// Counts announcements, so the same words can be said again.
    pub serial: u64,
    /// It says how the connection is (gone, back, "Slow down"): a screen
    /// whose status line already says so need not say it again.
    pub connection: bool,
}

/// How many announcements the session keeps, so a live region drawn after
/// several came in one update still has each to say.
pub const ANNOUNCEMENTS_KEPT: usize = 8;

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
    /// Where each person's local database is (live; `None`: kept in
    /// memory only).
    local: Option<Arc<dyn LocalStores>>,
}

/// The engine, driven from GPUI. Notified itself only for what the binding
/// keeps (the announcement, the identity host); topics notify their
/// [`Watch`].
pub struct Session {
    engine: Engine,
    /// The executor's clock as the engine's `now` (C6: the portable crates
    /// take a `Moment`; the conversion is here).
    clock: HostClock,
    host: Host,
    /// The last few announcements, oldest first ([`ANNOUNCEMENTS_KEPT`]).
    announcements: std::collections::VecDeque<Announcement>,
    /// Wakes the session at the engine's next wake.
    driver: Option<Task<()>>,
    /// Wakes the session when the live connection has news.
    listener: Option<Task<()>>,
    /// Asks for the links the file readers need ([`Session::serve_readers`]).
    readers: Option<Task<()>>,
    /// Notifies the "Slow down" countdown's watch each shown second.
    slow_ticker: Option<Task<()>>,
    /// Keeping the session in the vault failed (since last asked).
    keep_failed: Option<String>,
    /// Each topic's entity, while a view holds it.
    watches: watch::Watches,
    /// The uploads streaming now (C24).
    transfers: transfers::Transfers,
    /// Following the OS's sleep, wake and network ([`Session::follow_os`]).
    os: Option<os::Following>,
    /// The data exports downloading now (C25).
    exports: exports::Exports,
    /// The files downloading to this device now (C24).
    saves: saves::Saves,
    /// The files fetched for the system's previewer (Quick Look).
    previews: file_previews::Previews,
    /// The download links, for the readers of files shown ([`Session::file_reader`]).
    links: Arc<pictures::LinkBook>,
    /// The avatars' pictures, and what they wait for ([`faces`]).
    faces: Arc<faces::Faces>,
    /// How many times a view said it shows files (`MediaIntent::ShowFiles`): the redraw guard
    /// counts them per frame ([`Session::files_shown_asks`]).
    show_files: u64,
    /// Whose local database was last opened (or tried): wiped when the
    /// engine forgets them.
    local_person: Option<String>,
    /// The sign-in couldn't be kept in the vault (the next launch is
    /// signed out): their database goes as the app quits.
    unkept: bool,
    /// Their local database can never be read as it is ([`Session::local_lost`]).
    local_lost: bool,
    /// Writes the snapshots as the app quits.
    _quit: Option<Subscription>,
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
    let links: Arc<pictures::LinkBook> = Arc::default();
    let session = cx.new(|cx| {
        let mut s = Session {
            engine: Engine::new(backend, mode),
            clock,
            host,
            announcements: std::collections::VecDeque::new(),
            driver: None,
            listener: None,
            readers: None,
            slow_ticker: None,
            keep_failed: None,
            watches: watch::Watches::default(),
            transfers: transfers::Transfers::default(),
            os: None,
            exports: exports::Exports::default(),
            saves: saves::Saves::default(),
            previews: file_previews::Previews::default(),
            faces: faces::Faces::new(&links),
            links,
            show_files: 0,
            local_person: None,
            unkept: false,
            local_lost: false,
            _quit: None,
        };
        // Before the first poll: the last state shows at once (O5).
        s.open_local(cx);
        s._quit = Some(cx.on_app_quit(|s: &mut Session, cx| {
            s.at_quit(cx);
            async {}
        }));
        s.listen(cx);
        s.serve_readers(cx);
        s.pump(cx);
        s
    });
    cx.set_global(Current(session.clone()));
    // Every avatar draws a person's chosen colour and picture from the session (G39).
    faces::lend_book(&session, cx);
    session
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
    /// The engine's `now`: the executor's clock, as a [`Moment`] (for a
    /// view model's arguments that carry the time, [`Feed::new_timed`]).
    #[must_use]
    pub fn now(&self, cx: &App) -> Moment {
        self.clock.moment(cx.background_executor().now())
    }

    /// Hands the engine `intent` now and polls: what it changed reaches
    /// views at once.
    pub fn handle(&mut self, intent: Intent, cx: &mut Context<Self>) -> Outcome {
        if matches!(intent, Intent::Media(MediaIntent::ShowFiles { .. })) {
            self.show_files = self.show_files.saturating_add(1);
        }
        let outcome = self.engine.handle(intent, self.now(cx));
        self.pump(cx);
        outcome
    }

    /// How many times views have said they show files (`MediaIntent::ShowFiles`) since the
    /// session began, asked for or not: nothing drawn again (a GIF playing) may say it again
    /// (tests, the redraw guard).
    #[must_use]
    pub const fn files_shown_asks(&self) -> u64 {
        self.show_files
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
        // Asleep reads as connecting: nobody sees it, and waking connects.
        Status::Connecting | Status::Suspended => "Connecting…".into(),
        Status::Connected { .. } => "Connected".into(),
        Status::Reconnecting { attempt: 1, .. } => "Reconnecting…".into(),
        Status::Reconnecting { attempt, .. } => format!("Reconnecting (try {attempt})…"),
        Status::Offline => "Offline".into(),
        Status::Failed => "Can't connect".into(),
    }
}

#[cfg(test)]
mod tests;
