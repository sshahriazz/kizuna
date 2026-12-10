//! What the app asks the server ([`Command`]) and what comes back
//! ([`Reply`]; failures are [`super::BackendError`]), split by the
//! server's context (C12): each context's commands and replies are one
//! enum pair in their own file (`identity`, `directory`, `conversation`,
//! `messaging`, `readstate`, `media`, `access`, `audit`, `compliance`),
//! so adding a command never edits a shared `match`. Their
//! wire mapping is the same context's file in `kizuna-client-protocol`.

mod access;
mod audit;
mod compliance;
mod conversation;
mod directory;
mod identity;
mod media;
mod messaging;
mod readstate;

pub use self::access::*;
pub use self::audit::*;
pub use self::compliance::*;
pub use self::conversation::*;
pub use self::directory::*;
pub use self::identity::*;
pub use self::media::*;
pub use self::messaging::*;
pub use self::readstate::*;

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
    /// Read state, the inbox and notification preferences (C23).
    ReadState(ReadStateCommand),
    /// Files, previews and pictures (C24).
    Media(MediaCommand),
    /// Roles, channel access, moderation, permissions, screening (C20).
    Access(AccessCommand),
    /// The audit log: security activity and a workspace's log (C25).
    Audit(AuditCommand),
    /// Data-subject requests: exports and deleting the account (C25).
    Compliance(ComplianceCommand),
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
    ReadState(ReadStateReply),
    Media(MediaReply),
    Access(AccessReply),
    Audit(AuditReply),
    Compliance(ComplianceReply),
}
