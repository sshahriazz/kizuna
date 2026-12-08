//! Read state (docs/03 §5.6; ADR 036), slice 8.3: where each person has
//! read each conversation, their direct mention counts, and mute.
//!
//! - **Unread is new messages only:** the app compares a channel's
//!   `last_message_seq` (messaging) with `last_read_seq` here. No row means
//!   "read up to when I joined" (the app works that position out), so a new
//!   member writes nothing per channel.
//! - **Marks only move forward** ([`ReadStates::mark`]): a batch in one
//!   statement; a mark at or behind the stored one changes nothing. A
//!   mention newer than the mark survives it.
//! - **Direct mentions and replies** are counted in the sender's
//!   transaction ([`ReadStates::count_mentions`]), only while still unread
//!   (`last_read_seq < seq`), so a late count for a message already read is
//!   dropped. `@channel` and role mentions are never written here: the app
//!   counts them when read.
//! - **The inbox** ([`notifications`], 13.1): mentions, replies and
//!   reactions, written with what caused them.
//! - **Mute** ([`prefs`]) per channel, workspace or everywhere, until a time
//!   or until unmuted.
//!
//! Who may read or mark which conversation is the app's to check; modules
//! never call each other. Queries are checked against the schema at compile
//! time (`sqlx::query!`, metadata in `.sqlx/`).

use std::collections::HashMap;

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub mod digests;
mod dsr;
mod erase;
pub mod held;
pub mod levels;
pub mod notifications;
pub mod prefs;

pub use digests::{Digest, Due, UnreadMention};
pub use held::{DndEnded, HeldIn, Window};
pub use levels::{Hush, Level, Schedule};
pub use notifications::{Kind as NotificationKind, Notification, Which};
pub use prefs::{Muted, Pref, Scope};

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

/// Where a person is in one conversation, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadState {
    pub channel_id: Uuid,
    pub workspace_id: Option<Uuid>,
    /// `None`: read up to when they joined.
    pub last_read_seq: Option<i64>,
    pub last_read_message_id: Option<Uuid>,
    /// Direct mentions and replies not read yet.
    pub mention_count: i32,
    /// The seq of the newest one counted.
    pub last_mention_seq: i64,
}

/// Read up to `seq` (message `message_id`) in `channel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub channel: Uuid,
    pub workspace: Option<Uuid>,
    pub seq: i64,
    pub message_id: Option<Uuid>,
}

#[derive(Clone)]
pub struct ReadStates {
    pool: PgPool,
}

impl ReadStates {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// `principal`'s stored states for those of `channels` that have one.
    /// One query on the primary key.
    ///
    /// # Errors
    /// The database failed.
    pub async fn states(
        &self,
        principal: Uuid,
        channels: &[Uuid],
    ) -> Result<Vec<ReadState>, Error> {
        if channels.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as!(
            ReadState,
            "SELECT channel_id, workspace_id, last_read_seq, last_read_message_id, mention_count,
                    last_mention_seq
             FROM readstate.read_states
             WHERE principal_id = $1 AND channel_id = ANY($2)",
            principal,
            channels
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Moves `principal`'s read positions forward to `marks` in one
    /// statement (several marks of one channel: the furthest). A mark at or
    /// behind the stored position changes nothing; the mention count is
    /// cleared unless a mention newer than the mark was counted. Returns
    /// the states that moved.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mark(&self, principal: Uuid, marks: &[Mark]) -> Result<Vec<ReadState>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::mark_in(&mut conn, principal, marks).await
    }

    /// [`ReadStates::mark`] in the caller's transaction (`conn`): a joiner
    /// has read their own "joined" message.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mark_in(
        conn: &mut PgConnection,
        principal: Uuid,
        marks: &[Mark],
    ) -> Result<Vec<ReadState>, Error> {
        let mut furthest: HashMap<Uuid, Mark> = HashMap::new();
        for m in marks {
            let e = furthest.entry(m.channel).or_insert(*m);
            if m.seq > e.seq {
                *e = *m;
            }
        }
        if furthest.is_empty() {
            return Ok(Vec::new());
        }
        let n = furthest.len();
        let (mut channels, mut workspaces, mut seqs, mut ids) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for m in furthest.into_values() {
            channels.push(m.channel);
            workspaces.push(m.workspace);
            seqs.push(m.seq);
            ids.push(m.message_id);
        }
        Ok(sqlx::query_as!(
            ReadState,
            r#"INSERT INTO readstate.read_states AS r
                 (principal_id, channel_id, workspace_id, last_read_seq, last_read_message_id)
               SELECT $1, m.channel, m.workspace, m.seq, m.message_id
               FROM unnest($2::uuid[], $3::uuid[], $4::bigint[], $5::uuid[])
                 AS m(channel, workspace, seq, message_id)
               ON CONFLICT (principal_id, channel_id) DO UPDATE
                 SET last_read_seq        = EXCLUDED.last_read_seq,
                     last_read_message_id = EXCLUDED.last_read_message_id,
                     workspace_id         = COALESCE(r.workspace_id, EXCLUDED.workspace_id),
                     mention_count        = CASE WHEN r.last_mention_seq <= EXCLUDED.last_read_seq
                                                 THEN 0 ELSE r.mention_count END,
                     updated_at           = now()
                 WHERE r.last_read_seq IS NULL OR r.last_read_seq < EXCLUDED.last_read_seq
               RETURNING channel_id AS "channel_id!", workspace_id, last_read_seq,
                         last_read_message_id, mention_count AS "mention_count!",
                         last_mention_seq AS "last_mention_seq!""#,
            principal,
            &channels,
            &workspaces as &[Option<Uuid>],
            &seqs,
            &ids as &[Option<Uuid>]
        )
        .fetch_all(&mut *conn)
        .await?)
    }

