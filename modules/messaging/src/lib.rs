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
//! - **History pages** ([`Messaging::page`], slice 6.2) read a channel in
//!   `seq` order on its primary key `(channel_id, seq)`: the newest, before
//!   or after a seq, or around a seq or a message id (`UNIQUE (channel_id,
//!   id)` gives its seq). At most two index range scans of `limit + 1`
//!   rows and the head's row, whatever the channel's length.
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

pub use deltas::{Cursor, Delta, Since};
pub use events::EventKind;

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
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database: {e}"),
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
    /// Written by the server about something that happened.
    System,
}

impl Kind {
    #[must_use]
    pub const fn as_db(self) -> i16 {
        match self {
            Self::Default => 0,
            Self::System => 2,
        }
    }

    /// The kind as one byte (in [`body_aad`]).
    #[must_use]
    pub const fn as_byte(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::System => 2,
        }
    }

    /// Replies (1) and thread starters (3) come later; they read as
    /// default until then.
    #[must_use]
    pub const fn from_db(code: i16) -> Self {
        match code {
            2 => Self::System,
            _ => Self::Default,
        }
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
/// | 74 | kind (`messaging.messages.kind`: 0 default, 2 system) |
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
    pub key_id: Uuid,
    pub body_ct: &'a [u8],
    pub body_nonce: &'a [u8],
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
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub body_format: i16,
    /// From the id (UUIDv7).
    pub created_at_ms: i64,
}

/// Where a page of history is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The newest messages.
    Latest,
    /// Messages with a smaller seq.
    Before(i64),
    /// Messages with a larger seq.
    After(i64),
    /// That seq and the messages either side (half before, the rest from
    /// it on; a side that runs out gives its room to the other).
    Around(i64),
    /// That message and the messages either side.
    AroundId(Uuid),
}

/// A page of a channel's messages, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub messages: Vec<Stored>,
    /// Older messages exist before the first.
    pub more_before: bool,
    /// Newer messages (up to `last_seq`) exist after the last.
    pub more_after: bool,
    /// The channel's newest seq when the page was read (0: none yet).
    /// Every message returned, and every flag, is as of it.
    pub last_seq: i64,
}

/// A stored row as the page queries read it.
struct Row {
    channel_id: Uuid,
    id: Uuid,
    seq: i64,
    author_id: Uuid,
    kind: i16,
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
            key_id: r.key_id,
            body_ct: r.body_ct,
            body_nonce: r.body_nonce,
            body_format: r.body_format,
            created_at_ms: r.created_ms,
        }
    }
}

