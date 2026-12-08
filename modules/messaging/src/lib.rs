//! Messaging (docs/03 §5.5; ADRs 031, 034): channel heads and messages.
//!
//! - **Postgres sequences each channel** ([`Messaging::post`], in the
//!   caller's transaction): the channel's head row is bumped
//!   (`last_seq + 1 … RETURNING`, made by the channel's first message), and
//!   its row lock orders concurrent sends on any number of nodes until
//!   commit, so a channel's `seq`s are dense and in commit order. Channels
//!   don't contend with each other.
//! - **Bodies are stored encrypted**: this module never sees plaintext.
//!   The app seals a message's body with a data key (crypto) bound to
//!   [`body_aad`] and hands over the ciphertext, nonce and key id; the body
//!   is the contract's protobuf ([`BODY_FORMAT_PROTO`]).
//!
//! - **History pages** ([`Messaging::page`], slice 6.2; [`history`]) read
//!   a channel in `seq` order on its primary key; [`Messaging::quoted`]
//!   reads the originals replies quote (7.2).
//! - **Replies** (slice 7.2): a message may reply to one earlier message of
//!   its channel (`reply_to_id`, kind `Reply`). [`Messaging::post`] writes
//!   it only if that message is there, in the same statement, and returns
//!   it with the head, sealed, so the reply can be delivered with its
//!   quote at no extra read.
//! - **Mentions** (slice 7.4; [`Mentions`]): stored as the app checked
//!   them; `@channel` and role mentions also move the head's
//!   `last_broad_mention_seq`, so they are counted on read, never written
//!   per member (ADR 036).
//!
//! - **Edit and delete** (slice 7.1; [`edits`]): an edit keeps the
//!   replaced words as a revision (sealed as they were); a delete leaves
//!   a tombstone in the message's place and takes its revisions,
//!   reactions, mentions and files with it.
//!
//! - **Pins, saved items and scheduled messages** (slice 7.5; [`pins`],
//!   [`saved`], [`scheduled`]): a pin is an event of the channel (its seq,
//!   the message's flag, the head's `pin_count`); saved items are a
//!   person's own list; a scheduled message is sealed as a message is and
//!   sent by the app's durable job.
//!
//! - **The event log** ([`events`], slice 2.4) records every change with
//!   its seq for 7 days, and [`Messaging::deltas`] ([`deltas`]) answers a
//!   reconnecting client's cursors from it in one round trip.
//!
//! Who may post, and which key, are the app's to decide; modules never call
//! each other. Queries are checked against the schema at compile time
//! (`sqlx::query!`, metadata in `.sqlx/`).

use sqlx::PgPool;
use uuid::Uuid;

pub mod activity;
pub mod deltas;
pub mod drafts;
mod dsr;
pub mod edits;
mod erase;
pub mod events;
pub mod history;
pub mod link_cards;
pub mod moderation;
pub mod pins;
mod post;
pub mod reactions;
pub mod saved;
pub mod scan;
pub mod scheduled;
pub mod threads;
pub mod unread;

pub use deltas::{Cursor, Delta, Since};
pub use drafts::{DraftHead, DraftPut, DraftRow, DraftSaved, draft_aad};
pub use edits::{Deleted, Edit, Edited, Revision};
pub use events::EventKind;
pub use history::{Anchor, Page};
pub use link_cards::{CardsSet, SealedCards, link_cards_aad};
pub use pins::{PinChange, StoredPin};
pub use reactions::{Reacted, Reaction};
pub use saved::{Saved, SavedChange, SavedPut};
pub use scheduled::{NewScheduled, Scheduled, ScheduledStatus, scheduled_aad};
pub use threads::{First, ThreadHead};
pub use unread::UnreadHead;

/// The most messages one [`Messaging::page`] returns (the app's page is
/// smaller: the contract's `HISTORY_PAGE_MAX`).
pub const PAGE_MAX: usize = 500;

