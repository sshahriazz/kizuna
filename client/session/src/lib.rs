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
//!   saved): they read [`Session::screen_state`] from the session they
//!   observe, so a connection change wakes only those views.
//! - **Screen readers** hear each change ([`Session::announcement`], drawn
//!   as a live region by the app): offline, connection lost, back online,
//!   and what views add with [`Session::announce`] (a message that couldn't
//!   be sent).
//! - **The status bar** reads [`Session::status`], what is waiting to send,
//!   the round trip and, after a command was refused for going too fast,
//!   the "Slow down" countdown ([`Session::slow_down`]).
//! - **A build too old** for the server hears [`SessionEvent::UpdateRequired`]
//!   (the app shows its update screen).
//! - **Who is signed in** (live, slice 3.1): the session kept in the OS
//!   keychain is restored before the connection opens ([`init_live`]);
//!   [`Session::sign_in_as`] keeps a new one and reconnects with it;
//!   [`Session::sign_out`] forgets it here and ends it at the server. A
//!   session the server no longer takes brings [`SessionEvent::SignedOut`]
//!   (the app asks to sign in again). Either way what this device kept of
//!   the person ([`Prefs::account`]) is wiped too.
//! - **Workspaces and channels** (live, signed in; slices 4.1 and 5.1):
//!   the person's workspaces ([`Session::workspaces`]) and each opened
//!   workspace's channels and categories ([`Session::channels`]), fetched
//!   again whenever a signed-in connection opens and kept up to date by the
//!   replies and the server's pushes ([`SessionEvent::Workspaces`],
//!   [`SessionEvent::Channels`]).
//! - **Messages and people** (live, signed in; slices 6.1, 6.2): the open
//!   channel and the recently opened ones are subscribed to
//!   ([`Session::open_channel`]), again on every signed-in connection.
//!   Each keeps a window of its history, from its newest page, in
//!   [`Session::messages`]: older pages load as the reader scrolls up
//!   ([`Session::load_older`]), newer ones below a window that left the
//!   newest ([`Session::load_newer`], [`Session::jump_to_present`]); live
//!   messages append, and gaps and reconnects catch up
//!   ([`SessionEvent::Messages`]). The authors are fetched in batches as
//!   they first appear ([`Session::people`], [`SessionEvent::People`]).
//! - **Sending** (live, slices 6.1, 6.3): [`Session::send_message`] shows
//!   your message at once, sending (queued while not connected); the
//!   reply makes it the real message ([`SessionEvent::Sent`]). A send the
//!   server refuses stays, failed, with why, and screen readers hear "Your
//!   message couldn't be sent. Retry from its actions." once (politely;
//!   going too fast says "Slow down" instead).
//!   [`Session::retry_message`] sends it again with the same idempotency
//!   key; [`Session::discard_message`] deletes it, never sent.

mod screen_state;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

