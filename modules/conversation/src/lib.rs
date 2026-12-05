//! Conversation (docs/03 §5.4): channels. Slice 4.1 makes a new
//! workspace's #general ([`Conversation::create_general`], in the caller's
//! transaction) and names channels for the workspace list; categories, the
//! channel list and creating channels come with 5.1.
//!
//! Who can see a channel isn't stored here: it is the channel's access list
//! (access). Queries are checked against the schema at compile time
//! (`sqlx::query!`, metadata in `.sqlx/`).

use std::collections::HashMap;

use kizuna_contract_authz::tuple::{self, Tuple};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// The channel every workspace starts with.
pub const GENERAL: &str = "general";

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

/// The channels of one aggregate and their relationships, for the
/// reconcile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelFacts {
    pub tuples: Vec<Tuple>,
    pub channels: Vec<Uuid>,
}

#[derive(Clone)]
pub struct Conversation {
    pool: PgPool,
}

impl Conversation {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Makes `workspace`'s #general (a text channel, first in the list) in
    /// the caller's transaction. Returns its id and its relationship (the
    /// channel's workspace) for the caller's authz outbox write. Who can
    /// see it is access's to write (the base role: viewer and poster).
    ///
    /// # Errors
    /// The database failed.
    pub async fn create_general(
        conn: &mut PgConnection,
        workspace: Uuid,
        by: Uuid,
    ) -> Result<(Uuid, Tuple), Error> {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO conversation.channels (id, workspace_id, kind, name, position, created_by)
             VALUES ($1, $2, 'text', $3, 0, $4)",
            id,
            workspace,
            GENERAL,
            by
        )
        .execute(&mut *conn)
        .await?;
        Ok((
            id,
            tuple::channel_workspace(&id.to_string(), &workspace.to_string()),
        ))
    }

    /// The names of `ids` (those that exist and aren't archived).
    ///
    /// # Errors
    /// The database failed.
    pub async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, Error> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT id, name AS "name!" FROM conversation.channels
               WHERE id = ANY($1) AND archived_at IS NULL AND name IS NOT NULL"#,
            ids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.id, r.name)).collect())
    }

    /// The channels of `workspace` and their relationships (each channel's
    /// workspace), for the reconcile. Threads and DMs join with 5.x and 9.x.
    ///
    /// # Errors
    /// The database failed.
    pub async fn facts(&self, workspace: Uuid) -> Result<ChannelFacts, Error> {
        let ws = workspace.to_string();
        let channels = sqlx::query_scalar!(
            "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND kind <> 'thread'",
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ChannelFacts {
            tuples: channels
                .iter()
                .map(|c| tuple::channel_workspace(&c.to_string(), &ws))
                .collect(),
            channels,
        })
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "conversation._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("conversation");
    migrator
}

/// Creates or updates the `conversation` schema. Run as the schema's owner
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
    let applied: Vec<i64> = match sqlx::query_scalar!(
        "SELECT version FROM conversation._sqlx_migrations WHERE success"
    )
    .fetch_all(pool)
    .await
    {
        Ok(versions) => versions,
        // 42P01 undefined_table, 3F000 invalid_schema_name: nothing applied yet.
        Err(sqlx::Error::Database(e)) if matches!(e.code().as_deref(), Some("42P01" | "3F000")) => {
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
