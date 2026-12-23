//! Intents: what the person (or the app) wants, handed to
//! [`crate::Engine::handle`]; and its [`Outcome`], the answer at once.

use kizuna_client_core::backend::{
    CategoryId, ChannelId, ChannelKind, CommandId, Lifecycle, PersonId, PreferencesPatch, Refusal,
    RevokeTarget, Simulation, WorkspaceId, WorkspaceKind,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::LocalId;

use crate::{
    ConversationIntent, DirectoryIntent, IdentityIntent, MessagingIntent, ReadStateIntent,
};

/// Something the person or the app wants. Plain `Send` data: no closures,
/// no references into the stores, no GPUI types (ADR 038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    // ── Messages ────────────────────────────────────────────────────────
    /// `channel` shows: it (and the [`kizuna_client_store::RECENT`] most
    /// recently opened) is subscribed to, and its newest page loads once.
    /// Send it whenever a channel shows: nothing goes unless something
    /// changes.
    OpenChannel { channel: ChannelId },
    /// The page above `channel`'s window (scrolling up); unchanged if there
    /// is nothing older or a page is on its way.
    LoadOlder { channel: ChannelId },
    /// The page below `channel`'s window, when it doesn't reach the newest
    /// (scrolling down after scrolling far up).
    LoadNewer { channel: ChannelId },
    /// Back to `channel`'s newest messages: its newest page again when the
    /// window doesn't reach it (or its first page failed).
    JumpToPresent { channel: ChannelId },
    /// To `message` of `channel` (opened; a search result, S15): the page
    /// around it loads in place of the window (`messaging.fetch_history`
    /// around its id), unless the window has it already
    /// ([`Outcome::Unchanged`]: the list shows it where it is). Jumping to
    /// the present, or to another message, before it comes drops it.
    JumpToMessage {
        channel: ChannelId,
        message: kizuna_client_core::backend::MessageId,
    },
    /// To the first unread message of `channel` (opened: the "New
    /// messages" divider, G48): the page around it loads in place of the
    /// window (`messaging.fetch_history` around the seq after the last
    /// read), however far back it is, unless the window holds it already
    /// or nothing is unread ([`Outcome::Unchanged`]). Called off as a jump
    /// to a message is.
    JumpToFirstUnread { channel: ChannelId },
    /// The jump to a message of `channel` is called off (the reader moved
    /// the list, or left the channel): its page no longer replaces the
    /// window when it comes ([`Outcome::Unchanged`] if no jump was on).
    StopJumping { channel: ChannelId },
    /// `message` of `channel` on its own, when nothing loaded has it (a
    /// thread's root whose channel isn't open, G13): it is asked for once
    /// (`messaging.fetch_history` around its id, one message), with the
    /// thread under it, and kept beside the windows as a quoted original is
    /// ([`kizuna_client_store::Messages::quoted`]; its thread summary in
    /// [`kizuna_client_store::Messages::thread`]). [`Outcome::Unchanged`] if
    /// it is loaded, or asked for already.
    FetchMessage {
        channel: ChannelId,
        message: kizuna_client_core::backend::MessageId,
    },
    /// Send `text` to `channel` of `workspace`: it shows at once among your
    /// messages on their way ([`kizuna_client_store::Messages::outgoing`]),
    /// [`Outcome::Posted`] with its local id; or [`Outcome::Refused`] with
    /// why, sending nothing (the body rule, posting rights when the
    /// channel is known, nobody signed in). `written_at_ms`: the host's
    /// wall clock now (ms since the epoch; the engine reads no clock).
    SendMessage {
        workspace: WorkspaceId,
        channel: ChannelId,
        text: String,
        written_at_ms: i64,
    },
    /// Retry: your failed message `local` goes again under its command id,
    /// so with the same idempotency key (one that did reach the server
    /// comes back as that message, never twice).
    RetryMessage { local: LocalId },
    /// Deletes your failed message `local`, never sent.
    DiscardMessage { local: LocalId },

    /// The person searched the messages for `words` (Enter, or a result
    /// opened): kept on this device among their recent searches
    /// ([`crate::Engine::recent_searches`]), never sent.
    RememberSearch { words: String },

    // ── Workspaces and channels ─────────────────────────────────────────
    /// Ask the server for `workspace`'s channels and categories (opening
    /// it, or Retry); a fetch still on its way is superseded.
    FetchChannels { workspace: WorkspaceId },
    /// Ask the server for the person's workspaces again (Retry); nothing
    /// while a fetch is on its way, or nobody is signed in to a server.
    RefreshWorkspaces,
    /// Make a channel `name` of `kind` in `workspace` (only
    /// [`ChannelKind::is_offered`] kinds: text or forum; `category`: a
    /// category's id, `None` uncategorised; `topic` may be empty). A
    /// `private` one starts with its maker and `members` (members of the
    /// workspace), who post in it; a public one ignores `members`. Its
    /// [`crate::Notice::Replied`] carries the new id or the server's
    /// refusal; the store has the channel then.
    CreateChannel {
        workspace: WorkspaceId,
        name: String,
        kind: ChannelKind,
        category: Option<CategoryId>,
        topic: String,
        private: bool,
        members: Vec<PersonId>,
    },
    /// Make a category `name` in `workspace` (admins).
    CreateCategory {
        workspace: WorkspaceId,
        name: String,
    },
    /// Make a workspace; the list has it once made.
    CreateWorkspace { name: String, kind: WorkspaceKind },

    // ── Invites ─────────────────────────────────────────────────────────
    /// A new invite link to `workspace` (slice 4.2).
    CreateInvite {
        workspace: WorkspaceId,
        expires_in_s: u32,
        max_uses: u32,
    },
    /// The invites of `workspace` that still work (managers only).
    FetchInvites { workspace: WorkspaceId },
    /// Stop invite `code` of `workspace`.
    RevokeInvite {
        workspace: WorkspaceId,
        code: String,
    },
    /// Join with invite `code` (signed in); the list has the workspace
    /// then.
    AcceptInvite { code: String },

    // ── The person's sessions and preferences ───────────────────────────
    /// Ask for the person's sessions (Settings → Sessions opens, or Retry);
    /// from then on asked again on every signed-in connection not resumed.
    FetchSessions,
    /// Sign out `target` (never this device): off the list at once; a
    /// refusal fetches the list again.
    RevokeSessions { target: RevokeTarget },
    /// Change the preferences: shown at once, by the contract's rules
    /// ([`Outcome::Refused`] if the patch breaks one), then sent.
    UpdatePreferences { patch: PreferencesPatch },

    // ── Identity, the directory (C19), conversation (C21), messaging (C22) ─
    /// The person's profile, status, layout and presence; whose presence
    /// shows; finding people ([`IdentityIntent`]).
    Identity(IdentityIntent),
    /// Changing, ordering and leaving workspaces; members; personal
    /// invites; Discover ([`DirectoryIntent`]).
    Directory(DirectoryIntent),
    /// A channel's settings, joining and details; search; DMs and groups;
    /// threads and forums (C21, [`ConversationIntent`]).
    Conversation(ConversationIntent),
    /// Replies, thread copies and forum posts; edits, deletes, reactions
    /// and pins; saved and scheduled messages; held messages; typing;
    /// drafts; a workspace's numbers; message search; resync (C22,
    /// [`MessagingIntent`]).
    Messaging(MessagingIntent),
    /// Marking read, the read states, the inbox and the notification
    /// preferences (C23, [`ReadStateIntent`]).
    ReadState(ReadStateIntent),
    /// Files attached and uploaded, their previews, new pictures, download
    /// links and a channel's files (C24, [`crate::MediaIntent`]).
    Media(crate::MediaIntent),
    /// Roles and grants, channels' access and mutes, bans, timeouts,
    /// automod, what the person may do, rules screening (C20,
    /// [`crate::AccessIntent`]).
    Access(crate::AccessIntent),
    /// Security activity and a workspace's audit log; data exports and
    /// deleting the account (C25, [`crate::ComplianceIntent`]).
    Compliance(crate::ComplianceIntent),

    // ── The connection ──────────────────────────────────────────────────
    /// Connect now instead of waiting for the next attempt (Retry; also
    /// after "Update required", to ask again, and while asleep: the person
    /// is there, so the app is awake).
    RetryNow,
    /// The computer sleeps or wakes, or the network changed (C5.2, the host
    /// hears it from the OS): asleep, the connection goes, nothing is timed
    /// ([`crate::Engine::next_wake`] is `None`) and commands wait; awake,
    /// it connects at once and resumes (what was missed is replayed) or,
    /// past the server's minute, resyncs; a new network checks the
    /// connection. [`Outcome::Unchanged`] for a `Suspend` while asleep,
    /// and a `NetworkChanged` (waking connects anyway).
    Lifecycle(Lifecycle),
    /// Developer → Network: a simulated fault (unchanged on a live
    /// backend, which can't).
    Simulate { simulation: Simulation },

    // ── Signing in and out ──────────────────────────────────────────────
    /// Someone signed in (the host ran the browser flow): `account` is
    /// kept ([`crate::Effect::KeepSession`]), the connection reconnects as
    /// them, and what was known of anyone before is forgotten.
    SignedIn { account: StoredSession },
    /// Who is signed in changed at the server (their username confirmed,
    /// or fresh from `GET /v1/identity/me`): kept too.
    PrincipalChanged { principal: Principal },
    /// Sign out here: forget the session and what this device keeps of the
    /// person, end it at the server, and go on signed out.
    SignOut,
}

/// The answer to an intent, at once. What it changed comes from the next
/// [`crate::Engine::poll`] (topics, effects, notices).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Done; the next poll says what changed.
    Done,
    /// Nothing to do: it was so already, or it can't be done now.
    Unchanged,
    /// Command `CommandId` went (or waits for the connection:
    /// [`crate::Engine::is_waiting`]); its reply, a
    /// [`crate::Notice::Replied`], carries the id.
    Sent(CommandId),
    /// Your message shows, on its way, as `LocalId`.
    Posted(LocalId),
    /// The file (or picture) is on the uploads list as this, begun
    /// ([`crate::Engine::uploads`]).
    Attached(kizuna_client_store::UploadId),
    /// Checked here and refused: nothing went.
    Refused(Refusal),
}