/// How many of each side an around page keeps: (before, from the anchor
/// on), given how many each side has (`have_*`, at most `n + 1`).
fn around_split(n: usize, have_before: usize, have_after: usize) -> (usize, usize) {
    let after = have_after.min((n - n / 2).max(n.saturating_sub(have_before)));
    let before = have_before.min(n - after);
    (before, after)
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
    /// event log too (`channel_events`, for resync: [`Messaging::deltas`]). Returns the head after
    /// it (the message's seq is its `last_seq`).
    ///
    /// The idempotency row of slice 6.3 goes first in this transaction.
    ///
    /// # Errors
    /// The database failed (a repeated id included).
    pub async fn post(conn: &mut PgConnection, new: &NewMessage<'_>) -> Result<Head, Error> {
        let row = sqlx::query!(
            r#"WITH head AS (
                 INSERT INTO messaging.channel_heads AS h
                   (channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                    message_count)
                 VALUES ($1, $2, 1, 1, $3, 1)
                 ON CONFLICT (channel_id) DO UPDATE
                   SET last_seq         = h.last_seq + 1,
                       last_message_seq = h.last_seq + 1,
                       last_message_id  = EXCLUDED.last_message_id,
                       message_count    = h.message_count + 1,
                       updated_at       = now()
                 RETURNING h.workspace_id, h.last_seq, h.last_message_seq, h.message_count
               ), msg AS (
                 INSERT INTO messaging.messages
                   (channel_id, id, seq, author_id, kind, key_id, body_ct, body_nonce, body_format)
                 SELECT $1, $3, head.last_seq, $4, $5, $6, $7, $8, $9 FROM head
                 RETURNING seq
               ), ev AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, msg.seq, $10, $3 FROM msg
               )
               SELECT head.workspace_id, head.last_seq AS "last_seq!",
                      head.last_message_seq AS "last_message_seq!",
                      head.message_count AS "message_count!"
               FROM head JOIN msg ON msg.seq = head.last_seq"#,
            new.channel,
            new.workspace,
            new.id,
            new.author,
            new.kind.as_db(),
            new.key_id,
            new.body_ct,
            new.body_nonce,
            BODY_FORMAT_PROTO,
            EventKind::Created.as_db()
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Head {
            channel_id: new.channel,
            workspace_id: row.workspace_id,
            last_seq: row.last_seq,
            last_message_seq: row.last_message_seq,
            last_message_id: Some(new.id),
            message_count: row.message_count,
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

    /// A page of `channel`'s history at `anchor`, at most `limit` messages
    /// (clamped to 1..=[`PAGE_MAX`]), oldest first, bodies sealed. `None`:
    /// [`Anchor::AroundId`] names no message of the channel.
    ///
    /// Consistent without a transaction: the head is read first, and every
    /// message up to its `last_seq` committed with it (a message and its
    /// head bump commit together), so the page is bounded by it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn page(
        &self,
        channel: Uuid,
        anchor: Anchor,
        limit: usize,
    ) -> Result<Option<Page>, Error> {
        let n = limit.clamp(1, PAGE_MAX);
        let last = self.head(channel).await?.map_or(0, |h| h.last_seq);
        let empty = Page {
            messages: Vec::new(),
            more_before: false,
            more_after: false,
            last_seq: last,
        };
        let at = match anchor {
            Anchor::AroundId(id) => {
                let found = sqlx::query_scalar!(
                    "SELECT seq FROM messaging.messages
                     WHERE channel_id = $1 AND id = $2 AND seq <= $3",
                    channel,
                    id,
                    last
                )
                .fetch_optional(&self.pool)
                .await?;
                match found {
                    Some(seq) => Anchor::Around(seq),
                    None => return Ok(None),
                }
            }
            other => other,
        };
        if last == 0 {
            return Ok(Some(empty));
        }
        let page = match at {
            // (An id was resolved to its seq above.)
            Anchor::Latest | Anchor::AroundId(_) => {
                let mut older = self.older(channel, last + 1, n + 1).await?;
                let more_before = older.len() > n;
                older.truncate(n);
                older.reverse();
                Page {
                    messages: older,
                    more_before,
                    more_after: false,
                    ..empty
                }
            }
            Anchor::Before(seq) => {
                let below = seq.clamp(1, last + 1);
                let mut older = self.older(channel, below, n + 1).await?;
                let more_before = older.len() > n;
                older.truncate(n);
                older.reverse();
                let more_after =
                    below <= last && !self.newer(channel, below - 1, last, 1).await?.is_empty();
                Page {
                    messages: older,
                    more_before,
                    more_after,
                    ..empty
                }
            }
            Anchor::After(seq) => {
                let above = seq.clamp(0, last);
                let mut newer = self.newer(channel, above, last, n + 1).await?;
                let more_after = newer.len() > n;
                newer.truncate(n);
                let more_before =
                    above >= 1 && !self.older(channel, above + 1, 1).await?.is_empty();
                Page {
                    messages: newer,
                    more_before,
                    more_after,
                    ..empty
                }
            }
            Anchor::Around(seq) => {
                let from = seq.clamp(1, last);
                let mut older = self.older(channel, from, n + 1).await?;
                let mut newer = self.newer(channel, from - 1, last, n + 1).await?;
                let (before, after) = around_split(n, older.len(), newer.len());
                let more_before = older.len() > before;
                let more_after = newer.len() > after;
                older.truncate(before);
                older.reverse();
                newer.truncate(after);
                older.append(&mut newer);
                Page {
                    messages: older,
                    more_before,
                    more_after,
                    ..empty
                }
            }
        };
        Ok(Some(page))
    }

    /// Up to `take` of `channel`'s messages with a seq below `below`,
    /// newest first (a backward range scan of the primary key).
    async fn older(&self, channel: Uuid, below: i64, take: usize) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT channel_id, id, seq, author_id, kind, key_id, body_ct, body_nonce,
                      body_format,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.messages
               WHERE channel_id = $1 AND seq < $2
               ORDER BY seq DESC
               LIMIT $3"#,
            channel,
            below,
            i64::try_from(take).unwrap_or(i64::MAX)
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
    }

    /// Up to `take` of `channel`'s messages with a seq above `above` and up
    /// to `upto`, oldest first.
    async fn newer(
        &self,
        channel: Uuid,
        above: i64,
        upto: i64,
        take: usize,
    ) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT channel_id, id, seq, author_id, kind, key_id, body_ct, body_nonce,
                      body_format,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.messages
               WHERE channel_id = $1 AND seq > $2 AND seq <= $3
               ORDER BY seq
               LIMIT $4"#,
            channel,
            above,
            upto,
            i64::try_from(take).unwrap_or(i64::MAX)
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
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
        for kind in [Kind::Default, Kind::System] {
            assert_eq!(i16::from(kind.as_byte()), kind.as_db());
        }
    }

    #[test]
    fn an_around_page_is_split_and_a_short_side_gives_its_room_away() {
        // (n, have before, have from the anchor on) → (before, after)
        assert_eq!(around_split(10, 11, 11), (5, 5));
        assert_eq!(
            around_split(9, 10, 10),
            (4, 5),
            "the anchor's side gets the odd one"
        );
        assert_eq!(around_split(10, 2, 11), (2, 8));
        assert_eq!(around_split(10, 11, 1), (9, 1));
        assert_eq!(around_split(10, 3, 4), (3, 4));
        assert_eq!(around_split(1, 5, 5), (0, 1), "the anchor itself");
        assert_eq!(around_split(10, 0, 0), (0, 0));
    }

    #[test]
    fn kinds_round_trip_through_their_codes() {
        for k in [Kind::Default, Kind::System] {
            assert_eq!(Kind::from_db(k.as_db()), k);
        }
        assert_eq!(
            Kind::from_db(1),
            Kind::Default,
            "replies read as default until 7.2"
        );
    }
}
