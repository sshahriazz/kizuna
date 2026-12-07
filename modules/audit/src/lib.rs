//! The audit log (slice 3.5; docs/03 §5.10, docs/02 §9.17): an
//! append-only record of security-relevant events in 16 hash chains.
//!
//! - **Writing** ([`Audit::record`], in the caller's transaction): the
//!   event's stream (by actor) has its head row locked, the event is
//!   hashed onto the head (SHA-256 of the previous hash and the event's
//!   canonical bytes, [`chain`]) and inserted, and the head moves. One
//!   chain takes one event at a time; 16 chains keep that from mattering.
//!   An event from the identity server names its id there
//!   (`external_id`) and is written once.
//! - **Reading** ([`Audit::own_events`]): a person's own events, newest
//!   first, by kind (Security activity); [`Audit::workspace_events`]: a
//!   workspace's log (10.5) by actor, action and time, each entry checked
//!   against its chain as it is read.
//! - **Verifying** ([`Audit::verify`]): every chain read in order and
//!   hashed again; a changed, removed or reordered row breaks it there.
//!
//! The module never knows what an action means: the contract
//! (`kizuna_contract_audit`) keeps the closed list.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub mod chain;
mod dsr;
mod read;
mod read_workspace;

pub use chain::{Broken, Verified};
pub use read::{Cursor, Row};
pub use read_workspace::{Entry, Filter};

/// The number of hash chains.
pub const STREAMS: i16 = 16;

/// Why an audit call failed.
#[derive(Debug)]
pub enum Error {
    Db(sqlx::Error),
    /// Bad input (the caller's mistake), with why.
    Invalid(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(e) => write!(f, "database: {e}"),
            Self::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e)
    }
}

/// Who did it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    Human,
    Agent,
    Bot,
    System,
}

impl ActorKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::Bot => "bot",
            Self::System => "system",
        }
    }
}

/// How it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success = 0,
    Denied = 1,
    Error = 2,
}

/// Where it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Kizuna,
    /// The identity server (read from its event log).
    Idp,
}

impl Source {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kizuna => "kizuna",
            Self::Idp => "idp",
        }
    }
}

/// An event to record.
#[derive(Debug, Clone)]
pub struct NewEvent<'a> {
    /// When it happened, as Postgres reads it (RFC 3339); `None`: now.
    pub occurred_at: Option<&'a str>,
    pub actor: Option<Uuid>,
    pub actor_kind: ActorKind,
    pub workspace: Option<Uuid>,
    pub action: &'a str,
    pub target: Option<(&'a str, Uuid)>,
    pub outcome: Outcome,
    pub source: Source,
    /// The identity server's id for it (written once).
    pub external_id: Option<&'a str>,
    /// Repeats grouped (at least 1).
    pub count: i32,
    /// A JSON object of short facts (never message content).
    pub details: &'a str,
    pub ip: Option<std::net::IpAddr>,
    pub user_agent: Option<&'a str>,
}

impl NewEvent<'_> {
    /// A person's own event at kizuna, now.
    #[must_use]
    pub fn own<'a>(actor: Uuid, action: &'a str, details: &'a str) -> NewEvent<'a> {
        NewEvent {
            occurred_at: None,
            actor: Some(actor),
            actor_kind: ActorKind::Human,
            workspace: None,
            action,
            target: None,
            outcome: Outcome::Success,
            source: Source::Kizuna,
            external_id: None,
            count: 1,
            details,
            ip: None,
            user_agent: None,
        }
    }
}

/// An event written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub id: Uuid,
    pub occurred_at_ms: i64,
    pub stream: i16,
    pub chain_seq: i64,
}

/// The stream an actor's events go to (the system's: 0).
#[must_use]
pub fn stream_of(actor: Option<Uuid>) -> i16 {
    actor.map_or(0, |a| {
        let b = a.as_bytes();
        // The last byte: random in UUIDv7.
        i16::from(b[15]) % STREAMS
    })
}

/// The audit module. Cheap to clone.
#[derive(Clone)]
pub struct Audit {
    pool: PgPool,
}

impl Audit {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Records `event` in the caller's transaction (`conn`). `None`: an
    /// identity server event already written (by its `external_id`).
    ///
    /// # Errors
    /// `Invalid` for a count below 1 or details that aren't a JSON object;
    /// `Db` when the database fails.
    pub async fn record(
        conn: &mut PgConnection,
        event: &NewEvent<'_>,
    ) -> Result<Option<Recorded>, Error> {
        chain::append(conn, event).await
    }

    /// Records `event` in a transaction of its own.
    ///
    /// # Errors
    /// As [`Audit::record`].
    pub async fn record_now(&self, event: &NewEvent<'_>) -> Result<Option<Recorded>, Error> {
        let mut tx = self.pool.begin().await?;
        let done = chain::append(&mut tx, event).await?;
        tx.commit().await?;
        Ok(done)
    }

    /// Where to read the identity server `source`'s log from: as far as it
    /// was read, else `back_days` ago (RFC 3339, UTC).
    ///
    /// # Errors
    /// The database failed.
    pub async fn idp_cursor(&self, source: &str, back_days: i32) -> Result<String, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT COALESCE(
                 (SELECT after FROM audit.idp_cursors WHERE source = $1),
                 to_char((now() - make_interval(days => $2)) AT TIME ZONE 'UTC',
                         'YYYY-MM-DD"T"HH24:MI:SS"Z"')) AS "from!""#,
            source,
            back_days
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// Moves `source`'s cursor to `after`, in the caller's transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_idp_cursor(
        conn: &mut PgConnection,
        source: &str,
        after: &str,
    ) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO audit.idp_cursors (source, after) VALUES ($1, $2)
             ON CONFLICT (source) DO UPDATE SET after = EXCLUDED.after, updated_at = now()",
            source,
            after
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}

/// What partition upkeep did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maintained {
    pub made: i32,
    pub in_default: i64,
}

/// Monthly partitions kept up: [`BACK_MONTHS`] back to [`AHEAD_MONTHS`]
/// ahead.
///
/// # Errors
/// The database failed.
pub async fn maintain(pool: &PgPool) -> Result<Maintained, Error> {
    let row = sqlx::query!(
        r#"SELECT made AS "made!", in_default AS "in_default!" FROM audit.maintain_events($1, $2)"#,
        BACK_MONTHS,
        AHEAD_MONTHS
    )
    .fetch_one(pool)
    .await?;
    Ok(Maintained {
        made: row.made,
        in_default: row.in_default,
    })
}

/// Partitions made before this month (the identity server's recent past).
pub const BACK_MONTHS: i32 = 3;
/// Partitions made ahead.
pub const AHEAD_MONTHS: i32 = 1;

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "audit._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("audit");
    migrator
}

/// Creates or updates the `audit` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM audit._sqlx_migrations WHERE success")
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
    fn streams_spread_by_actor_and_the_system_is_zero() {
        assert_eq!(stream_of(None), 0);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..400 {
            let s = stream_of(Some(Uuid::now_v7()));
            assert!((0..STREAMS).contains(&s));
            seen.insert(s);
        }
        assert_eq!(seen.len(), 16, "every stream is used");
    }
}
