//! Intents: what the person (or the app) wants, handed to
//! [`crate::Engine::handle`]; and its [`Outcome`], the answer at once.
//!
//! The skeleton's set (C13) proves the shape on a few: opening a channel,
//! fetching a workspace's channels and the person's workspaces, sending a
//! command, retrying the connection, signing out. C14 brings the rest of
//! `Session`'s (`SendMessage`, `LoadOlder`, `SignIn`, …).

use kizuna_client_core::backend::{ChannelId, Command, CommandId, WorkspaceId};

/// Something the person or the app wants. Plain `Send` data: no closures,
/// no references into the stores, no GPUI types (ADR 038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// `channel` shows: it (and the [`kizuna_client_store::RECENT`] most
    /// recently opened) is subscribed to, and its newest page loads once.
    /// Send it whenever a channel shows: nothing goes unless something
    /// changes.
    OpenChannel { channel: ChannelId },
    /// Ask the server for `workspace`'s channels and categories (opening
    /// it, or Retry); a fetch still on its way is superseded.
    FetchChannels { workspace: WorkspaceId },
    /// Ask the server for the person's workspaces again (Retry); nothing
    /// while a fetch is on its way, or nobody is signed in to a server.
    RefreshWorkspaces,
    /// Send `command` as it is; its reply comes as
    /// [`crate::Notice::Replied`] with the [`Outcome::Sent`] id.
    Send { command: Command },
    /// Connect now instead of waiting for the next attempt (Retry; also
    /// after "Update required", to ask again).
    RetryNow,
    /// Sign out here: forget the session and what this device keeps of the
    /// person, end it at the server, and go on signed out.
    SignOut,
}

/// The answer to an intent, at once. What it changed comes from the next
/// [`crate::Engine::poll`] (topics, effects, notices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Done; the next poll says what changed.
    Done,
    /// Nothing to do: it was so already, or it can't be done now.
    Unchanged,
    /// Command `CommandId` went (or waits for the connection); its reply
    /// carries the id.
    Sent(CommandId),
}