/// `body_format` 1: the contract's protobuf (`kizuna.messaging.v1`): a
/// `Body` for a person's message, a `SystemEvent` for a system message.
pub const BODY_FORMAT_PROTO: i16 = 1;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Postgres failed; details for the log.
    Database(String),
    /// The message replied to isn't in the channel (nothing was written).
    NoSuchReply,
    /// The message reacted to isn't in the channel (7.3).
    NoSuchMessage,
    /// A new emoji past the most a message may have (7.3).
    TooManyReactions,
    /// Someone else's message, or a system message, to edit (7.1).
    NotTheAuthor,
    /// A new pin in a channel that has as many as it may (7.5).
    TooManyPins,
    /// A new saved message past the most a person may keep (7.5).
    TooManySaved,
    /// A new scheduled message past the most a person may have waiting
    /// (7.5).
    TooManyScheduled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database: {e}"),
            Self::NoSuchReply => f.write_str("the message replied to isn't in the channel"),
            Self::NoSuchMessage => f.write_str("the message isn't in the channel"),
            Self::TooManyReactions => f.write_str("the message has as many reactions as it may"),
            Self::NotTheAuthor => f.write_str("only its author edits a message"),
            Self::TooManyPins => f.write_str("the channel has as many pins as it may"),
            Self::TooManySaved => f.write_str("the person has as many saved messages as they may"),
            Self::TooManyScheduled => {
                f.write_str("the person has as many scheduled messages as they may")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// What kind of message (`messaging.messages.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Written by a person.
    Default,
    /// Written by a person in reply to an earlier message (7.2).
    Reply,
    /// Written by the server about something that happened.
    System,
}

impl Kind {
    #[must_use]
    pub const fn as_db(self) -> i16 {
        match self {
            Self::Default => 0,
            Self::Reply => 1,
            Self::System => 2,
        }
    }

    /// The kind as one byte (in [`body_aad`]).
    #[must_use]
    pub const fn as_byte(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::Reply => 1,
            Self::System => 2,
        }
    }

    /// Thread starters (3) come with 9.3; they read as default until then.
    #[must_use]
    pub const fn from_db(code: i16) -> Self {
        match code {
            1 => Self::Reply,
            2 => Self::System,
            _ => Self::Default,
        }
    }

    /// A person's words (a `Body`), as opposed to a system event.
    #[must_use]
    pub const fn has_body(self) -> bool {
        matches!(self, Self::Default | Self::Reply)
    }
}

/// Names the column in [`body_aad`], so a body can't be moved into another
/// encrypted column with the same ids (docs/03 §5.1: table ‖ row ‖ column ‖
/// key).
const BODY_AAD_TAG: &[u8] = b"messaging.messages.body_ct";
/// The length of [`body_aad`]'s result: the tag (26 bytes), four UUIDs
/// (16 bytes each) and the kind (1 byte), 91 in all.
pub const BODY_AAD_LEN: usize = BODY_AAD_TAG.len() + 16 * 4 + 1;

/// The associated data a message body is sealed with, binding it to its
/// row and to who wrote it, as what:
///
/// | bytes | what |
/// |---|---|
/// | 0..26 | `messaging.messages.body_ct` (ASCII) |
/// | 26..42 | channel id |
/// | 42..58 | message id |
/// | 58..74 | author id |
/// | 74 | kind (`messaging.messages.kind`: 0 default, 1 reply, 2 system) |
/// | 75..91 | key id |
///
/// UUIDs are their 16 bytes in RFC 9562 order. A body copied to another
/// message, channel, column or key, or with its author or kind changed in
/// the row, doesn't open.
#[must_use]
pub fn body_aad(
    channel: Uuid,
    message: Uuid,
    author: Uuid,
    kind: Kind,
    key: Uuid,
) -> [u8; BODY_AAD_LEN] {
    let mut aad = [0u8; BODY_AAD_LEN];
    let (tag, rest) = aad.split_at_mut(BODY_AAD_TAG.len());
    tag.copy_from_slice(BODY_AAD_TAG);
    rest[..16].copy_from_slice(channel.as_bytes());
    rest[16..32].copy_from_slice(message.as_bytes());
    rest[32..48].copy_from_slice(author.as_bytes());
    rest[48] = kind.as_byte();
    rest[49..].copy_from_slice(key.as_bytes());
    aad
}

/// A message to write, its body already sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMessage<'a> {
    pub channel: Uuid,
    /// The channel's workspace (stored on its head); none for a DM.
    pub workspace: Option<Uuid>,
    /// UUIDv7, minted by the caller (it is in the AAD).
    pub id: Uuid,
    pub author: Uuid,
    pub kind: Kind,
    /// The earlier message of the channel this one replies to (kind
    /// `Reply`).
    pub reply_to: Option<Uuid>,
    /// Whom it mentions, as the app checked them (7.4).
    pub mentions: Mentions,
    /// Its files (11.1), in order, as the app attached them in this
    /// transaction.
    pub attachments: &'a [Uuid],
    /// A copy of a reply in this thread, also sent to the channel (9.3).
    pub sent_from_thread: Option<Uuid>,
    pub key_id: Uuid,
    pub body_ct: &'a [u8],
    pub body_nonce: &'a [u8],
}

