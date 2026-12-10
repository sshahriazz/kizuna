//! The client engine (ADR 038; plan steps C1.2 and C2.1): what to fetch
//! when, what to send, and what changed, as plain Rust. It owns the
//! client's logic; the GPUI binding (`kizuna-session`) and, later,
//! Flutter's only drive it and run its effects.
//!
//! **The loop.** The host hands the [`Engine`] [`Intent`]s
//! ([`Engine::handle`], answered at once with an [`Outcome`]) and polls it
//! ([`Engine::poll`]) after intents, when the backend has news
//! ([`Engine::news`]), and at the [`Update::next_wake`] it was given. Each
//! poll returns an [`Update`]:
//!
//! - **topics** that changed ([`Topic`]), each with a [`Revision`] that
//!   only grows ([`Engine::revision`]): a view redraws only for the topics
//!   it shows. Every change marks exactly the topics whose state changed,
//!   and no others.
//! - **effects** ([`Effect`]): I/O for the host (announcements, keeping or
//!   forgetting the session, ending it at the server). The host supplies
//!   what the engine never holds: the server's address, the vault, this
//!   device's state folder and the identity host.
//! - **notices** ([`Notice`]): what happened once (replies, messages that
//!   arrived live, sends that landed, a connection welcomed).
//!
//! **Sans-IO.** No sockets, threads, clock reads, randomness or GPUI: time
//! comes in as the `now` of [`Engine::handle`] and [`Engine::poll`] (a
//! [`Moment`] on the host's monotonic clock), wall time and random bytes
//! come in with the intents that need them, so tests drive it with a fake
//! clock and no window. It owns the stores (`kizuna-client-store`) and
//! drives a [`Backend`] (the trait stays in `kizuna-client-core`): the
//! simulation, or the live connection whose socket the host runs.
//!
//! **What it does** (C14 moved it here from `kizuna-session`):
//!
//! - the connection: its status, what screen readers hear when it drops
//!   and comes back, the outbox, "Slow down" after going too fast, an old
//!   build, Developer → Network (`events`); the computer sleeping and
//!   waking and a new network (`lifecycle`, C5.2);
//! - a connection the server resumed gets what it missed replayed and
//!   fetches nothing (`resume` says when it catches up anyway); any other
//!   signed-in one fetches the server's lists again (workspaces, channels,
//!   subscriptions, preferences) and catches up on history. Sample mode
//!   has no account: its sessions and preferences screens show defaults;
//! - messages: subscribing to the open and recent channels, history pages,
//!   optimistic sends with Retry and Discard (`messages`);
//! - the one retry policy (C17, [`retry`]): by the server's error code,
//!   whether a failed command goes again by itself, after what wait, and
//!   how the failure shows; each command's kind (`kinds`); applied to
//!   every command (`retrying`, `releasing`);
//! - workspaces and channels (`intents`); making them, and invites (one
//!   command each, answered by its reply); the person's sessions and
//!   preferences (`settings`);
//! - identity (`identity`): the person's profile, status, layout and
//!   presence, whose presence shows, finding people; the directory
//!   (`directory`): changing, ordering and leaving workspaces, members,
//!   personal invites and Discover (C19); conversation (`conversation`):
//!   a channel's settings, joining and details, search, DMs and groups,
//!   threads and forums (C21); messaging (`messaging`): replies, thread
//!   copies and forum posts, edits, deletes, reactions and pins, saved
//!   and scheduled messages, held messages, typing, drafts, a
//!   workspace's numbers, message search and resync (C22);
//! - read state (`readstate`, C23): marks shown at once and sent together,
//!   unread and mentions, the "New messages" divider, the inbox, alerts
//!   and the notification preferences;
//! - access (`access`, C20): roles and grants, the roles members hold,
//!   channels' lists and mutes, bans, timeouts, automod, what the person
//!   may do and why not (fetched again when the server says it changed),
//!   rules screening, and the member list's groups;
//! - the audit log and data requests (`compliance`, C25);
//! - signing in and out, and the server ending a sign-in (`account`);
//!   PKCE's secrets and the nonce check for the host's browser flow
//!   ([`sign_in`]);
//! - what the app keeps between runs (C5.3): the [`local_store`] port,
//!   which the host implements (the desktop's SQLCipher database) and the
//!   kept outbox (O4) and the snapshots opened from (O5) use;
//!   [`local_store::MemoryStore`] for tests and the simulation.
//!
//! The parts: [`Topic`] and [`Revision`] (`topic`), [`Intent`] and
//! [`Outcome`] (`intent`), [`Update`], [`Effect`] and [`Notice`]
//! (`output`), what views read (`reads`), backend events applied
//! (`events`), what the stores want sent after each poll (`settle`), and
//! the commands the engine builds (`requests`, the one place naming them;
//! `kinds` says how each may go again).
//!
//! **Tests** (`tests/engine`, C15): plain Rust on a fake clock, no window.
//! A scripted backend shows exactly what each intent and event marks; the
//! simulation (`MockBackend`) runs what views do end to end, driven only
//! by the wakes the engine hands back.

