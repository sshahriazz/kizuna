//! What the app asks the server ([`Command`]) and what comes back
//! ([`Reply`]; failures are [`super::BackendError`]), split by the
//! server's context (C12): each context's commands and replies are one
//! enum pair in their own file (`identity`, `directory`, `conversation`,
//! `messaging`), so adding a command never edits a shared `match`. Their
//! wire mapping is the same context's file in `kizuna-client-protocol`.

mod conversation;
mod directory;
mod identity;
mod messaging;

pub use self::conversation::*;
pub use self::directory::*;
pub use self::identity::*;
pub use self::messaging::*;

/// What the app asks the server to do, by context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Measure the round trip (the gateway's own, `gateway.ping`).
    Ping,
    /// Sessions and profiles.
    Identity(IdentityCommand),
    /// Workspaces and invites.
    Directory(DirectoryCommand),
    /// Channels and categories.
    Conversation(ConversationCommand),
    /// Messages: subscribing, sending, history.
    Messaging(MessagingCommand),
}

/// The server's answer to a command that worked, by context: a
/// [`Command`]'s reply is in the same context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// [`Command::Ping`]'s.
    Pong,
    Identity(IdentityReply),
    Directory(DirectoryReply),
    Conversation(ConversationReply),
    Messaging(MessagingReply),
}
