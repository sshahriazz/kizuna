//! The seam between the app and the server (software design §6.1, slice
//! 1.11): the app sends [`Command`]s and applies the [`Event`]s that come
//! back. The app talks to the live backend (WebSocket, resume, backoff);
//! [`MockBackend`] implements the same trait as a test fixture.
//!
//! The trait is *sans-IO*: the caller says what time it is and asks for
//! what happened ([`Backend::poll`]), and [`Backend::next_wake`] says when
//! to ask again. That keeps backends free of any runtime, makes the mock
//! deterministic (tests drive it with a fake clock), and lets the app run
//! it wherever it likes: the desktop drives it from GPUI timers
//! (`kizuna-session`). The live backend (`kizuna_client_host_native::LiveBackend`,
//! slice 2.3) runs the connection on its own Tokio thread behind the same
//! calls, and says when it has news ([`Backend::news`]) instead of a wake
//! time.
//!
//! Time is a [`Moment`] (C6): the host's monotonic clock in milliseconds,
//! read by the host, never here.
//!
//! The types live in one file each by what they are about (`command`:
//! commands and replies, split by the server's context, C12; `error`:
//! why a command didn't work; `connection`: status, events, pushes and
//! sessions; `workspace`, `channel`, `message`; `body`: a message's words
//! and the render form the kit draws, C31; `id`: typed ids, C8;
//! `people`, `layout` and `directory`: the rest of identity and the
//! directory, C19; `conversation`: channel settings, DMs, threads and
//! forums, C21; `messaging`: what a send carries, edits, reactions, pins,
//! saved and scheduled messages, drafts, held messages, typing, search and
//! resync, C22; `readstate`: read state, the inbox and notification
//! preferences, C23; `media`: files, previews and pictures, C24; `access`:
//! roles, channel access, moderation, permissions and screening, C20;
//! `audit` and `compliance`: the audit log and data-subject requests,
//! C25), all
//! re-exported here.

use std::sync::Arc;

pub use kizuna_contract_identity::sessions::Platform;

pub use self::access::{
    AccessLevel, Allowed, AutomodChange, AutomodRules, Ban, Bans, BansQuery, Because,
    ChannelAccess, ChannelAccessChange, ChannelAccessEntry, ChannelMute, ChannelPermissions,
    DeleteWindow, Denied, EffectivePermissions, HeldRole, MemberRoles, MuteFor, Role, RoleChange,
    RoleDeleted, RoleDraft, Roles, RulesScreening, ScreeningChange, Subject, Timeout, TimeoutFor,
    WorkspaceGrant,
};
pub use self::audit::{AuditEntry, AuditEntryId};
pub use self::body::{Body, Formatted, FormattedLine, LineKind, words_to_send};
pub use self::channel::*;
pub use self::command::*;
pub use self::compliance::{CompliancePush, DataRequest, DataRequestId};
pub use self::connection::*;
pub use self::conversation::{
    ChannelChange, ChannelDetails, ChannelGone, ChannelPlace, ChannelUpdate, Dm, DmPage, DmQuery,
    FollowedThread, FollowedThreads, ForumCursor, ForumPage, ForumPost, ForumPostChange,
    ForumPostUpdated, ForumQuery, ForumSort, ForumTag, ForumTagId, ForumTags, LastMessage,
    PlacedChannel, TagDraft, Thread, ThreadFollowing, ThreadsQuery,
};
pub use self::directory::{
    Departure, DiscoverListing, DiscoverQuery, HiddenListing, InvitesSent, Member, MemberGroup,
    MemberLeft, MemberPage, MemberQuery, PersonalInvite, WorkspaceAbout, WorkspaceCategory,
    WorkspaceChange, WorkspacePreview,
};
pub use self::error::*;
pub use self::id::*;
pub use self::layout::{
    LayoutPatch, LayoutState, PanesPatch, SectionEdit, SectionId, SectionMark, SidebarSection,
};
pub use self::media::{AttachmentId, MediaFile};
pub use self::message::*;
pub use self::messaging::{
    ChannelCursor, ChannelDelta, ChannelDeltas, ChannelSaved, Draft, DraftChange, DraftHead,
    DraftPushed, DraftUpdate, HeldId, HeldMessage, HeldPage, HeldQuery, HeldStatus, LinkCard,
    LinkCards, MessageGone, MessageHit, MessageMatches, MessageRevision, NewPost, Pin, PinChange,
    ReactionChange, ReactionCount, Reactors, ReactorsQuery, Revisions, RevisionsQuery, SavedChange,
    SavedEntry, SavedItem, SavedPage, SavedQuery, SavedUpdate, ScheduledId, ScheduledMessage,
    ScheduledStatus, SearchQuery, SendOptions, ThreadStart, ThreadSummary, Typing, WorkspaceStats,
    body_with_files, check_emoji, check_reschedule_at, check_send_at,
};
pub use self::people::{
    CustomStatus, PersonFound, Presence, PresenceChange, PresenceState, ProfilePatch, people_query,
    presence_label,
};
pub use self::preferences::{Preferences, PreferencesPatch};
pub use self::readstate::{
    Alert, AlertKind, AlertSummary, DndSchedule, EmailDigest, InboxCounts, Level, LevelPref,
    LocalTime, Notification, NotificationId, NotificationKind, NotificationPref, NotificationPrefs,
    NotificationTarget, NotificationsPage, NotificationsQuery, NotificationsUpdated, PrefScope,
    ReadMark, ReadState, ReadStatePush,
};
pub use self::workspace::*;
pub use crate::time::Moment;

