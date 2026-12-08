//! Conversation (docs/03 §5.4): channels and categories.
//!
//! - A new workspace starts from its kind's template
//!   ([`Conversation::create_defaults`], in the caller's transaction): a
//!   team's #general and #random with no categories, or a community's
//!   "Information" (#rules, #announcements) and "Text channels" (#general)
//!   (`kizuna_contract_conversation::{TEAM_CHANNELS, COMMUNITY_CATEGORIES}`;
//!   docs/design/workspace-kinds.md). Templates apply to new workspaces
//!   only.
//! - [`Conversation::create_channel`] (in the caller's transaction, with
//!   the channel's access) and [`Conversation::create_category`] (slice
//!   5.1); [`Conversation::categories`] and [`Conversation::channels`] list
//!   them in order.
//! - [`Conversation::names`] names channels for the workspace list;
//!   [`Conversation::facts`] gives the reconcile each channel's workspace;
//!   [`Conversation::places`] says where channels are: a workspace, or a
//!   DM and its people (slices 6.1, 9.1).
//! - DMs (9.1, `dms`): [`Conversation::open_dm_in`] (one per pair) and
//!   [`Conversation::dms_of`].
//! - Joined and hidden channels (5.2, `joining`): what a person's sidebar
//!   lists ([`Conversation::join_all_in`], [`Conversation::hide`]).
//! - A channel's settings (5.3, `settings`): [`Conversation::update_in`]
//!   (name, topic), [`Conversation::move_in`], [`Conversation::archive_in`].
//!
//! Who can see or post in a channel isn't stored here: it is the channel's
//! access list (access). Who may create one is the app's to check. Queries
//! are checked against the schema at compile time (`sqlx::query!`,
//! metadata in `.sqlx/`).

use std::collections::HashMap;

mod dms;
mod dsr;
mod follows;
mod forum_order;
mod forums;
mod group_dms;
mod joining;
mod search;
mod settings;
mod threads;
pub use dms::{Dm, Located, Opened, Place};
pub use follows::Followed;
pub use forum_order::{PostAt, PostOrder};
pub use forums::{ForumError, NewPost, Post, PostChange, Tag, WantedTag};
pub use group_dms::Added;
pub use settings::{Placed, arrange};
pub use threads::{NewThread, Parent, Thread};

use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_conversation::{
    COMMUNITY_CATEGORIES, COMMUNITY_PRIVATE, ChannelKind, Posters, TEAM_CHANNELS,
};
use kizuna_contract_directory::Kind;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// The channel new members land in: #general in both templates.
pub const GENERAL: &str = kizuna_contract_conversation::GENERAL;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The name is in use in the workspace (a live channel, or a category
    /// whatever its case).
    NameTaken,
    /// The category isn't one of the workspace's.
    NoSuchCategory,
    /// Postgres failed; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NameTaken => f.write_str("name taken"),
            Self::NoSuchCategory => f.write_str("no such category"),
            Self::Database(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::Database(d) if d.is_unique_violation() => Self::NameTaken,
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => Self::NoSuchCategory,
            _ => Self::Database(e.to_string()),
        }
    }
}

/// The channels of one aggregate and their relationships, for the
/// reconcile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelFacts {
    pub tuples: Vec<Tuple>,
    pub channels: Vec<Uuid>,
}

/// A shared, ordered group of channels in a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub position: i32,
}

/// A channel of a workspace (not a thread or a DM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: ChannelKind,
    pub category_id: Option<Uuid>,
    pub name: String,
    /// Empty: none.
    pub topic: String,
    pub position: i32,
    pub created_by: Uuid,
    pub created_at_ms: i64,
    /// Slow mode (10.4): seconds each person waits between messages; 0
    /// off.
    pub slowmode_seconds: i32,
}

/// What a template made ([`Conversation::create_defaults`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    /// #general: where new members land (the workspace's default channel).
    pub general: Uuid,
    /// Every channel made, in order, with who may post in it; access
    /// writes their access lists from this.
    pub channels: Vec<(Uuid, Posters)>,
    /// Each channel's workspace relationship, for the caller's authz
    /// outbox write.
    pub tuples: Vec<Tuple>,
}

/// What [`Conversation::create_channel`] is asked to make; checked by the
/// caller (name rules, offered kinds, topic length).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewChannel<'a> {
    pub workspace: Uuid,
    pub name: &'a str,
    pub kind: ChannelKind,
    pub category: Option<Uuid>,
    /// Empty: none.
    pub topic: &'a str,
    pub by: Uuid,
}

#[derive(Clone)]
pub struct Conversation {
    pool: PgPool,
}

