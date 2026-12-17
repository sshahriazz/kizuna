//! Infra (docs/03 §5.12, ADR 033): the one copy of the tables every
//! context shares: the event bus's outbox, cursors and inbox (slice 2.5,
//! [`Outbox`], [`Inbox`]), JetStream consumers' watermarks and resumable
//! backfills (follow-up of 12.2, [`Watermarks`], [`Backfills`]) and
//! **command idempotency** (slice 6.3):
//! `infra.idempotency`, one row per (person, key) a mutating command was
//! sent with.
//!
//! - **First in the command's transaction** ([`claim`]): `INSERT … ON
//!   CONFLICT DO NOTHING RETURNING`. A new key returns [`Claim::New`] and the
//!   command goes ahead; before it commits it stores its result in the
//!   same row ([`record`]; a message send stores the message's address
//!   instead, given to [`claim`]). A key seen before returns the stored
//!   result ([`Claim::Done`]), read in a **new statement**: a concurrent
//!   command with the same key waits on the first one's row and, under
//!   READ COMMITTED, then sees its commit. A command that fails rolls its
//!   row back with everything else, so a retry runs it again.
//! - **A key reused for another command**, or for the same command with
//!   another request (its hash, the caller's to compute), is refused
//!   ([`Error::OtherCommand`], [`Error::OtherRequest`]).
//! - **The fast path** ([`Idempotency::find`]) looks a key up before any
//!   work, so a retry skips checks and key preparation; Postgres, in the
//!   transaction, stays the check.
//! - **Kept 24 hours** ([`RETENTION_HOURS`]), then pruned in batches
//!   ([`Idempotency::prune`]).
//!
//! The command names and what their results mean are the app's; modules
//! never call each other. Queries are checked against the schema at
//! compile time (`sqlx::query!`, metadata in `.sqlx/`).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

mod backfill;
mod inbox;
mod outbox;
pub use backfill::{Backfill, Backfills, Watermarks};
pub use inbox::{INBOX_DAYS, Inbox};
pub use outbox::{Cursor, LAG_COUNT_MAX, Lag, NewEvent, Outbox, Stored};

/// How long a key's result is kept: a retry later than this runs the
/// command again. The apps are told it (`IDEMPOTENCY_WINDOW_HOURS` in the
/// envelope contract; the server checks the two agree).
pub const RETENTION_HOURS: i32 = 24;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The key was used for another command (`first`).
    OtherCommand { first: String },
    /// The key was used for this command with another request.
    OtherRequest,
    /// Postgres failed, or a stored row is broken; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OtherCommand { first } => write!(f, "key already used for {first}"),
            Self::OtherRequest => write!(f, "key already used for another request"),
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

/// One command sent with an idempotency key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request<'a> {
    pub principal: Uuid,
    pub key: Uuid,
    /// The command's type (`messaging.send_message`, …).
    pub command: &'a str,
    /// A hash of the request as received (the app's: SHA-256 over its
    /// type and payload): the same key with another request is refused.
    pub hash: &'a [u8],
}

/// What a command with this key did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It sent this message (read it again for the reply).
    Message { channel: Uuid, message: Uuid },
    /// It answered this (the reply's payload).
    Reply(Vec<u8>),
}

/// The answer to [`claim`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// The key is new: run the command (and [`record`] its result).
    New,
    /// The command ran with this key already.
    Done(Outcome),
}

struct Row {
    command: String,
    request_hash: Vec<u8>,
    channel_id: Option<Uuid>,
    message_id: Option<Uuid>,
    result: Option<Vec<u8>>,
}

impl Row {
    fn outcome(self, asked: &Request<'_>) -> Result<Outcome, Error> {
        if self.command != asked.command {
            return Err(Error::OtherCommand {
                first: self.command,
            });
        }
        if self.request_hash != asked.hash {
            return Err(Error::OtherRequest);
        }
        match (self.channel_id, self.message_id, self.result) {
            (Some(channel), Some(message), _) => Ok(Outcome::Message { channel, message }),
            (_, _, Some(reply)) => Ok(Outcome::Reply(reply)),
            _ => Err(Error::Database(format!(
                "idempotency row of {} without a result",
                asked.command
            ))),
        }
    }
}

async fn stored(conn: &mut PgConnection, asked: &Request<'_>) -> Result<Option<Row>, Error> {
    Ok(sqlx::query_as!(
        Row,
        "SELECT command, request_hash, channel_id, message_id, result FROM infra.idempotency
         WHERE principal_id = $1 AND key = $2",
        asked.principal,
        asked.key
    )
    .fetch_optional(&mut *conn)
    .await?)
}

