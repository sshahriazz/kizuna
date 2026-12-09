//! What a poll hands back ([`Update`]): the topics that changed, the
//! effects the host runs, the notices views may want, and when to poll
//! next.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, MessageId, Moment, Push, Reply,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::{LocalId, MessageKey};

use crate::Topic;

/// What changed since the last poll, and what the host does about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Update {
    /// The topics that changed, each once, in [`Topic`]'s order: notify the
    /// views that show them. Each one's revision has grown.
    pub topics: Vec<Topic>,
    /// What the host must do, in order.
    pub effects: Vec<Effect>,
    /// What happened once, in order, for views that wait on it.
    pub notices: Vec<Notice>,
    /// When to poll next if nothing else happens first (`None`: only when
    /// an intent arrives or the backend has news). The host keeps one
    /// timer and replaces it with each update's.
    pub next_wake: Option<Moment>,
}

/// Work for the host: I/O the engine can't do (it has no sockets, threads,
/// clocks or keychain). Plain `Send` data; the host runs each, off the UI
/// thread where it blocks, and nothing it returns comes back here unless
/// an intent brings it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Screen readers hear `text` now (a live region); `urgent` interrupts
    /// what is being read (errors).
    Announce { text: String, urgent: bool },
    /// Forget the session kept for this server (the vault's entry).
    ForgetSession,
    /// Wipe what this device keeps of the person (the host's
    /// `Prefs::account`: rail order, caches).
    ForgetAccountState,
    /// End `account`'s sign-in at the server (HTTP, in the background; a
    /// failure is ignored: it is forgotten here either way). Its `Debug`
    /// hides the token.
    EndSession { account: StoredSession },
    /// Something for the host's log, never shown (data that didn't fit).
    Warn(String),
}

/// Something that happened once, which a view may wait for (a dialog for
/// its reply). State is never only here: what a notice changes is in a
/// topic too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The server answered command `CommandId` (every command, the
    /// engine's own included: match by the id you were given).
    Replied(CommandId, Result<Reply, BackendError>),
    /// Messages arrived live in `channel`, by what they are known by, in
    /// the order they came (a page is no notice: only [`Topic::Messages`]).
    Arrived {
        channel: ChannelId,
        added: Vec<MessageKey>,
    },
    /// Your message `local` in `channel` reached the server: it is message
    /// `id` now (after the [`Topic::Messages`] change that shows it).
    Sent {
        channel: ChannelId,
        local: LocalId,
        id: MessageId,
    },
    /// The server pushed something no store keeps (another session of the
    /// person opened or ended): the sessions screen asks again.
    Pushed(Push),
}
