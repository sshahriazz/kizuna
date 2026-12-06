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
//!
//! - **The event log** ([`events`], slice 2.4) records every change with
//!   its seq for 7 days, and [`Messaging::deltas`] ([`deltas`]) answers a
//!   reconnecting client's cursors from it in one round trip.
//!
//! Who may post, and which key, are the app's to decide; modules never call
//! each other. Queries are checked against the schema at compile time
//! (`sqlx::query!`, metadata in `.sqlx/`).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub mod deltas;
pub mod events;
pub mod history;

pub use deltas::{Cursor, Delta, Since};
pub use events::EventKind;
pub use history::{Anchor, Page};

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
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database: {e}"),
            Self::NoSuchReply => f.write_str("the message replied to isn't in the channel"),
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
    /// The channel's workspace (stored on its head).
    pub workspace: Uuid,
    /// UUIDv7, minted by the caller (it is in the AAD).
    pub id: Uuid,
    pub author: Uuid,
    pub kind: Kind,
    /// The earlier message of the channel this one replies to (kind
    /// `Reply`).
    pub reply_to: Option<Uuid>,
    pub key_id: Uuid,
    pub body_ct: &'a [u8],
    pub body_nonce: &'a [u8],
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
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub body_format: i16,
    /// From the id (UUIDv7).
    pub created_at_ms: i64,
}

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
    created_ms: i64,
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
            key_id: r.key_id,
            body_ct: r.body_ct,
            body_nonce: r.body_nonce,
            body_format: r.body_format,
            created_at_ms: r.created_ms,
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

    /// Writes `new` as the channel's next message, in the caller's
    /// transaction: the head is bumped (made by the first message) and its
    /// row stays locked until commit, so concurrent posts to one channel
    /// queue there and get dense, ordered `seq`s. The change goes into the
    /// event log too (`channel_events`, for resync: [`Messaging::deltas`]).
    /// A reply is written only if the message it replies to is in the
    /// channel, read in the same statement and returned with the head.
    ///
    /// The idempotency row of slice 6.3 goes first in this transaction.
    ///
    /// # Errors
    /// [`Error::NoSuchReply`] (nothing written); the database failed (a
    /// repeated id included).
    pub async fn post(conn: &mut PgConnection, new: &NewMessage<'_>) -> Result<Posted, Error> {
        let row = sqlx::query!(
            r#"WITH target AS (
                 SELECT channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                        body_nonce, body_format,
                        (extract(epoch FROM created_at) * 1000)::bigint AS created_ms
                 FROM messaging.messages
                 WHERE channel_id = $1 AND id = $11
               ), head AS (
                 INSERT INTO messaging.channel_heads AS h
                   (channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                    message_count)
                 SELECT $1, $2, 1, 1, $3, 1
                 WHERE $11::uuid IS NULL OR EXISTS (SELECT 1 FROM target)
                 ON CONFLICT (channel_id) DO UPDATE
                   SET last_seq         = h.last_seq + 1,
                       last_message_seq = h.last_seq + 1,
                       last_message_id  = EXCLUDED.last_message_id,
                       message_count    = h.message_count + 1,
                       updated_at       = now()
                 RETURNING h.workspace_id, h.last_seq, h.last_message_seq, h.message_count
               ), msg AS (
                 INSERT INTO messaging.messages
                   (channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                    body_nonce, body_format)
                 SELECT $1, $3, head.last_seq, $4, $5, $11, $6, $7, $8, $9 FROM head
                 RETURNING seq
               ), ev AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, msg.seq, $10, $3 FROM msg
               )
               SELECT head.workspace_id, head.last_seq AS "last_seq!",
                      head.last_message_seq AS "last_message_seq!",
                      head.message_count AS "message_count!",
                      t.id AS "q_id?", t.seq AS "q_seq?", t.author_id AS "q_author_id?",
                      t.kind AS "q_kind?", t.reply_to_id AS "q_reply_to_id?",
                      t.key_id AS "q_key_id?", t.body_ct AS "q_body_ct?",
                      t.body_nonce AS "q_body_nonce?", t.body_format AS "q_body_format?",
                      t.created_ms AS "q_created_ms?"
               FROM head JOIN msg ON msg.seq = head.last_seq
               LEFT JOIN target t ON true"#,
            new.channel,
            new.workspace,
            new.id,
            new.author,
            new.kind.as_db(),
            new.key_id,
            new.body_ct,
            new.body_nonce,
            BODY_FORMAT_PROTO,
            EventKind::Created.as_db(),
            new.reply_to
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchReply)?;
        let quoted = match (
            row.q_id,
            row.q_seq,
            row.q_author_id,
            row.q_kind,
            row.q_key_id,
            row.q_body_ct,
            row.q_body_nonce,
            row.q_body_format,
            row.q_created_ms,
        ) {
            (
                Some(id),
                Some(seq),
                Some(author_id),
                Some(kind),
                Some(key_id),
                Some(body_ct),
                Some(body_nonce),
                Some(body_format),
                Some(created_ms),
            ) => Some(Stored::from(Row {
                channel_id: new.channel,
                id,
                seq,
                author_id,
                kind,
                reply_to_id: row.q_reply_to_id,
                key_id,
                body_ct,
                body_nonce,
                body_format,
                created_ms,
            })),
            _ => None,
        };
        Ok(Posted {
            head: Head {
                channel_id: new.channel,
                workspace_id: row.workspace_id,
                last_seq: row.last_seq,
                last_message_seq: row.last_message_seq,
                last_message_id: Some(new.id),
                message_count: row.message_count,
            },
            quoted,
        })
    }

    /// `channel`'s head; `None` before its first message.
    ///
    /// # Errors
    /// The database failed.
    pub async fn head(&self, channel: Uuid) -> Result<Option<Head>, Error> {
        Ok(sqlx::query!(
            "SELECT channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                    message_count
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