async fn insert_category(
    conn: &mut PgConnection,
    workspace: Uuid,
    name: &str,
    position: i32,
) -> Result<Uuid, Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO conversation.categories (id, workspace_id, name, position)
         VALUES ($1, $2, $3, $4)",
        id,
        workspace,
        name,
        position
    )
    .execute(&mut *conn)
    .await?;
    Ok(id)
}

/// One text channel of a template.
async fn insert_template_channel(
    conn: &mut PgConnection,
    workspace: Uuid,
    category: Option<Uuid>,
    name: &str,
    position: i32,
    by: Uuid,
) -> Result<Uuid, Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO conversation.channels
           (id, workspace_id, kind, category_id, name, position, created_by)
         VALUES ($1, $2, 'text', $3, $4, $5, $6)",
        id,
        workspace,
        category,
        name,
        position,
        by
    )
    .execute(&mut *conn)
    .await?;
    Ok(id)
}

fn position(i: usize) -> i32 {
    i32::try_from(i).unwrap_or(i32::MAX)
}

impl Conversation {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Makes `workspace`'s starting channels (and a community's categories)
    /// from `kind`'s template, in the caller's transaction, positions in
    /// the template's order. Who can see and post in them is access's to
    /// write, from [`Defaults::channels`].
    ///
    /// # Errors
    /// The database failed.
    pub async fn create_defaults(
        conn: &mut PgConnection,
        workspace: Uuid,
        kind: Kind,
        by: Uuid,
    ) -> Result<Defaults, Error> {
        let mut channels = Vec::new();
        let mut general = None;
        let mut add = |id: Uuid, name: &str, posters: Posters| {
            if name == GENERAL {
                general = Some(id);
            }
            channels.push((id, posters));
        };
        match kind {
            Kind::Community => {
                for (c, (category_name, list)) in COMMUNITY_CATEGORIES.iter().enumerate() {
                    let category =
                        insert_category(&mut *conn, workspace, category_name, position(c)).await?;
                    let (private_in, private) = COMMUNITY_PRIVATE;
                    let extra = (*category_name == private_in).then_some(&private);
                    for (i, (name, posters)) in list.iter().chain(extra).enumerate() {
                        let id = insert_template_channel(
                            &mut *conn,
                            workspace,
                            Some(category),
                            name,
                            position(i),
                            by,
                        )
                        .await?;
                        add(id, name, *posters);
                    }
                }
            }
            Kind::Team | Kind::Unspecified => {
                for (i, (name, posters)) in TEAM_CHANNELS.iter().enumerate() {
                    let id =
                        insert_template_channel(&mut *conn, workspace, None, name, position(i), by)
                            .await?;
                    add(id, name, *posters);
                }
            }
        }
        let general =
            general.ok_or_else(|| Error::Database("the template has no #general".into()))?;
        let ws = workspace.to_string();
        let tuples = channels
            .iter()
            .map(|(id, _)| tuple::channel_workspace(&id.to_string(), &ws))
            .collect();
        Ok(Defaults {
            general,
            channels,
            tuples,
        })
    }

    /// Makes a channel at the end of its category (or of the uncategorised
    /// channels), in the caller's transaction. Returns it and its
    /// relationship (the channel's workspace) for the caller's authz outbox
    /// write; its access is access's to write.
    ///
    /// # Errors
    /// [`Error::NameTaken`]; [`Error::NoSuchCategory`] for a category of
    /// another workspace (or none); the database failed.
    pub async fn create_channel(
        conn: &mut PgConnection,
        new: &NewChannel<'_>,
    ) -> Result<(Channel, Tuple), Error> {
        if let Some(category) = new.category {
            let ours = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM conversation.categories
                    WHERE id = $1 AND workspace_id = $2) AS "ours!""#,
                category,
                new.workspace
            )
            .fetch_one(&mut *conn)
            .await?;
            if !ours {
                return Err(Error::NoSuchCategory);
            }
        }
        let taken = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM conversation.channels
                WHERE workspace_id = $1 AND name = $2
                  AND archived_at IS NULL AND kind <> 'thread') AS "taken!""#,
            new.workspace,
            new.name
        )
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            return Err(Error::NameTaken);
        }
        let id = Uuid::now_v7();
        let topic = (!new.topic.is_empty()).then_some(new.topic);
        // Two at once may share a position: ties go by id.
        let made = sqlx::query!(
            r#"INSERT INTO conversation.channels
                 (id, workspace_id, kind, category_id, name, topic, position, created_by)
               SELECT $1, $2, $3, $4, $5, $6,
                      coalesce(max(position) + 1, 0), $7
               FROM conversation.channels
               WHERE workspace_id = $2 AND category_id IS NOT DISTINCT FROM $4
                 AND archived_at IS NULL AND kind <> 'thread'
               RETURNING position,
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
            id,
            new.workspace,
            new.kind.as_db(),
            new.category,
            new.name,
            topic,
            new.by
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok((
            Channel {
                id,
                workspace_id: new.workspace,
                kind: ChannelKind::from_db(new.kind.as_db()),
                category_id: new.category,
                name: new.name.to_owned(),
                topic: new.topic.to_owned(),
                position: made.position,
                created_by: new.by,
                created_at_ms: made.created_ms,
                slowmode_seconds: 0,
            },
            tuple::channel_workspace(&id.to_string(), &new.workspace.to_string()),
        ))
    }

    /// Makes a category at the end of `workspace`'s. `name` is checked by
    /// the caller (`kizuna_contract_conversation::category_name`).
    ///
    /// # Errors
    /// [`Error::NameTaken`] (whatever its case); the database failed.
    pub async fn create_category(&self, workspace: Uuid, name: &str) -> Result<Category, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::create_category_in(&mut conn, workspace, name).await
    }

    /// The same, in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// [`Error::NameTaken`] (whatever its case); the database failed.
    pub async fn create_category_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        name: &str,
    ) -> Result<Category, Error> {
        let id = Uuid::now_v7();
        let position = sqlx::query_scalar!(
            r#"INSERT INTO conversation.categories (id, workspace_id, name, position)
               SELECT $1, $2, $3, coalesce(max(position) + 1, 0)
               FROM conversation.categories WHERE workspace_id = $2
               RETURNING position"#,
            id,
            workspace,
            name
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Category {
            id,
            workspace_id: workspace,
            name: name.to_owned(),
            position,
        })
    }

    /// `workspace`'s categories in order.
    ///
    /// # Errors
    /// The database failed.
    pub async fn categories(&self, workspace: Uuid) -> Result<Vec<Category>, Error> {
        let rows = sqlx::query!(
            "SELECT id, name, position FROM conversation.categories
             WHERE workspace_id = $1 ORDER BY position, id",
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Category {
                id: r.id,
                workspace_id: workspace,
                name: r.name,
                position: r.position,
            })
            .collect())
    }

    /// `workspace`'s live channels (not archived; no threads or DMs) in
    /// order: uncategorised first, then by category, then position. Who
    /// may see each is the caller's to check.
    ///
    /// # Errors
    /// The database failed.
    pub async fn channels(&self, workspace: Uuid) -> Result<Vec<Channel>, Error> {
        let rows = sqlx::query!(
            r#"SELECT ch.id, ch.kind, ch.category_id, ch.name AS "name!",
                      coalesce(ch.topic, '') AS "topic!", ch.position, ch.created_by,
                      (extract(epoch FROM ch.created_at) * 1000)::bigint AS "created_ms!",
                      ch.slowmode_seconds
               FROM conversation.channels ch
               LEFT JOIN conversation.categories c ON c.id = ch.category_id
               WHERE ch.workspace_id = $1 AND ch.archived_at IS NULL
                 AND ch.kind IN ('text', 'announcement', 'forum') AND ch.name IS NOT NULL
               ORDER BY c.id IS NOT NULL, c.position, c.id, ch.position, ch.id"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Channel {
                id: r.id,
                workspace_id: workspace,
                kind: ChannelKind::from_db(&r.kind),
                category_id: r.category_id,
                name: r.name,
                topic: r.topic,
                position: r.position,
                created_by: r.created_by,
                created_at_ms: r.created_ms,
                slowmode_seconds: r.slowmode_seconds,
            })
            .collect())
    }

    /// How many channels `workspace` has, not archived (threads aren't
    /// counted): Overview's number (4.6). One range of the sidebar's index.
    ///
    /// # Errors
    /// The database failed.
    pub async fn channel_count(&self, workspace: Uuid) -> Result<i64, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM conversation.channels
               WHERE workspace_id = $1 AND archived_at IS NULL AND kind <> 'thread'"#,
            workspace
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// The names of `ids` (those that exist and aren't archived).
    ///
    /// # Errors
    /// The database failed.
    pub async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::names_in(&mut conn, ids).await
    }

    /// The same, in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn names_in(
        conn: &mut PgConnection,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, Error> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT id, name AS "name!" FROM conversation.channels
               WHERE id = ANY($1) AND archived_at IS NULL AND name IS NOT NULL"#,
            ids
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows.into_iter().map(|r| (r.id, r.name)).collect())
    }

    /// The channels of `workspace` and their relationships (each channel's
    /// workspace), for the reconcile: the template's and every one created
    /// since, archived ones included (their access stays until deleted).
    /// Threads and DMs join with 9.x.
    ///
    /// # Errors
    /// The database failed.
    pub async fn facts(&self, workspace: Uuid) -> Result<ChannelFacts, Error> {
        let ws = workspace.to_string();
        let channels = sqlx::query_scalar!(
            "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND kind <> 'thread'
             ORDER BY id",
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