    /// In the sender's transaction (`conn`): message `seq` of `channel`
    /// mentions (or replies to) each of `people` directly; each count goes
    /// up by one if they haven't read past it. Returns the states that
    /// changed (to tell their sessions).
    ///
    /// # Errors
    /// The database failed.
    pub async fn count_mentions(
        conn: &mut PgConnection,
        people: &[Uuid],
        (channel, workspace): (Uuid, Option<Uuid>),
        seq: i64,
    ) -> Result<Vec<(Uuid, ReadState)>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"INSERT INTO readstate.read_states AS r
                 (principal_id, channel_id, workspace_id, mention_count, last_mention_seq)
               SELECT p, $2, $3, 1, $4 FROM unnest($1::uuid[]) AS p
               ON CONFLICT (principal_id, channel_id) DO UPDATE
                 SET mention_count    = r.mention_count + 1,
                     last_mention_seq = GREATEST(r.last_mention_seq, EXCLUDED.last_mention_seq),
                     updated_at       = now()
                 WHERE r.last_read_seq IS NULL OR r.last_read_seq < EXCLUDED.last_mention_seq
               RETURNING principal_id, channel_id, workspace_id, last_read_seq,
                         last_read_message_id, mention_count, last_mention_seq"#,
            people,
            channel,
            workspace,
            seq
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.principal_id,
                    ReadState {
                        channel_id: r.channel_id,
                        workspace_id: r.workspace_id,
                        last_read_seq: r.last_read_seq,
                        last_read_message_id: r.last_read_message_id,
                        mention_count: r.mention_count,
                        last_mention_seq: r.last_mention_seq,
                    },
                )
            })
            .collect())
    }
}

impl ReadStates {
    /// In the deleting transaction (`conn`, 7.1): message `seq` of
    /// `channel`, counted for each of `people`, was deleted; each count
    /// goes down by one if they haven't read past it (never below zero).
    /// Returns the states that changed.
    ///
    /// # Errors
    /// The database failed.
    pub async fn uncount_mentions(
        conn: &mut PgConnection,
        people: &[Uuid],
        channel: Uuid,
        seq: i64,
    ) -> Result<Vec<(Uuid, ReadState)>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"UPDATE readstate.read_states r
               SET mention_count = r.mention_count - 1, updated_at = now()
               WHERE r.principal_id = ANY($1) AND r.channel_id = $2
                 AND r.mention_count > 0
                 AND (r.last_read_seq IS NULL OR r.last_read_seq < $3)
               RETURNING principal_id, channel_id, workspace_id, last_read_seq,
                         last_read_message_id, mention_count, last_mention_seq"#,
            people,
            channel,
            seq
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.principal_id,
                    ReadState {
                        channel_id: r.channel_id,
                        workspace_id: r.workspace_id,
                        last_read_seq: r.last_read_seq,
                        last_read_message_id: r.last_read_message_id,
                        mention_count: r.mention_count,
                        last_mention_seq: r.last_mention_seq,
                    },
                )
            })
            .collect())
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "readstate._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("readstate");
    migrator
}

/// Creates or updates the `readstate` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM readstate._sqlx_migrations WHERE success")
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