mod access;
mod account;
mod compliance;
mod conversation;
mod directory;
mod events;
mod identity;
mod intent;
mod intents;
mod kinds;
mod lifecycle;
pub mod local_store;
mod media;
mod messages;
mod messaging;
mod output;
mod reads;
mod readstate;
mod releasing;
mod requests;
mod resume;
pub mod retry;
mod retrying;
mod settings;
mod settle;
pub mod sign_in;
mod topic;

use std::collections::BTreeSet;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, Command, CommandId, Moment, Network, SendOptions, ServerInfo, SignedOutReason, Status,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::{Access, Notifications, ReadStates};
use kizuna_client_store::{
    Channels, DeviceSessions, Dms, Drafts, Forums, HeldMessages, Invitations, Layout, Messages,
    People, Pins, Presences, Saved, Scheduled, Settings, Threads, TypingNow, Workspaces,
};

pub use access::AccessIntent;
pub use compliance::ComplianceIntent;
pub use conversation::ConversationIntent;
pub use directory::DirectoryIntent;
pub use identity::IdentityIntent;
pub use intent::{Intent, Outcome};
pub use media::{MadePreview, MediaIntent};
pub use messaging::MessagingIntent;
pub use output::{Effect, Notice, Update};
pub use readstate::ReadStateIntent;
pub use resume::{GAP_GRACE, SyncKind};
pub use topic::{Revision, Topic};

use retrying::Retrying;
use topic::Topics;

/// Which server the engine talks to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The simulation (`MockBackend`): nobody signs in; you are the mock's
    /// person.
    Sample,
    /// A real server; `account` is who is signed in (restored from the
    /// vault before the connection opened), if anyone.
    Live { account: Option<StoredSession> },
}

/// The server won't accept this build: it stops connecting until
/// [`Intent::RetryNow`] (the app shows its update screen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateRequired {
    pub min_client_version: String,
    pub release_url: String,
}

/// The client's state and orchestration: the backend, the stores, who is
/// signed in, and the topics that changed. One per app, on one thread.
pub struct Engine {
    backend: Box<dyn Backend>,
    /// A real server, not the simulation.
    live: bool,
    status: Status,
    /// The connection dropped (or the network went) since it was last up:
    /// coming back is news.
    was_down: bool,
    /// Who the server said it is when the connection last opened.
    server: Option<ServerInfo>,
    /// How it last caught up, and gaps waiting (O1).
    sync: resume::Syncing,
    update_required: Option<UpdateRequired>,
    /// The network Developer → Network last picked.
    network: Network,
    /// Sent and not yet answered.
    pending: BTreeSet<CommandId>,
    /// Of those, waiting in the outbox.
    queued: BTreeSet<CommandId>,
    /// Refused for going too fast: nothing more until then.
    slow_until: Option<Moment>,
    /// The app sleeps ([`Intent::Lifecycle`]): nothing is timed.
    suspended: bool,
    /// Every command on its way, kept to go again by the retry policy.
    retrying: Retrying,
    /// Who is signed in (live).
    account: Option<StoredSession>,
    /// Why the server last ended the sign-in (until someone signs in).
    signed_out: Option<SignedOutReason>,
    workspaces: Workspaces,
    channels: Channels,
    messages: Messages,
    people: People,
    sessions: DeviceSessions,
    settings: Settings,
    layout: Layout,
    presences: Presences,
    invitations: Invitations,
    dms: Dms,
    threads: Threads,
    forums: Forums,
    pins: Pins,
    saved: Saved,
    scheduled: Scheduled,
    drafts: Drafts,
    held_messages: HeldMessages,
    typing: TypingNow,
    /// Read state, the inbox and the notification preferences (C23).
    read_states: ReadStates,
    notifications: Notifications,
    /// Uploads, download links and channels' files (C24).
    media: media::Media,
    /// Roles, permissions, moderation and screening (C20).
    access: Access,
    /// The audit log and data requests (C25).
    compliance: compliance::Compliance,
    topics: Topics,
    /// For the next poll's [`Update`].
    effects: Vec<Effect>,
    notices: Vec<Notice>,
}