pub use kizuna_client_store::{
    Channels, Delivery, KEEP, LOCAL_PREFIX, LocalId, MessageKey, Messages, NOT_SENT, Outgoing,
    Page, People, RECENT, Window, Workspaces,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
pub use kizuna_client_core::backend::invites::{InviteErrorCode, InvitePreview, Problem};
pub use kizuna_client_core::backend::{
    ApiError, Backend, BackendError, Category, CategoryId, Channel, ChannelHead, ChannelId,
    ChannelKind, ChannelList, ChannelRef, ChatMessage, Command, CommandId, ConversationCommand,
    ConversationReply, DeviceSession, DeviceSessionId, DirectoryCommand, DirectoryReply, ErrorCode,
    Event, History, HistoryAnchor, Id, IdError, IdentityCommand, IdentityReply, Invite, MessageId,
    MessageKind, MessagingCommand, MessagingReply, MockBackend, Network, Person, PersonId,
    Platform, Profile, Push, Refusal, Reply, RevokeTarget, SOMEONE, ServerCode, ServerInfo,
    SignedOutReason, Simulation, Status, Workspace, WorkspaceChannels, WorkspaceId, WorkspaceKind,
    WorkspacePolicy, WorkspaceVisibility, channels, invite_defaults, invites, messages, profiles,
};
pub use kizuna_client_core::invite_preview::PreviewFailure;
pub use kizuna_client_core::time::Moment;
pub use kizuna_client_core::vault::{MemoryVault, StoredSession, Vault};
use kizuna_client_host_native::clock::HostClock;
pub use kizuna_client_host_native::keychain::Keychain;
pub use kizuna_client_host_native::prefs::Prefs;
pub use kizuna_client_host_native::{HybridBackend, LiveBackend};
pub use screen_state::{ScreenState, screen_state};
use std::sync::Arc;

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
    /// The server no longer takes the session (expired, revoked, the
    /// account turned off): it is forgotten (the keychain entry and this
    /// device's state for the person); sign in again.
    SignedOut(SignedOutReason),
    /// The server pushed something (another session opened or ended).
    Pushed(Push),
    /// The person's workspaces (or the policy) changed: [`Session::workspaces`].
    Workspaces,
    /// `workspace`'s channels or categories changed (loaded, failed, one
    /// made or pushed, or forgotten): [`Session::channels`].
    Channels { workspace: WorkspaceId },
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
    /// The executor's clock as the backend's `now` (C6: the portable
    /// crates take a `Moment`; the conversion is here).
    clock: HostClock,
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
    /// The server's address (live).
    base_url: Option<String>,
    /// Where the session is kept (live).
    vault: Option<Arc<dyn Vault>>,
    /// This device's state folder (live); its part for the person
    /// ([`Prefs::account`]: rail order, caches) is wiped when the session
    /// ends.
    prefs: Option<Prefs>,
    /// Who is signed in (live).
    account: Option<StoredSession>,
    /// Where people sign in to this server ("idm-dev.bitbound.app"; live,
    /// once the server has said).
    identity_host: Option<String>,
    /// The person's workspaces (live and signed in).
    workspaces: Workspaces,
    /// Each opened workspace's channels and categories.
    channels: Channels,
    /// Messages received live, subscriptions and channel heads.
    messages: Messages,
    /// Who the authors are.
    people: People,
}

impl EventEmitter<SessionEvent> for Session {}

struct Current(Entity<Session>);

impl Global for Current {}

/// Starts the app's session on `backend` (once, at start), its clock
/// counting from now.
pub fn init(backend: Box<dyn Backend>, cx: &mut App) -> Entity<Session> {
    let clock = HostClock::starting_at(cx.background_executor().now());
    init_on(backend, clock, cx)
}

/// [`init`], with the backend's `now` read from `clock`.
fn init_on(backend: Box<dyn Backend>, clock: HostClock, cx: &mut App) -> Entity<Session> {
    let session = cx.new(|cx| {
        let mut s = Session::new(backend, clock);
        s.listen(cx);
        s.pump(cx);
        s
    });
    cx.set_global(Current(session.clone()));
    session
}

/// Starts the app's session on the server at `base_url` (`http(s)://…`),
/// connecting now; the mock answers what the server can't yet. `prefs`
/// holds what this device keeps of the person ([`Prefs::account`]), wiped
/// when the session ends.
///
/// # Errors
/// `base_url` is not a server address, or the connection can't start.
pub fn init_live(
    base_url: &str,
    vault: Arc<dyn Vault>,
    prefs: Option<Prefs>,
    cx: &mut App,
) -> Result<Entity<Session>, String> {
    let base_url = base_url.trim_end_matches('/').to_owned();
    // Before connecting: the first Hello is already signed in.
    let account = vault.load(&base_url).unwrap_or_else(|e| {
        log_warn(&format!(
            "the saved session can't be read ({e}); signed out"
        ));
        None
    });
    let live = LiveBackend::start_with(
        &base_url,
        kizuna_build_info::RELEASE,
        account.as_ref().map(|a| a.token.clone()),
    )?;
    let session = init(Box::new(HybridBackend::new(live)), cx);
    let token = account.as_ref().map(|a| a.token.clone());
    session.update(cx, |s, cx| {
        s.attach_live(base_url.clone(), vault, prefs, account, cx);
    });
    find_identity_host(&session, base_url.clone(), cx);
    if let Some(token) = token {
        refresh_principal(&session, base_url, token, cx);
    }
    Ok(session)
}