pub use crate::mock_backend::{MOCK_EPOCH_MS, MockBackend, Network, RATE_LIMIT_FOR, Simulation};
/// Wakes whoever drives a backend that has news ([`Backend::news`]).
pub use tokio::sync::Notify;

/// Names a command; its [`Event::Reply`] carries the same id.
pub type CommandId = u64;

/// Ends once commands are answered ([`Backend::answered`]).
pub type Answered = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

/// What an older server says to a command it doesn't have
/// ([`BackendError::is_unsupported`]).
pub use kizuna_contract_envelope::CANT_DO_YET;
/// How long the server keeps a command's idempotency key (the envelope
/// contract's): a kept send older than this may run twice if sent again.
pub use kizuna_contract_envelope::IDEMPOTENCY_WINDOW_HOURS;

/// The idempotency key a command goes with on the wire: the server runs a
/// mutation once per (person, key), for [`IDEMPOTENCY_WINDOW_HOURS`]. The live connection's are its run's random prefix
/// and the command's id (`kizuna_client_protocol`); the outbox keeps a
/// send's across quitting, to send it again under it (O4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdempotencyKey(pub [u8; 16]);

/// Why a command can't be sent again ([`Backend::resend`] of an id the
/// backend never sent).
pub const NOT_RESENT: &str = "That can't be sent again. Write it again.";

pub mod access;
pub mod audit;
pub mod body;
mod channel;
mod command;
pub mod compliance;
mod connection;
pub mod conversation;
pub mod directory;
mod error;
mod id;
pub mod layout;
pub mod media;
mod message;
pub mod messaging;
pub mod people;
pub mod preferences;
pub mod readstate;
mod workspace;

/// Channel and category names, limits and the server's refusals (the
/// conversation contract's, slice 5.1), for forms to check before sending
/// and to show the same words the server would.
pub mod channels {
    pub use kizuna_contract_conversation::{
        CATEGORY_NAME_MAX, CHANNEL_NAME_MAX, GENERAL, KIND_NOT_YET, NO_CATEGORIES, NO_CHANNELS,
        NO_PRIVATE_YET, NO_SUCH_CATEGORY, NOT_A_MEMBER, TOPIC_MAX, TOPIC_TOO_LONG, category_name,
        category_taken, channel_name, channel_taken,
    };
}

/// Message bodies, limits and the server's refusals (the messaging
/// contract's, slice 6.1; a formatted body's, F-C31), for the composer to
/// check before sending and to show the same words the server would.
pub mod messages {
    pub use kizuna_contract_messaging::formatting::{
        BAD_FORMAT, BAD_LINK, BLOCKS_MAX, INDENT_MAX, INLINES_MAX, LANG_MAX, LINK_MAX, TOO_COMPLEX,
    };
    pub use kizuna_contract_messaging::{
        BODY_MAX, BODY_TOO_LONG, CANNOT_POST, CANNOT_READ, EMPTY_BODY, HISTORY_PAGE_MAX,
        NO_SUCH_MESSAGE, SUBSCRIBE_MAX, TOO_MANY_CHANNELS, body,
    };
}