impl Engine {
    /// An engine on `backend` (its connection as it is now), talking to
    /// `mode`'s server. Every topic starts at [`Revision::ZERO`]: views draw
    /// what they read now.
    #[must_use]
    pub fn new(backend: Box<dyn Backend>, mode: Mode) -> Self {
        let (live, account) = match mode {
            Mode::Sample => (false, None),
            Mode::Live { account } => (true, account),
        };
        let mut engine = Self {
            status: backend.status(),
            backend,
            live,
            was_down: false,
            server: None,
            sync: resume::Syncing::default(),
            update_required: None,
            network: Network::Normal,
            pending: BTreeSet::new(),
            queued: BTreeSet::new(),
            slow_until: None,
            suspended: false,
            retrying: Retrying::default(),
            account,
            signed_out: None,
            workspaces: Workspaces::default(),
            channels: Channels::default(),
            messages: Messages::default(),
            people: People::default(),
            sessions: DeviceSessions::default(),
            settings: Settings::default(),
            layout: Layout::default(),
            presences: Presences::default(),
            invitations: Invitations::default(),
            dms: Dms::default(),
            threads: Threads::default(),
            forums: Forums::default(),
            pins: Pins::default(),
            saved: Saved::default(),
            scheduled: Scheduled::default(),
            drafts: Drafts::default(),
            held_messages: HeldMessages::default(),
            typing: TypingNow::default(),
            read_states: ReadStates::default(),
            notifications: Notifications::default(),
            media: media::Media::default(),
            access: Access::default(),
            compliance: compliance::Compliance::default(),
            topics: Topics::default(),
            effects: Vec::new(),
            notices: Vec::new(),
        };
        engine.sync_me();
        // Where everything starts, not a change.
        engine.topics = Topics::default();
        engine
    }

    /// Does what `intent` asks, now; the answer at once. What it changed
    /// (topics, effects) comes with the next [`Engine::poll`]: call it
    /// after a batch of intents.
    pub fn handle(&mut self, intent: Intent, now: Moment) -> Outcome {
        match intent {
            Intent::OpenChannel { channel } => self.open_channel(channel, now),
            Intent::LoadOlder { channel } => done(self.messages.want_older(channel)),
            Intent::LoadNewer { channel } => done(self.messages.want_newer(channel)),
            Intent::JumpToPresent { channel } => done(self.messages.want_present(channel)),
            Intent::SendMessage {
                workspace,
                channel,
                text,
                written_at_ms,
            } => self.send_message(
                workspace,
                channel,
                &text,
                SendOptions::default(),
                written_at_ms,
                now,
            ),
            Intent::RetryMessage { local } => self.retry_message(local, now),
            Intent::DiscardMessage { local } => done(self.messages.discard(local)),
            Intent::FetchChannels { workspace } => self.fetch_channels(workspace, now),
            Intent::RefreshWorkspaces => self.refresh_workspaces(now),
            Intent::CreateChannel {
                workspace,
                name,
                category,
                topic,
                private,
                members,
            } => self.ask(
                requests::create_channel(workspace, name, category, topic, private, members),
                now,
            ),
            Intent::CreateCategory { workspace, name } => {
                self.ask(requests::create_category(workspace, name), now)
            }
            Intent::CreateWorkspace { name, kind } => {
                self.ask(requests::create_workspace(name, kind), now)
            }
            Intent::CreateInvite {
                workspace,
                expires_in_s,
                max_uses,
            } => self.ask(
                requests::create_invite(workspace, expires_in_s, max_uses),
                now,
            ),
            Intent::FetchInvites { workspace } => self.ask(requests::invites(workspace), now),
            Intent::RevokeInvite { workspace, code } => {
                self.ask(requests::revoke_invite(workspace, code), now)
            }
            Intent::AcceptInvite { code } => self.ask(requests::accept_invite(code), now),
            Intent::FetchSessions => self
                .fetch_sessions(now)
                .map_or(Outcome::Unchanged, Outcome::Sent),
            Intent::RevokeSessions { target } => self.revoke_sessions(target, now),
            Intent::UpdatePreferences { patch } => self.update_preferences(patch, now),
            Intent::Identity(intent) => self.identity(intent, now),
            Intent::Directory(intent) => self.directory(intent, now),
            Intent::Conversation(intent) => self.conversation(intent, now),
            Intent::Messaging(intent) => self.messaging(intent, now),
            Intent::ReadState(intent) => self.readstate(intent, now),
            Intent::Media(intent) => self.media(intent, now),
            Intent::Access(intent) => self.access_intent(intent, now),
            Intent::Compliance(intent) => self.compliance(intent, now),
            Intent::RetryNow => {
                self.suspended = false;
                self.backend.retry_now(now);
                Outcome::Done
            }
            Intent::Lifecycle(change) => self.lifecycle(change, now),
            Intent::Simulate { simulation } => self.simulate(simulation, now),
            Intent::SignedIn { account } => self.signed_in(account),
            Intent::PrincipalChanged { principal } => self.principal_changed(principal),
            Intent::SignOut => self.sign_out(),
        }
    }