/// Where this server's people sign in (`GET /v1/identity/sign-in-config`),
/// for screens that send people there.
fn find_identity_host(session: &Entity<Session>, base_url: String, cx: &mut App) {
    let session = session.downgrade();
    cx.spawn(async move |cx| {
        let answer = cx
            .background_executor()
            .spawn(async move { kizuna_client_host_native::sign_in::sign_in_config(&base_url) })
            .await;
        let Ok(config) = answer else { return };
        let _ = session.update(cx, |s, cx| {
            s.identity_host = Some(kizuna_client_core::sign_in::host_of(&config.issuer));
            cx.notify();
        });
    })
    .detach();
}

/// Who the kept session is, fresh from the server (`GET /v1/identity/me`):
/// the username may have been chosen on another device since. An ended
/// session is the gateway's to report (`SignedOut`); this only updates.
fn refresh_principal(session: &Entity<Session>, base_url: String, token: String, cx: &mut App) {
    let session = session.downgrade();
    cx.spawn(async move |cx| {
        let asked = token.clone();
        let answer = cx
            .background_executor()
            .spawn(async move { kizuna_client_host_native::sign_in::me(&base_url, &asked) })
            .await;
        let Ok(principal) = answer else { return };
        let _ = session.update(cx, |s, cx| {
            if s.account.as_ref().is_some_and(|a| a.token == token) {
                s.update_principal(principal, cx);
            }
        });
    })
    .detach();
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
    let session = init(backend, cx);
    session.update(cx, |s, cx| {
        s.live = true;
        s.base_url = Some(base_url.to_owned());
        s.account = Some(StoredSession {
            token: "test".into(),
            session_id: "test-session".into(),
            device_id: "test-device".into(),
            principal: kizuna_client_core::sign_in::Principal {
                id: "00000000-0000-7000-8000-000000000001".into(),
                username: "ada".into(),
                username_confirmed: true,
                display_name: "Ada".into(),
            },
        });
        s.sync_me(cx);
    });
    session
}