/// Whom a message mentions (7.4): only those that may ping, as the app
/// checked them; the body's tokens are the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mentions {
    pub users: Vec<Uuid>,
    pub roles: Vec<Uuid>,
    /// `@channel` / `@everyone`: counted on read for everyone who sees
    /// the channel.
    pub everyone: bool,
    /// `@here`: for whoever is online at delivery; not counted on read.
    pub here: bool,
}

impl Mentions {
    /// No mentions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.users.is_empty() && self.roles.is_empty() && !self.everyone && !self.here
    }

    /// Counted on read (`@channel` or a role): moves the head's
    /// `last_broad_mention_seq`.
    #[must_use]
    pub fn broad(&self) -> bool {
        self.everyone || !self.roles.is_empty()
    }
}

/// A message just written: the head after it, and the message it replies
/// to, if it does (sealed, as stored).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posted {
    pub head: Head,
    pub quoted: Option<Stored>,
}

/// A channel's head: where its sequence is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub channel_id: Uuid,
    pub workspace_id: Option<Uuid>,
    /// Every channel event so far.
    pub last_seq: i64,
    /// New messages only (unread compares against it).
    pub last_message_seq: i64,
    pub last_message_id: Option<Uuid>,
    pub message_count: i32,
    /// Messages pinned in it (7.5).
    pub pin_count: i32,
}

/// A message as stored (the body still sealed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub channel_id: Uuid,
    pub id: Uuid,
    pub seq: i64,
    pub author_id: Uuid,
    pub kind: Kind,
    /// The message it replies to (7.2).
    pub reply_to: Option<Uuid>,
    /// Whom it mentions (7.4).
    pub mentions: Mentions,
    /// Its files (11.1), in order: media's attachments.
    pub attachments: Vec<Uuid>,
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub body_format: i16,
    /// From the id (UUIDv7).
    pub created_at_ms: i64,
    /// When it was last edited (7.1); `None`: never.
    pub edited_at_ms: Option<i64>,
    /// Deleted (7.1): a tombstone in its place, its body, mentions, files
    /// and reactions gone.
    pub deleted: bool,
    /// Pinned in its channel (7.5).
    pub pinned: bool,
    /// Its reactions (7.3): each emoji and how many, in the order they
    /// first came.
    pub reactions: Vec<(String, u32)>,
    /// The thread under it (9.3): it is the thread's root.
    pub thread: Option<Uuid>,
    /// A copy of a reply in this thread, also sent to the channel (9.3).
    pub sent_from_thread: Option<Uuid>,
    /// It has link cards (11.3; [`Messaging::link_cards`]).
    pub link_cards: bool,
}

/// `messages.flags` bit5: the message has link cards (11.3).
pub const FLAG_LINK_CARDS: i32 = 32;
/// `messages.flags` bit4: a copy of a thread reply also sent to the
/// channel (its `thread_id` is the thread it came from).
pub const FLAG_FROM_THREAD: i32 = 16;
/// `messages.flags` bit1: the message is pinned in its channel (7.5).
pub const FLAG_PINNED: i32 = 2;
/// `messages.flags` bit2: the message has a thread (`thread_id`).
pub const FLAG_HAS_THREAD: i32 = 4;

/// A stored row as the page queries read it.
struct Row {
    channel_id: Uuid,
    id: Uuid,
    seq: i64,
    author_id: Uuid,
    kind: i16,
    reply_to_id: Option<Uuid>,
    key_id: Uuid,
    body_ct: Vec<u8>,
    body_nonce: Vec<u8>,
    body_format: i16,
    mention_user_ids: Vec<Uuid>,
    mention_role_ids: Vec<Uuid>,
    mention_everyone: bool,
    mention_here: bool,
    attachment_ids: Vec<Uuid>,
    created_ms: i64,
    edited_ms: Option<i64>,
    deleted: bool,
    reaction_emojis: Vec<String>,
    reaction_counts: Vec<i32>,
    thread_id: Option<Uuid>,
    flags: i32,
}