/// Claims `asked`'s key, first thing in the command's transaction
/// (`conn`). `message`: the (channel, message) a send is about to write,
/// stored as its result.
///
/// # Errors
/// [`Error::OtherCommand`] for a key used by another command,
/// [`Error::OtherRequest`] by another request; [`Error::Database`].
pub async fn claim(
    conn: &mut PgConnection,
    asked: &Request<'_>,
    message: Option<(Uuid, Uuid)>,
) -> Result<Claim, Error> {
    // Twice at most: a row pruned between the conflict and the read is
    // claimed again.
    for _ in 0..2 {
        let new = sqlx::query_scalar!(
            "INSERT INTO infra.idempotency
               (principal_id, key, command, request_hash, channel_id, message_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (principal_id, key) DO NOTHING
             RETURNING key",
            asked.principal,
            asked.key,
            asked.command,
            asked.hash,
            message.map(|(c, _)| c),
            message.map(|(_, m)| m)
        )
        .fetch_optional(&mut *conn)
        .await?;
        if new.is_some() {
            return Ok(Claim::New);
        }
        // A new statement: it sees the first command's commit.
        if let Some(row) = stored(conn, asked).await? {
            return row.outcome(asked).map(Claim::Done);
        }
    }
    Err(Error::Database(
        "idempotency key neither new nor stored".into(),
    ))
}

/// Stores the reply of the command that claimed `asked`'s key, in its
/// transaction (`conn`), before it commits.
///
/// # Errors
/// [`Error::Database`], also when the key wasn't claimed in `conn`.
pub async fn record(
    conn: &mut PgConnection,
    asked: &Request<'_>,
    reply: &[u8],
) -> Result<(), Error> {
    let updated = sqlx::query!(
        "UPDATE infra.idempotency SET result = $3
         WHERE principal_id = $1 AND key = $2 AND command = $4 AND result IS NULL
           AND message_id IS NULL",
        asked.principal,
        asked.key,
        reply,
        asked.command
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if updated == 1 {
        Ok(())
    } else {
        Err(Error::Database(format!(
            "no claimed key to record {} in",
            asked.command
        )))
    }
}

/// Command idempotency outside a transaction: the fast path and the
/// prune. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Idempotency {
    pool: PgPool,
}

impl Idempotency {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// What the command did with `asked`'s key, if it committed already.
    ///
    /// # Errors
    /// [`Error::OtherCommand`] for a key used by another command,
    /// [`Error::OtherRequest`] by another request; [`Error::Database`].
    pub async fn find(&self, asked: &Request<'_>) -> Result<Option<Outcome>, Error> {
        let mut conn = self.pool.acquire().await?;
        stored(&mut conn, asked)
            .await?
            .map(|row| row.outcome(asked))
            .transpose()
    }

    /// The keys `principal`'s message sends that wrote any of `messages`
    /// went with, still kept: (message, key). The apps know their own
    /// sends by them (O7). One read: a probe per message of the sends'
    /// partial index (`idempotency_sent`), past their other keys.
    ///
    /// # Errors
    /// [`Error::Database`].
    pub async fn sent_with(
        &self,
        principal: Uuid,
        messages: &[Uuid],
    ) -> Result<Vec<(Uuid, Uuid)>, Error> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            // One probe of the sends' index per message: a generic plan
            // can't drift to scanning all the person's keys.
            "SELECT m.id AS \"message_id!\", i.key AS \"key!\"
             FROM unnest($2::uuid[]) AS m(id)
             CROSS JOIN LATERAL (SELECT key FROM infra.idempotency
                                 WHERE principal_id = $1 AND message_id = m.id
                                 LIMIT 1) AS i",
            principal,
            messages
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.message_id, r.key)).collect())
    }

    /// Deletes up to `batch` keys older than [`RETENTION_HOURS`], oldest
    /// first; how many went. Rows a command holds are skipped.
    ///
    /// # Errors
    /// [`Error::Database`].
    pub async fn prune(&self, batch: i64) -> Result<u64, Error> {
        Ok(sqlx::query!(
            "DELETE FROM infra.idempotency i
             USING (SELECT principal_id, key FROM infra.idempotency
                    WHERE created_at < now() - make_interval(hours => $1)
                    ORDER BY created_at
                    LIMIT $2
                    FOR UPDATE SKIP LOCKED) old
             WHERE (i.principal_id, i.key) = (old.principal_id, old.key)",
            RETENTION_HOURS,
            batch
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "infra._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("infra");
    migrator
}

/// Creates or updates the `infra` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM infra._sqlx_migrations WHERE success")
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