/// Starts the app's session on the simulated server, connecting now (its
/// wall times are this computer's, read at each command, so mock messages
/// show real dates, after a sleep too).
pub fn init_mock(cx: &mut App) -> Entity<Session> {
    // The mock starts at the clock's origin: now.
    let clock = HostClock::starting_at(cx.background_executor().now());
    init_on(
        Box::new(MockBackend::new(Moment::ZERO).with_wall_clock_source(wall_clock_ms)),
        clock,
        cx,
    )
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
    fn new(backend: Box<dyn Backend>, clock: HostClock) -> Self {
        Self {
            status: backend.status(),
            backend,
            clock,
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
            base_url: None,
            vault: None,
            prefs: None,
            account: None,
            identity_host: None,
            workspaces: Workspaces::default(),
            channels: Channels::default(),
            messages: Messages::default(),
            people: People::default(),
        }
    }

    /// The backend's `now`: the executor's clock, as a [`Moment`].
    fn now(&self, cx: &App) -> Moment {
        self.clock.moment(cx.background_executor().now())
    }

    /// Messages received live since the app opened, per channel; the
    /// subscriptions; channel heads.
    #[must_use]
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// Who people are: the signed-in person and the authors seen so far.
    #[must_use]
    pub fn people(&self) -> &People {
        &self.people
    }

    /// `channel` is open: it (and the [`RECENT`] most recently opened) is
    /// subscribed to, so its messages arrive live, and its newest page
    /// loads (once: the window is kept while it stays recent). Call it
    /// whenever a channel shows; nothing is sent unless something changes.
    pub fn open_channel(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        if self.messages.opened(channel) && self.status.is_connected() {
            self.subscribe(self.now(cx));
        }
        self.pump(cx);
    }

    /// Loads the page above `channel`'s window (scrolling up); false if
    /// there is nothing older or a page is already on its way.
    pub fn load_older(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        let wanted = self.messages.want_older(channel);
        if wanted {
            self.pump(cx);
        }
        wanted
    }

    /// Loads the page below `channel`'s window, when it doesn't reach the
    /// newest (scrolling down after scrolling far up).
    pub fn load_newer(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        let wanted = self.messages.want_newer(channel);
        if wanted {
            self.pump(cx);
        }
        wanted
    }

    /// Back to `channel`'s newest messages: loads its newest page again
    /// when the window doesn't reach it (or its first page failed); false
    /// if it already does.
    pub fn jump_to_present(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> bool {
        let wanted = self.messages.want_present(channel);
        if wanted {
            self.pump(cx);
        }
        wanted
    }

    /// Sends `text` to `channel` of `workspace`: it shows at once among
    /// your messages on their way ([`Messages::outgoing`]); its local id.
    /// Or why not ([`Refusal`]), sending nothing: the body rule
    /// ([`messages::body`]) and posting rights (when the channel is known)
    /// are checked here first. What the server says comes later: the real
    /// message ([`SessionEvent::Sent`]), or failed, with why.
    ///
    /// # Errors
    /// The text breaks the body rule, the person can't post there, or
    /// nobody is signed in (the message would have no author).
    pub fn send_message(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<LocalId, Refusal> {
        let text = messages::body(text).map_err(|why| Refusal::Invalid(why.to_owned()))?;
        let known = self
            .channels
            .get(workspace)
            .and_then(|l| l.channel(channel));
        if known.is_some_and(|c| !c.can_post) {
            return Err(Refusal::Forbidden(messages::CANNOT_POST.to_owned()));
        }
        let author = self.me_id().ok_or(Refusal::NotSignedIn)?;
        let now = self.now(cx);
        let id = self.backend.send(
            Command::Messaging(MessagingCommand::SendMessage {
                channel,
                text: text.clone(),
            }),
            now,
        );
        self.pending.insert(id);
        let local = self
            .messages
            .asked_send(id, channel, text, author, wall_clock_ms());
        self.pump(cx);
        cx.notify();
        Ok(local)
    }

    /// Retry: your failed message `local` goes again, with the same
    /// idempotency key (a send that did reach the server comes back as
    /// that message, never twice); false if it isn't a failed one.
    pub fn retry_message(&mut self, local: LocalId, cx: &mut Context<Self>) -> bool {
        let Some((id, command)) = self.messages.retry(local) else {
            return false;
        };
        let now = self.now(cx);
        self.backend.resend(id, command, now);
        self.pending.insert(id);
        self.pump(cx);
        cx.notify();
        true
    }

    /// Deletes your failed message `local`, never sent; false if it isn't
    /// a failed one.
    pub fn discard_message(&mut self, local: LocalId, cx: &mut Context<Self>) -> bool {
        let done = self.messages.discard(local);
        if done {
            self.pump(cx);
            cx.notify();
        }
        done
    }

    /// The signed-in person's id: live, the account's (read once, by
    /// [`Session::sync_me`]), else the one the server welcomed; in sample
    /// mode, the mock's person (you are "ada" there).
    fn me_id(&self) -> Option<PersonId> {
        self.people
            .me()
            .map(|me| me.id)
            .or_else(|| self.server.as_ref().and_then(|s| s.principal_id))
            .or_else(|| (!self.live).then_some(kizuna_client_core::mock::ME_ID))
    }

    /// The people store's idea of who is signed in follows the account.
    /// The account's id enters here, from the sign-in (the identity API's
    /// text): one that isn't a UUID leaves nobody known, never an empty id.
    fn sync_me(&mut self, cx: &mut Context<Self>) {
        let me = self.account.as_ref().and_then(|a| {
            let id = PersonId::parse(&a.principal.id)
                .map_err(|e| log_warn(&format!("the signed-in person's id: {e}")))
                .ok()?;
            Some(Profile {
                id,
                username: a.principal.username.clone(),
                display_name: a.principal.display_name.clone(),
            })
        });
        if self.people.set_me(me) {
            cx.emit(SessionEvent::People);
        }
    }

    /// Sends `messaging.subscribe_channels` for the channels wanted, when
    /// there is someone to subscribe (live and signed in); the caller
    /// pumps.
    fn subscribe(&mut self, now: Moment) {
        let channels = self.messages.wanted();
        if !self.live || self.account.is_none() || channels.is_empty() {
            return;
        }
        let id = self.backend.send(
            Command::Messaging(MessagingCommand::SubscribeChannels { channels }),
            now,
        );
        self.pending.insert(id);
        self.messages.asked_subscribe(id);
    }

    /// After applying what arrived: tells views which channels have new
    /// messages (once per channel), and asks for the authors not known.
    fn settle_stores(&mut self, now: Moment, cx: &mut Context<Self>) {
        let pages = self.messages.take_pages();
        if self.live && self.account.is_some() {
            for (channel, page, anchor) in pages {
                let id = self.backend.send(
                    Command::Messaging(MessagingCommand::FetchHistory {
                        channel,
                        anchor,
                        limit: 0,
                    }),
                    now,
                );
                self.pending.insert(id);
                self.messages.asked_page(id, channel, page);
                self.messages.mark_changed(channel);
            }
        }
        for author in self.messages.take_authors() {
            self.people.want(author);
        }
        for (channel, added) in self.messages.take_changed() {
            cx.emit(SessionEvent::Messages { channel, added });
        }
        for (channel, local, id) in self.messages.take_sent() {
            cx.emit(SessionEvent::Sent { channel, local, id });
        }
        // Heard once however many failed together; going too fast says
        // "Slow down" itself.
        let failed = self.messages.take_failed();
        if failed.iter().any(|e| !e.is_rate_limited()) {
            self.announce(NOT_SENT, false, cx);
        }
        for channel in self.messages.take_heads() {
            cx.emit(SessionEvent::ChannelHead { channel });
        }
        for ids in self.people.take_batches() {
            let id = self.backend.send(
                Command::Identity(IdentityCommand::FetchProfiles { ids: ids.clone() }),
                now,
            );
            self.pending.insert(id);
            self.people.asked(id, ids);
        }
    }

    /// The person's workspaces on a live server, as it last said (empty
    /// and not loaded signed out, or in the simulation).
    #[must_use]
    pub fn workspaces(&self) -> &Workspaces {
        &self.workspaces
    }

    /// Each workspace's channels and categories, as the server last said:
    /// `channels().get(workspace)`, with `loaded`, `fetching` and `error`
    /// per workspace. Empty until [`Session::fetch_channels`] asks.
    #[must_use]
    pub fn channels(&self) -> &Channels {
        &self.channels
    }

    /// Asks the server for `workspace`'s channels and categories (opening
    /// it, or Retry). A fetch still on its way is superseded. The store
    /// has them when [`SessionEvent::Channels`] names the workspace; it is
    /// fetched again whenever a signed-in connection opens.
    pub fn fetch_channels(&mut self, workspace: WorkspaceId, cx: &mut Context<Self>) {
        self.ask_channels(workspace, self.now(cx));
        self.pump(cx);
    }

    /// Asks the server to make a text channel `name` in `workspace`
    /// (`category`: a category's id, `None` uncategorised; `topic` may be
    /// empty). Check `name` with [`channels::channel_name`] first. Its
    /// [`SessionEvent::Reply`] carries the id returned
    /// ([`ConversationReply::ChannelCreated`], or the server's refusal in
    /// words, such as [`channels::channel_taken`]); the store has the
    /// channel then.
    pub fn create_channel(
        &mut self,
        workspace: WorkspaceId,
        name: impl Into<String>,
        category: Option<CategoryId>,
        topic: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> CommandId {
        self.send(
            Command::Conversation(ConversationCommand::CreateChannel {
                workspace,
                name: name.into(),
                kind: ChannelKind::Text,
                category,
                private: false,
                topic: topic.into(),
            }),
            cx,
        )
    }

    /// Asks the server to make a category `name` in `workspace` (Admins;
    /// check `name` with [`channels::category_name`] first). Its
    /// [`SessionEvent::Reply`] is [`ConversationReply::CategoryCreated`] or the
    /// refusal; the store has it then.
    pub fn create_category(
        &mut self,
        workspace: WorkspaceId,
        name: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> CommandId {
        self.send(
            Command::Conversation(ConversationCommand::CreateCategory {
                workspace,
                name: name.into(),
            }),
            cx,
        )
    }

    /// Sends `conversation.fetch_channels` for `workspace`; the caller
    /// pumps.
    fn ask_channels(&mut self, workspace: WorkspaceId, now: Moment) {
        let id = self.backend.send(
            Command::Conversation(ConversationCommand::FetchChannels { workspace }),
            now,
        );
        self.pending.insert(id);
        self.channels.asked(workspace, id);
    }

    /// Asks the server for the person's workspaces again (Retry).
    pub fn refresh_workspaces(&mut self, cx: &mut Context<Self>) {
        if !self.workspaces.fetching() {
            self.fetch_workspaces(self.now(cx));
            self.pump(cx);
        }
    }

    /// Asks the server to make a workspace; its [`SessionEvent::Reply`]
    /// carries the id returned, and the list has it once made.
    pub fn create_workspace(
        &mut self,
        name: impl Into<String>,
        kind: WorkspaceKind,
        cx: &mut Context<Self>,
    ) -> CommandId {
        self.send(
            Command::Directory(DirectoryCommand::CreateWorkspace {
                name: name.into(),
                kind,
            }),
            cx,
        )
    }

    /// A new invite link to `workspace` (slice 4.2); its
    /// [`SessionEvent::Reply`] is [`DirectoryReply::Invite`]. Pick
    /// `expires_in_s` and `max_uses` from [`invites::EXPIRY_CHOICES`] and
    /// [`invites::MAX_USES_CHOICES`], starting from [`invite_defaults`].
    pub fn create_invite(
        &mut self,
        workspace: WorkspaceId,
        expires_in_s: u32,
        max_uses: u32,
        cx: &mut Context<Self>,
    ) -> CommandId {
        self.send(
            Command::Directory(DirectoryCommand::CreateInvite {
                workspace,
                expires_in_s,
                max_uses,
            }),
            cx,
        )
    }

    /// The invites of `workspace` that still work, newest first
    /// ([`DirectoryReply::Invites`]; managers only).
    pub fn fetch_invites(&mut self, workspace: WorkspaceId, cx: &mut Context<Self>) -> CommandId {
        self.send(
            Command::Directory(DirectoryCommand::FetchInvites { workspace }),
            cx,
        )
    }

    /// Stops invite `code` of `workspace` ([`DirectoryReply::Invite`],
    /// revoked).
    pub fn revoke_invite(
        &mut self,
        workspace: WorkspaceId,
        code: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> CommandId {
        self.send(
            Command::Directory(DirectoryCommand::RevokeInvite {
                workspace,
                code: code.into(),
            }),
            cx,
        )
    }

    /// Joins with invite `code` (a link or a code; signed in). Its
    /// [`SessionEvent::Reply`] is [`DirectoryReply::Joined`], and the list
    /// has the workspace then; in already answers the same way.
    pub fn accept_invite(&mut self, code: impl Into<String>, cx: &mut Context<Self>) -> CommandId {
        self.send(
            Command::Directory(DirectoryCommand::AcceptInvite { code: code.into() }),
            cx,
        )
    }

    /// What invite `input` (a link or a code) leads to, asked of the server
    /// without a session, off the UI thread. Not live (the simulation): an
    /// `Unavailable` failure; the mock screens have their own invites.
    pub fn preview_invite(
        &self,
        input: impl Into<String>,
        cx: &App,
    ) -> Task<Result<InvitePreview, PreviewFailure>> {
        let input = input.into();
        match self.base_url.clone().filter(|_| self.live) {
            Some(base) => cx.background_executor().spawn(async move {
                kizuna_client_host_native::invite_preview::preview_invite(&base, &input)
            }),
            None => Task::ready(Err(PreviewFailure {
                code: Some(InviteErrorCode::Unavailable),
                message: "Invites work with a server. Connect to one first.".to_owned(),
            })),
        }
    }

    /// The link people share for invite `code` on this server (live).
    #[must_use]
    pub fn invite_link(&self, code: &str) -> Option<String> {
        let base = self.base_url.as_deref().filter(|_| self.live)?;
        Some(invites::invite_link(base, code))
    }

    /// Sends `directory.fetch_my_workspaces` when there is someone to ask
    /// for (live and signed in); the caller pumps. A fetch still on its
    /// way is superseded (its answer is ignored).
    fn fetch_workspaces(&mut self, now: Moment) {
        if !self.live || self.account.is_none() {
            return;
        }
        let id = self
            .backend
            .send(Command::Directory(DirectoryCommand::FetchMyWorkspaces), now);
        self.pending.insert(id);
        self.workspaces.asked(id);
    }

    /// Forgets the workspaces and their channels (someone else, or
    /// nobody, is signed in).
    fn forget_workspaces(&mut self, cx: &mut Context<Self>) {
        if self.workspaces != Workspaces::default() {
            self.workspaces.clear();
            cx.emit(SessionEvent::Workspaces);
        }
        for workspace in self.channels.clear() {
            cx.emit(SessionEvent::Channels { workspace });
        }
        for channel in self.messages.clear() {
            cx.emit(SessionEvent::Messages {
                channel,
                added: Vec::new(),
            });
        }
        self.people.clear();
        cx.emit(SessionEvent::People);
    }

    /// Live on `base_url`: where the session is kept (`vault`), this
    /// device's state (`prefs`; the person's part is wiped when the
    /// session ends) and who is signed in. [`init_live`] wires the app's
    /// session with it; tests call it too, so that wiring is tested.
    fn attach_live(
        &mut self,
        base_url: String,
        vault: Arc<dyn Vault>,
        prefs: Option<Prefs>,
        account: Option<StoredSession>,
        cx: &mut Context<Self>,
    ) {
        self.live = true;
        self.base_url = Some(base_url);
        self.vault = Some(vault);
        self.prefs = prefs;
        self.account = account;
        self.sync_me(cx);
    }

    /// The session ended: what this device kept of the person goes (the
    /// keychain entry goes with the vault).
    fn forget_account_state(&self) {
        if let Some(prefs) = &self.prefs
            && let Err(err) = prefs.forget_account()
        {
            log_warn(&format!("wiping the account's local state: {err}"));
        }
    }

    /// Where people sign in to this server (live, once known).
    #[must_use]
    pub fn identity_host(&self) -> Option<&str> {
        self.identity_host.as_deref()
    }

    /// The server's address (live).
    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }

    /// Who is signed in (live; `None` signed out, or the simulation).
    #[must_use]
    pub fn account(&self) -> Option<&StoredSession> {
        self.account.as_ref()
    }

    /// This device's id at the server, from an earlier sign-in.
    #[must_use]
    pub fn device_id(&self) -> Option<String> {
        let (vault, base) = (self.vault.as_ref()?, self.base_url.as_deref()?);
        vault.device(base)
    }

    /// Signed in: keeps `account` in the keychain and reconnects as it.
    /// Err: it couldn't be kept (the app stays signed in until it quits).
    pub fn sign_in_as(
        &mut self,
        account: StoredSession,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let kept = match (&self.vault, &self.base_url) {
            (Some(vault), Some(base)) => {
                vault.set_device(base, &account.device_id);
                vault.save(base, &account)
            }
            _ => Ok(()),
        };
        self.backend.set_session(Some(account.token.clone()));
        self.account = Some(account);
        self.sync_me(cx);
        // Fetched again once the connection opens as this person.
        self.forget_workspaces(cx);
        self.pump(cx);
        cx.notify();
        kept
    }

    /// The person changed (their username confirmed): kept too.
    pub fn update_principal(
        &mut self,
        principal: kizuna_client_core::sign_in::Principal,
        cx: &mut Context<Self>,
    ) {
        if let Some(account) = &mut self.account {
            account.principal = principal;
            if let (Some(vault), Some(base)) = (&self.vault, &self.base_url) {
                let _ = vault.save(base, account);
            }
            self.sync_me(cx);
            cx.notify();
        }
    }

    /// Signs out here (forgets the session and this device's state for the
    /// person, and reconnects signed out) and ends it at the server in the
    /// background.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.forget_account_state();
        let Some(account) = self.account.take() else {
            return;
        };
        if let (Some(vault), Some(base)) = (&self.vault, &self.base_url) {
            let _ = vault.delete(base);
            let (base, token) = (base.clone(), account.token);
            cx.background_executor()
                .spawn(async move {
                    let _ = kizuna_client_host_native::sign_in::sign_out(&base, &token);
                })
                .detach();
        }
        self.backend.set_session(None);
        self.sync_me(cx);
        self.forget_workspaces(cx);
        self.pump(cx);
        cx.notify();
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
        let now = self.now(cx);
        self.backend.retry_now(now);
        self.pump(cx);
    }

    /// The connection now.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// What screens show for the connection now ([`screen_state`]):
    /// populated, or offline or reconnecting with a banner over what was
    /// saved.
    #[must_use]
    pub fn screen_state(&self) -> ScreenState {
        screen_state(self.status, self.was_down)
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
        let now = self.now(cx);
        let id = self.backend.send(command, now);
        self.pending.insert(id);
        self.pump(cx);
        id
    }

    /// Developer → Network: simulates `simulation` (false if the backend
    /// can't, a live one).
    pub fn simulate(&mut self, simulation: Simulation, cx: &mut Context<Self>) -> bool {
        let now = self.now(cx);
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
        let now = self.now(cx);
        for event in self.backend.poll(now) {
            self.apply(event, cx);
        }
        self.settle_stores(now, cx);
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
                self.messages.queued(*id);
            }
            Event::Reply(id, result) => {
                self.pending.remove(id);
                self.queued.remove(id);
                if let Err(BackendError::Api(e)) = result
                    && e.code == ErrorCode::RateLimited
                {
                    // No wait named: the next command may go at once.
                    self.slowed(e.retry_after.unwrap_or(Duration::from_millis(1)), cx);
                }
                if self.workspaces.replied(*id, result) {
                    cx.emit(SessionEvent::Workspaces);
                }
                if let Some(workspace) = self.channels.replied(*id, result) {
                    cx.emit(SessionEvent::Channels { workspace });
                }
                self.messages.replied(*id, result);
                if self.people.replied(*id, result) {
                    cx.emit(SessionEvent::People);
                }
            }
            Event::Welcome(info) => {
                self.server = Some(info.clone());
                // Every signed-in connection starts from the server's list.
                if info.principal_id.is_some() {
                    let now = self.now(cx);
                    self.fetch_workspaces(now);
                    let asked: Vec<WorkspaceId> = self.channels.workspaces().collect();
                    for workspace in asked {
                        self.ask_channels(workspace, now);
                    }
                    // Live again for what was open (catching up on what
                    // came meanwhile), and those not known are asked for
                    // again.
                    self.subscribe(now);
                    self.messages.reconnected();
                    self.people.forget_unknown();
                    let authors: Vec<PersonId> = self
                        .messages
                        .wanted()
                        .into_iter()
                        .flat_map(|c| self.messages.get(c))
                        .map(|m| m.author_id)
                        .collect();
                    for author in authors {
                        self.people.want(author);
                    }
                }
            }
            Event::Pushed(push) => {
                if self.workspaces.pushed(push) {
                    cx.emit(SessionEvent::Workspaces);
                }
                if let Some(workspace) = self.channels.pushed(push) {
                    cx.emit(SessionEvent::Channels { workspace });
                }
                self.messages.pushed(push);
            }
            Event::UpdateRequired { .. } => {}
            // Signed out here already (the old connection heard it late).
            Event::SignedOut(_) if self.live && self.account.is_none() => return,
            Event::SignedOut(_) => {
                // The connection already went on signed out.
                self.account = None;
                self.sync_me(cx);
                self.forget_workspaces(cx);
                if let (Some(vault), Some(base)) = (&self.vault, &self.base_url) {
                    let _ = vault.delete(base);
                }
                self.forget_account_state();
            }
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
            Event::SignedOut(reason) => SessionEvent::SignedOut(reason),
            Event::Pushed(push) => SessionEvent::Pushed(push),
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
            self.messages.connected();
        }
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