/// Profile batches (the identity contract's, slice 6.1), and a profile's limits and the
/// contract's words for breaking them (Settings → Profile checks them as you type).
pub mod profiles {
    pub use kizuna_contract_identity::profiles::{
        BAD_TIMEZONE, DISPLAY_NAME_MAX, NAME_EMPTY, NAME_TOO_LONG, PICTURE_COLOURS, PROFILES_MAX,
        PRONOUNS_MAX, PRONOUNS_TOO_LONG, TIMEZONE_MAX, TITLE_MAX, TITLE_TOO_LONG,
        TOO_MANY_PROFILES, timezone_ok,
    };
}

/// A server connection, real or simulated.
pub trait Backend {
    /// Sends `command` (or queues it while not connected).
    fn send(&mut self, command: Command, now: Moment) -> CommandId;

    /// Sends `command` again as command `id`, one the server answered with
    /// an error (Retry, slice 6.3): the same id, so the same idempotency
    /// key. A server that did the first one after all (only its answer was
    /// lost) answers with that first result instead of doing it twice; one
    /// whose failure undid it does it now. The [`Event::Reply`] carries
    /// `id`. An `id` this backend never sent is answered with an error
    /// ([`NOT_RESENT`]); one still on its way is left to its first answer.
    fn resend(&mut self, id: CommandId, command: Command, now: Moment);

    /// The idempotency key command `id` goes with, to keep with a send
    /// across quitting (O4). `None`: this backend doesn't name its keys
    /// (the simulation, whose runs share nothing), or never sent `id`.
    fn key(&self, _id: CommandId) -> Option<IdempotencyKey> {
        None
    }

    /// Sends `command` under `key`, the key an earlier run of the app sent
    /// it with (O4), as a new command of this run: a server that did it
    /// already answers with that first result. Otherwise as
    /// [`Backend::send`]; [`Backend::resend`] of the id keeps `key`. A
    /// backend that names its keys ([`Backend::key`]) must keep `key`:
    /// this default, for one that doesn't, sends it as a new command.
    fn send_keyed(&mut self, command: Command, _key: IdempotencyKey, now: Moment) -> CommandId {
        self.send(command, now)
    }

    /// What happened up to `now`, oldest first. A live backend keeps a
    /// bounded number of events between polls: past it, pushes are left
    /// out and the poll ends with [`Event::Resync`] (C11).
    fn poll(&mut self, now: Moment) -> Vec<Event>;

    /// When [`Backend::poll`] next has something (a reply, a reconnect
    /// attempt); `None` when nothing is pending.
    fn next_wake(&self) -> Option<Moment>;

    /// The connection now.
    fn status(&self) -> Status;

    /// Developer → Network: applies a simulated fault. False if this backend
    /// can't simulate (a live one).
    fn simulate(&mut self, _simulation: Simulation, _now: Moment) -> bool {
        false
    }

    /// Reconnect now instead of waiting for the next attempt (Retry).
    fn retry_now(&mut self, _now: Moment) {}

    /// Connects as this session from now on (`None`: signed out); a live
    /// connection reconnects with it at once. The simulation ignores it.
    ///
    /// From this call on, an [`Event::SignedOut`] is only ever about this
    /// session: one about an earlier session (its connection ended by the
    /// server, heard after this call) is dropped by the backend, which
    /// knows the token each connection used (C17).
    fn set_session(&mut self, _token: Option<String>) {}

    /// The app sleeps or wakes, or the network changed ([`Lifecycle`], plan
    /// step C5.2). The simulation acts it out; a backend with no
    /// connection of its own ignores it.
    fn lifecycle(&mut self, _change: Lifecycle, _now: Moment) {}

    /// Notified whenever [`Backend::poll`] has something that no
    /// [`Backend::next_wake`] foretold (a live connection's frames); `None`
    /// for backends that only change when polled.
    fn news(&self) -> Option<Arc<Notify>> {
        None
    }

    /// Ends once each of `ids` is answered, its [`Event::Reply`] waiting
    /// for the next [`Backend::poll`]: for the app's last moments as it
    /// quits, when no poll comes (its caller bounds the wait). `None` for
    /// backends that only change when polled.
    fn answered(&self, _ids: &[CommandId]) -> Option<Answered> {
        None
    }
}
