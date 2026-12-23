//! What a poll hands back ([`Update`]): the topics that changed, the
//! effects the host runs, the notices views may want, and when to poll
//! next.

use kizuna_client_core::backend::Alert;
use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, MessageId, Moment, Reply, ServerInfo, SignedOutReason,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::{LocalId, MessageKey};

use crate::{Topic, UpdateRequired};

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
///
/// The host supplies what the engine never holds: the server's address
/// (`base_url`), the vault the session is kept in, this device's state
/// folder, and where people sign in (the identity host).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Screen readers hear `text` now (a live region); `urgent` interrupts
    /// what is being read (errors). `connection`: it says how the
    /// connection is (gone, back, "Slow down"), which a host whose status
    /// line already says so need not say again.
    Announce {
        text: String,
        urgent: bool,
        connection: bool,
    },
    /// Keep `account` as the session for this server (the vault's entry,
    /// and the device id beside it, kept past signing out). Its `Debug`
    /// hides the token.
    KeepSession { account: StoredSession },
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
    /// Stream upload `upload`'s bytes from `source` (C24): exactly
    /// `size_bytes` of them to `ticket.path` on the server's address, with
    /// `Authorization: Bearer` its token, never all in memory; then say how
    /// far it got and how it ended (`MediaIntent::UploadProgress`,
    /// `UploadFinished`). Its `Debug` hides the token.
    Upload {
        upload: kizuna_client_store::UploadId,
        source: String,
        ticket: kizuna_client_core::backend::media::UploadTicket,
        size_bytes: u64,
    },
    /// Delete the file at `source`: the host made it for an upload (a
    /// pasted picture, a preview: `MediaIntent::AttachFile`) that is over
    /// now, sent or removed.
    DiscardFile { source: String },
    /// Stop streaming upload `upload` (removed, or signed out): how it
    /// ends is no longer wanted.
    StopUpload {
        upload: kizuna_client_store::UploadId,
    },
    /// Download `file` (C24) to this device's Downloads folder as
    /// `filename` (or a name like it not taken there): `GET` `path` (its
    /// download link, with the token) on the server's address, streamed,
    /// at most `size_bytes`, never all in memory, saying how far it got
    /// and how it ended (`MediaIntent::SaveProgress`, `SaveFinished`). Its
    /// `Debug` hides the link.
    SaveFile {
        file: kizuna_client_core::backend::AttachmentId,
        path: LinkPath,
        filename: String,
        size_bytes: u64,
    },
    /// Stop downloading `file` (signed out): how it ends is no longer
    /// wanted.
    StopSave {
        file: kizuna_client_core::backend::AttachmentId,
    },
    /// Download ready export `request` (C25) into `into` (the file the
    /// person chose): `GET` its path on the server's address with
    /// `Authorization: Bearer` the session's token, streamed, at most
    /// `size_bytes`, never all in memory; then say how it ended
    /// (`ComplianceIntent::ExportDownloaded`).
    DownloadExport {
        request: kizuna_client_core::backend::DataRequestId,
        into: String,
        size_bytes: u64,
    },
    /// Stop downloading export `request` (signed out): how it ends is no
    /// longer wanted.
    StopExport {
        request: kizuna_client_core::backend::DataRequestId,
    },
}

/// Something that happened once, which a view may wait for (a dialog for
/// its reply). State is never only here: what a notice changes is in a
/// topic too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The server answered command `CommandId` (every command, the
    /// engine's own included: match by the id you were given). Once per
    /// command: a failure the retry policy sends again ([`crate::retry`])
    /// is answered only when it lands or the last retry fails.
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
    /// A connection opened: who the server is (also
    /// [`crate::Engine::server`], [`Topic::Connection`]).
    Welcomed(ServerInfo),
    /// The server won't accept this build: show the update screen (also
    /// [`crate::Engine::update_required`]).
    UpdateRequired(UpdateRequired),
    /// The server ended the sign-in: the session and what this device kept
    /// of the person are forgotten; sign in again (also
    /// [`crate::Engine::signed_out`], [`Topic::Account`]).
    SignedOut(SignedOutReason),
    /// The server says this device may post an OS notification
    /// (`readstate.alert`): post it if [`crate::Engine::should_notify`]
    /// agrees. What it is about is in [`Topic::Inbox`] and
    /// [`Topic::ReadStates`] too.
    Alerted(Box<Alert>),
}

/// A download link's path, with its token (secret): its `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct LinkPath(pub String);

impl std::fmt::Debug for LinkPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkPath(..)")
    }
}