impl From<Row> for Stored {
    fn from(r: Row) -> Self {
        Self {
            channel_id: r.channel_id,
            id: r.id,
            seq: r.seq,
            author_id: r.author_id,
            kind: Kind::from_db(r.kind),
            reply_to: r.reply_to_id,
            mentions: Mentions {
                users: r.mention_user_ids,
                roles: r.mention_role_ids,
                everyone: r.mention_everyone,
                here: r.mention_here,
            },
            attachments: r.attachment_ids,
            key_id: r.key_id,
            body_ct: r.body_ct,
            body_nonce: r.body_nonce,
            body_format: r.body_format,
            created_at_ms: r.created_ms,
            edited_at_ms: r.edited_ms,
            deleted: r.deleted,
            pinned: r.flags & FLAG_PINNED != 0,
            reactions: r
                .reaction_emojis
                .into_iter()
                .zip(r.reaction_counts)
                .map(|(e, n)| (e, u32::try_from(n).unwrap_or(0)))
                .collect(),
            thread: r.thread_id.filter(|_| r.flags & FLAG_FROM_THREAD == 0),
            sent_from_thread: r.thread_id.filter(|_| r.flags & FLAG_FROM_THREAD != 0),
            link_cards: r.flags & FLAG_LINK_CARDS != 0,
        }
    }
}

#[derive(Clone)]
pub struct Messaging {
    pool: PgPool,
}

impl Messaging {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// `channel`'s head; `None` before its first message.
    ///
    /// # Errors
    /// The database failed.
    pub async fn head(&self, channel: Uuid) -> Result<Option<Head>, Error> {
        Ok(sqlx::query!(
            "SELECT channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                    message_count, pin_count
             FROM messaging.channel_heads WHERE channel_id = $1",
            channel
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|r| Head {
            channel_id: r.channel_id,
            workspace_id: r.workspace_id,
            last_seq: r.last_seq,
            last_message_seq: r.last_message_seq,
            last_message_id: r.last_message_id,
            message_count: r.message_count,
            pin_count: r.pin_count,
        }))
    }

    /// The seq of message `id` in `channel`; `None` if there is no such
    /// message there (slice 6.3: a retried send's answer).
    ///
    /// # Errors
    /// The database failed.
    pub async fn seq_of(&self, channel: Uuid, id: Uuid) -> Result<Option<i64>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT seq FROM messaging.messages WHERE channel_id = $1 AND id = $2",
            channel,
            id
        )
        .fetch_optional(&self.pool)
        .await?)
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "messaging._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("messaging");
    migrator
}

/// Creates or updates the `messaging` schema. Run as the schema's owner
/// (`kizuna_migrator`); safe to run again, and from two places at once.
///
/// # Errors
/// A migration failed, or an applied one was changed since.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}

/// This build's migrations the database hasn't applied (empty when up to
/// date), for readiness.
///
/// # Errors
/// The database can't be read (other than the table not existing yet).
pub async fn pending_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let applied: Vec<i64> =
        match sqlx::query_scalar!("SELECT version FROM messaging._sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
        {
            Ok(versions) => versions,
            // 42P01 undefined_table, 3F000 invalid_schema_name: nothing applied yet.
            Err(sqlx::Error::Database(e))
                if matches!(e.code().as_deref(), Some("42P01" | "3F000")) =>
            {
                Vec::new()
            }
            Err(e) => return Err(e),
        };
    Ok(migrator()
        .iter()
        .map(|m| m.version)
        .filter(|v| !applied.contains(v))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_aad_is_column_channel_message_author_kind_key() {
        let (c, m, a, k) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let aad = body_aad(c, m, a, Kind::System, k);
        assert_eq!(aad.len(), 91);
        assert_eq!(&aad[..26], b"messaging.messages.body_ct");
        assert_eq!(&aad[26..42], c.as_bytes());
        assert_eq!(&aad[42..58], m.as_bytes());
        assert_eq!(&aad[58..74], a.as_bytes());
        assert_eq!(aad[74], 2);
        assert_eq!(&aad[75..], k.as_bytes());
        assert_ne!(body_aad(m, c, a, Kind::System, k), aad, "order matters");
        assert_ne!(body_aad(c, m, a, Kind::Default, k), aad, "the kind counts");
        assert_ne!(body_aad(c, m, k, Kind::System, k), aad, "the author counts");
        assert_ne!(
            body_aad(c, m, a, Kind::Reply, k),
            aad,
            "a reply is its own kind"
        );
        for kind in [Kind::Default, Kind::Reply, Kind::System] {
            assert_eq!(i16::from(kind.as_byte()), kind.as_db());
        }
    }

    #[test]
    fn kinds_round_trip_through_their_codes() {
        for k in [Kind::Default, Kind::Reply, Kind::System] {
            assert_eq!(Kind::from_db(k.as_db()), k);
        }
        assert_eq!(
            Kind::from_db(3),
            Kind::Default,
            "thread starters read as default until 9.3"
        );
        assert!(Kind::Default.has_body() && Kind::Reply.has_body() && !Kind::System.has_body());
    }
}