    /// Applies what the backend has up to `now`, sends what the stores
    /// want next, and hands back everything that changed since the last
    /// poll (intents' changes included).
    pub fn poll(&mut self, now: Moment) -> Update {
        for event in self.backend.poll(now) {
            self.apply(event, now);
        }
        self.slow_down_ends(now);
        self.messages.slow_modes_end(now);
        self.typing_ends(now);
        self.release(now);
        self.uploads_due(now);
        self.settle(now);
        self.fill_gaps(now);
        Update {
            topics: self.topics.take(),
            effects: std::mem::take(&mut self.effects),
            notices: std::mem::take(&mut self.notices),
            next_wake: self.next_wake(),
        }
    }

    /// When to poll next if nothing else happens first: the backend's next
    /// event, the end of "Slow down", a failed command going again
    /// ([`retry`]), a send waiting for its channel's slow mode,
    /// someone's typing signal ending, the read marks waiting to go, an
    /// upload going again, or a gap's grace ending. `None` while the app
    /// sleeps ([`Intent::Lifecycle`]): waking polls.
    #[must_use]
    pub fn next_wake(&self) -> Option<Moment> {
        if self.suspended {
            return None;
        }
        [
            self.backend.next_wake(),
            self.slow_until,
            self.next_release(),
            self.typing.next_expiry(),
            self.read_states.due(),
            self.media.next_wake(),
            self.next_gap_check(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Notified whenever the backend has news no wake foretold (a live
    /// connection's frames): poll then. `None` for a backend that only
    /// changes when polled.
    #[must_use]
    pub fn news(&self) -> Option<std::sync::Arc<kizuna_client_core::backend::Notify>> {
        self.backend.news()
    }

    /// `topic`'s revision now ([`Revision::ZERO`] if it never changed).
    #[must_use]
    pub fn revision(&self, topic: Topic) -> Revision {
        self.topics.revision(topic)
    }

    /// Live and signed in: there is someone to fetch for.
    fn signed_in_live(&self) -> bool {
        self.live && self.account.is_some()
    }

    /// Sends `command` and counts it as unanswered ([`Topic::Outbox`]);
    /// kept until answered, to go again if the retry policy says so.
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let id = self.backend.send(command.clone(), now);
        self.retrying.sent(id, command);
        self.unanswered_now(id);
        id
    }

    /// Sends `command` for an intent whose answer is the reply itself
    /// (made, invited, joined): it always goes, or waits for the
    /// connection.
    fn ask(&mut self, command: Command, now: Moment) -> Outcome {
        Outcome::Sent(self.send(command, now))
    }

    /// Command `id` went (or went again): unanswered until its reply.
    fn unanswered_now(&mut self, id: CommandId) {
        if self.pending.insert(id) {
            self.topics.mark(Topic::Outbox);
        }
    }

    /// Developer → Network ([`Intent::Simulate`]).
    fn simulate(
        &mut self,
        simulation: kizuna_client_core::backend::Simulation,
        now: Moment,
    ) -> Outcome {
        if !self.backend.simulate(simulation, now) {
            return Outcome::Unchanged;
        }
        if let kizuna_client_core::backend::Simulation::Network(network) = simulation
            && network != self.network
        {
            self.network = network;
            self.topics.mark(Topic::Connection);
        }
        Outcome::Done
    }

    /// Screen readers hear `text`.
    fn announce(&mut self, text: impl Into<String>, urgent: bool) {
        self.effects.push(Effect::Announce {
            text: text.into(),
            urgent,
        });
    }
}

/// [`Outcome::Done`] if `changed`, else [`Outcome::Unchanged`].
fn done(changed: bool) -> Outcome {
    if changed {
        Outcome::Done
    } else {
        Outcome::Unchanged
    }
}

/// Whole seconds in `left`, rounded up (what a "Slow down" countdown
/// shows).
#[must_use]
pub fn seconds(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}
