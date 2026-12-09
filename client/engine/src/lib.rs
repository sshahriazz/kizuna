//! The client engine (ADR 038; plan steps C1.2 and C2.1): what to fetch
//! when, and what changed, as plain Rust.
//!
//! **The loop.** The host (the GPUI binding today, Flutter later) hands
//! the [`Engine`] [`Intent`]s ([`Engine::handle`], answered at once with an
//! [`Outcome`]) and polls it ([`Engine::poll`]) after intents, when the
//! backend has news, and at the [`Update::next_wake`] it was given. Each
//! poll returns an [`Update`]:
//!
//! - **topics** that changed ([`Topic`]), each with a [`Revision`] that
//!   only grows ([`Engine::revision`]): a view redraws only for the topics
//!   it shows. Every change marks exactly the topics whose state changed,
//!   and no others.
//! - **effects** ([`Effect`]): I/O for the host (announcements, forgetting
//!   the kept session, ending it at the server).
//! - **notices** ([`Notice`]): what happened once (replies, messages that
//!   arrived live, sends that landed).
//!
//! **Sans-IO.** No sockets, threads, clock reads or GPUI: time comes in as
//! the `now` of [`Engine::handle`] and [`Engine::poll`] (a [`Moment`] on the
//! host's monotonic clock), so tests drive it with a fake clock and no
//! window. It owns the stores (`kizuna-client-store`) and drives a
//! [`Backend`] (the trait stays in `kizuna-client-core`): the simulation,
//! or the live connection whose socket the host runs.
//!
//! **Today (C13)** this is the skeleton: its types and a few intents end to
//! end (opening a channel, fetching channels and workspaces, a command,
//! Retry, signing out) and every backend event applied. `kizuna-session`
//! still drives the app; C14 moves the rest of its logic here (optimistic
//! sends, history paging, sign-in) and C16 makes it the thin binding.
//!
//! The parts: [`Topic`] and [`Revision`] (`topic`), [`Intent`] and
//! [`Outcome`] (`intent`), [`Update`], [`Effect`] and [`Notice`]
//! (`output`), the intents handled (`intents`), backend events applied
//! (`events`), what the stores want sent after each poll (`settle`), and
//! the commands the engine builds (`requests`, the one place naming them).

mod events;
mod intent;
mod intents;
mod output;
mod requests;
mod settle;
mod topic;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, Command, CommandId, Moment, ServerInfo, SignedOutReason, Status,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::{Channels, Messages, People, Workspaces};

pub use intent::{Intent, Outcome};
pub use output::{Effect, Notice, Update};
pub use topic::{Revision, Topic};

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
    update_required: Option<UpdateRequired>,
    /// Sent and not yet answered.
    pending: BTreeSet<CommandId>,
    /// Of those, waiting in the outbox.
    queued: BTreeSet<CommandId>,
    /// Refused for going too fast: nothing more until then.
    slow_until: Option<Moment>,
    /// Who is signed in (live).
    account: Option<StoredSession>,
    /// Why the server last ended the sign-in (until someone signs in).
    signed_out: Option<SignedOutReason>,
    workspaces: Workspaces,
    channels: Channels,
    messages: Messages,
    people: People,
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
            update_required: None,
            pending: BTreeSet::new(),
            queued: BTreeSet::new(),
            slow_until: None,
            account,
            signed_out: None,
            workspaces: Workspaces::default(),
            channels: Channels::default(),
            messages: Messages::default(),
            people: People::default(),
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
            Intent::FetchChannels { workspace } => self.fetch_channels(workspace, now),
            Intent::RefreshWorkspaces => self.refresh_workspaces(now),
            Intent::Send { command } => Outcome::Sent(self.send(command, now)),
            Intent::RetryNow => {
                self.backend.retry_now(now);
                Outcome::Done
            }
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
        self.settle(now);
        Update {
            topics: self.topics.take(),
            effects: std::mem::take(&mut self.effects),
            notices: std::mem::take(&mut self.notices),
            next_wake: self.next_wake(),
        }
    }

    /// When to poll next if nothing else happens first: the backend's next
    /// event, or the end of "Slow down".
    #[must_use]
    pub fn next_wake(&self) -> Option<Moment> {
        match (self.backend.next_wake(), self.slow_until) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// `topic`'s revision now ([`Revision::ZERO`] if it never changed).
    #[must_use]
    pub fn revision(&self, topic: Topic) -> Revision {
        self.topics.revision(topic)
    }

    /// The connection now ([`Topic::Connection`]).
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// The connection dropped (or the network went) since it was last up:
    /// screens show a banner over what was saved ([`Topic::Connection`]).
    #[must_use]
    pub fn was_down(&self) -> bool {
        self.was_down
    }

    /// Who the server said it is when the connection last opened
    /// ([`Topic::Connection`]).
    #[must_use]
    pub fn server(&self) -> Option<&ServerInfo> {
        self.server.as_ref()
    }

    /// The server won't accept this build ([`Topic::Connection`]).
    #[must_use]
    pub fn update_required(&self) -> Option<&UpdateRequired> {
        self.update_required.as_ref()
    }

    /// How long until commands may go again after one was refused for
    /// going too fast (`None`: they may now; [`Topic::SlowDown`]).
    #[must_use]
    pub fn slow_down(&self, now: Moment) -> Option<Duration> {
        self.slow_until
            .map(|until| until - now)
            .filter(|left| !left.is_zero())
    }

    /// Commands waiting for the connection ([`Topic::Outbox`]).
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.queued.len()
    }

    /// Commands sent and not yet answered, those waiting included
    /// ([`Topic::Outbox`]).
    #[must_use]
    pub fn unanswered(&self) -> usize {
        self.pending.len()
    }

    /// Talking to a real server (else the simulation).
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Who is signed in (live; [`Topic::Account`]).
    #[must_use]
    pub fn account(&self) -> Option<&StoredSession> {
        self.account.as_ref()
    }

    /// Why the server ended the last sign-in, until someone signs in
    /// again ([`Topic::Account`]): the app asks to sign in.
    #[must_use]
    pub fn signed_out(&self) -> Option<SignedOutReason> {
        self.signed_out
    }

    /// The person's workspaces ([`Topic::Workspaces`]).
    #[must_use]
    pub fn workspaces(&self) -> &Workspaces {
        &self.workspaces
    }

    /// Each fetched workspace's channels ([`Topic::Channels`]).
    #[must_use]
    pub fn channels(&self) -> &Channels {
        &self.channels
    }

    /// Messages per channel, subscriptions and heads ([`Topic::Messages`],
    /// [`Topic::Subscriptions`], [`Topic::Head`]).
    #[must_use]
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// Who people are ([`Topic::People`]).
    #[must_use]
    pub fn people(&self) -> &People {
        &self.people
    }

    /// Live and signed in: there is someone to fetch for.
    fn signed_in_live(&self) -> bool {
        self.live && self.account.is_some()
    }

    /// Sends `command` and counts it as unanswered ([`Topic::Outbox`]).
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let id = self.backend.send(command, now);
        if self.pending.insert(id) {
            self.topics.mark(Topic::Outbox);
        }
        id
    }

    /// Screen readers hear `text`.
    fn announce(&mut self, text: impl Into<String>, urgent: bool) {
        self.effects.push(Effect::Announce {
            text: text.into(),
            urgent,
        });
    }
}
