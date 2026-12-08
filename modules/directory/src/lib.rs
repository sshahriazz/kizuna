//! Directory (slice 4.1; docs/03 §5.2): workspaces and who is in them.
//!
//! - [`Directory::create`] writes a workspace and its owner's membership in
//!   the caller's transaction: making a workspace also makes its #general
//!   (conversation) and default roles (access), and the app commits them
//!   together with their relationship changes ([`Directory::create`]
//!   returns the owner and member facts for the authz outbox).
//! - [`Directory::my_workspaces`] lists a person's workspaces, in the
//!   order they put them in ([`Directory::reorder`], slice 4.4).
//! - [`Directory::facts`] reads owners and members back for the reconcile.
//! - [`Directory::membership`] and [`Directory::members`] answer who is in
//!   a workspace (slice 5.1: who may fetch its channels, and who hears a
//!   new one); [`Directory::co_members`] who shares one with someone
//!   (slice 6.1: whose profiles they may see).
//!
//! A workspace's settings (`directory.workspaces.settings`, JSONB) hold
//! `default_channel_id`, from slice 5.1 `visibility` and `channel_list`,
//! from 4.6 `description` and `icon_colour` (docs/design/workspace-kinds.md),
//! and from 4.8's follow-up a community's `category` and `language`. Workspaces made before
//! 5.1 have neither; they read as their kind's starting values.
//! - Invites (slice 4.2): see [`invites`](crate::Invite).
//! - Leaving and kicks (slice 4.5): [`Directory::leave_in`].
//! - Personal invites (slice 4.7): [`Directory::invite_person_in`],
//!   [`Directory::my_invites`], [`Directory::decline`].
//! - Settings and ownership (slice 4.6): [`Directory::update_in`],
//!   [`Directory::transfer_in`].
//! - Discover and open join (slice 4.8): [`Directory::discover`],
//!   [`Directory::join_listed_in`], [`Directory::set_discover_hidden_in`].
//!
//! The owner is a person, not a role. Queries are checked against the
//! schema at compile time (`sqlx::query!`, metadata in `.sqlx/`).

mod discover;
mod dsr;
mod invites;
mod leave;
mod owned;
mod personal;
mod rail;
mod settings;
pub use discover::{Hidden, Listed, Listing, Search};
pub use invites::{AcceptError, Accepted, Invite, NewInvite, Preview};
pub use leave::Gone;
pub use personal::PersonalInvite;
pub use settings::Changes;

use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_directory::{Category, Kind, Visibility, slug_base};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not allowed as asked; the message is safe to show.
    Invalid(String),
    /// Postgres failed; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(why) => f.write_str(why),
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

/// A workspace as one of its members sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub kind: Kind,
    pub owner_id: Uuid,
    /// Where new members land (#general when it is made).
    pub default_channel_id: Option<Uuid>,
    pub member_count: i32,
    pub created_at_ms: i64,
    /// When the member asking joined.
    pub joined_at_ms: i64,
    /// Who may get in: the stored setting, else the kind's default.
    pub visibility: Visibility,
    /// How the sidebar lists channels (`joined`, `all`) as stored; `None`
    /// for a workspace made before slice 5.1 (the kind's default applies).
    pub channel_list: Option<String>,
    /// What it is for (4.6); empty: not given.
    pub description: String,
    /// The icon's colour in the palette (4.6); `None`: the default.
    pub icon_colour: Option<i32>,
    /// A team's default channels (5.2): newcomers are put in them.
    pub default_channel_ids: Vec<Uuid>,
    /// Its admins turned link cards off (11.3).
    pub link_cards_off: bool,
    /// Its uploaded icon (11.5): a picture in media.
    pub icon_id: Option<Uuid>,
    /// A community's category (follow-up of 4.8); unspecified: not given.
    pub category: Category,
    /// A community's primary language, a BCP 47 tag (follow-up of 4.8);
    /// empty: not given.
    pub language: String,
}

/// The stored visibility, else where `kind` starts.
fn visibility(stored: Option<&str>, kind: Kind) -> Visibility {
    stored.map_or_else(
        || Visibility::default_for(kind),
        |v| Visibility::from_db(Some(v)),
    )
}

/// What [`Directory::create`] is asked to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorkspace<'a> {
    pub id: Uuid,
    /// Already checked ([`kizuna_contract_directory::workspace_name`]).
    pub name: &'a str,
    pub kind: Kind,
    pub owner: Uuid,
    pub default_channel: Uuid,
    pub data_region: &'a str,
    /// Stored in the settings (`visibility`).
    pub visibility: Visibility,
    /// Stored in the settings (`channel_list`: `joined` or `all`); the
    /// conversation contract's to name.
    pub channel_list: &'a str,
}

/// How many "-2", "-3"… a slug tries before a random ending.
const SLUG_TRIES: u32 = 20;

/// An active member, as the member list shows the membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRow {
    pub principal_id: Uuid,
    pub nickname: Option<String>,
    pub joined_at_ms: i64,
}

#[derive(Clone)]
pub struct Directory {
    pool: PgPool,
}

impl Directory {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Writes the workspace and its owner as its first member, in the
    /// caller's transaction. Returns the workspace and its directory facts
    /// (owner and member) for the caller's authz outbox write.
    ///
    /// # Errors
    /// The database failed.
    pub async fn create(
        conn: &mut PgConnection,
        new: &NewWorkspace<'_>,
    ) -> Result<(Workspace, Vec<Tuple>), Error> {
        let base = slug_base(new.name).unwrap_or_else(|| "workspace".to_owned());
        let mut made = None;
        for n in 1..=SLUG_TRIES + 1 {
            let slug = match n {
                1 => base.clone(),
                n if n <= SLUG_TRIES => format!("{base}-{n}"),
                _ => format!("{base}-{}", &new.id.simple().to_string()[26..]),
            };
            made = sqlx::query!(
                r#"INSERT INTO directory.workspaces
                     (id, slug, name, kind, owner_id, data_region, settings, member_count)
                   VALUES ($1, $2, $3, $4, $5, $6,
                           jsonb_build_object('default_channel_id', $7::uuid,
                                              'visibility', $8::text,
                                              'channel_list', $9::text),
                           1)
                   ON CONFLICT (slug) DO NOTHING
                   RETURNING slug, (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
                new.id,
                slug,
                new.name,
                new.kind.as_db(),
                new.owner,
                new.data_region,
                new.default_channel,
                new.visibility.as_db(),
                new.channel_list
            )
            .fetch_optional(&mut *conn)
            .await?;
            if made.is_some() {
                break;
            }
        }
        let made = made.ok_or_else(|| Error::Database("no free slug".into()))?;
        let joined = sqlx::query_scalar!(
            r#"INSERT INTO directory.members (workspace_id, principal_id)
               VALUES ($1, $2)
               RETURNING (extract(epoch FROM joined_at) * 1000)::bigint AS "joined_ms!""#,
            new.id,
            new.owner
        )
        .fetch_one(&mut *conn)
        .await?;
        let (ws, owner) = (new.id.to_string(), new.owner.to_string());
        let facts = vec![tuple::owner(&ws, &owner), tuple::member(&ws, &owner)];
        Ok((
            Workspace {
                id: new.id,
                slug: made.slug,
                name: new.name.to_owned(),
                kind: new.kind,
                owner_id: new.owner,
                default_channel_id: Some(new.default_channel),
                member_count: 1,
                created_at_ms: made.created_ms,
                joined_at_ms: joined,
                visibility: new.visibility,
                channel_list: Some(new.channel_list.to_owned()),
                description: String::new(),
                icon_colour: None,
                default_channel_ids: Vec::new(),
                link_cards_off: false,
                icon_id: None,
                category: Category::Unspecified,
                language: String::new(),
            },
            facts,
        ))
    }

    /// Every workspace `principal` is an active member of, in their rail
    /// order (4.4: those they placed, then the rest, oldest membership
    /// first).
    ///
    /// # Errors
    /// The database failed.
    pub async fn my_workspaces(&self, principal: Uuid) -> Result<Vec<Workspace>, Error> {
        let rows = sqlx::query!(
            r#"SELECT w.id, w.slug, w.name, w.kind, w.owner_id, w.member_count,
                      (w.settings ->> 'default_channel_id')::uuid AS default_channel_id,
                      w.settings ->> 'visibility' AS visibility,
                      w.settings ->> 'channel_list' AS channel_list,
                      w.settings ->> 'description' AS description,
                      (w.settings ->> 'icon_colour')::int AS icon_colour,
                      ARRAY(SELECT jsonb_array_elements_text(
                              coalesce(w.settings -> 'default_channel_ids', '[]'))::uuid)
                        AS "default_channel_ids!",
                      coalesce((w.settings ->> 'link_cards_off')::bool, false)
                        AS "link_cards_off!",
                      w.icon_asset_id,
                      w.settings ->> 'category' AS category,
                      w.settings ->> 'language' AS language,
                      (extract(epoch FROM w.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.joined_at) * 1000)::bigint AS "joined_ms!"
               FROM directory.members m
               JOIN directory.workspaces w ON w.id = m.workspace_id
               WHERE m.principal_id = $1 AND m.status = 'active' AND w.deleted_at IS NULL
               ORDER BY m.rail_position NULLS LAST, m.joined_at, w.id"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let kind = Kind::from_db(&r.kind);
                Workspace {
                    id: r.id,
                    slug: r.slug,
                    name: r.name,
                    kind,
                    owner_id: r.owner_id,
                    default_channel_id: r.default_channel_id,
                    member_count: r.member_count,
                    created_at_ms: r.created_ms,
                    joined_at_ms: r.joined_ms,
                    visibility: visibility(r.visibility.as_deref(), kind),
                    channel_list: r.channel_list,
                    description: r.description.unwrap_or_default(),
                    icon_colour: r.icon_colour,
                    default_channel_ids: r.default_channel_ids,
                    link_cards_off: r.link_cards_off,
                    icon_id: r.icon_asset_id,
                    category: Category::from_db(r.category.as_deref()),
                    language: r.language.unwrap_or_default(),
                }
            })
            .collect())
    }

    /// How many workspaces `principal` owns (not deleted).
    ///
    /// # Errors
    /// The database failed.
    pub async fn owned(&self, principal: Uuid) -> Result<i64, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM directory.workspaces
               WHERE owner_id = $1 AND deleted_at IS NULL"#,
            principal
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// `workspace` as `principal` sees it, when they are an active member
    /// of it (and it isn't deleted); `None` otherwise.
    ///
    /// # Errors
    /// The database failed.
    pub async fn membership(
        &self,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<Workspace>, Error> {
        let mut conn = self.pool.acquire().await?;
        Ok(invites::member_view(&mut conn, workspace, principal).await?)
    }

    /// The active members of `workspace` (who hears what happens there).
    /// One query; a workspace's members fit in memory at this size.
    ///
    /// # Errors
    /// The database failed.
    pub async fn members(&self, workspace: Uuid) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT principal_id FROM directory.members
             WHERE workspace_id = $1 AND status = 'active'
             ORDER BY principal_id",
            workspace
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The active members of `workspace` with what the member list shows
    /// of their membership (slice 7.4: the `@` picker). One index range
    /// scan (`members_active_by_ws`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn member_rows(&self, workspace: Uuid) -> Result<Vec<MemberRow>, Error> {
        Ok(sqlx::query_as!(
            MemberRow,
            r#"SELECT principal_id, nickname,
                      (extract(epoch FROM joined_at) * 1000)::bigint AS "joined_at_ms!"
               FROM directory.members
               WHERE workspace_id = $1 AND status = 'active'"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Which of `people` are active members of `workspace` (slice 6.1: who
    /// of those connected may hear a channel's messages).
    ///
    /// # Errors
    /// The database failed.
    pub async fn members_among(
        &self,
        workspace: Uuid,
        people: &[Uuid],
    ) -> Result<Vec<Uuid>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            "SELECT principal_id FROM directory.members
             WHERE workspace_id = $1 AND status = 'active' AND principal_id = ANY($2)
             ORDER BY principal_id",
            workspace,
            people
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Which of `people` share at least one workspace with `principal`
    /// (both active members, the workspace not deleted), and `principal`
    /// itself if asked: whose profile they may see (slice 6.1).
    ///
    /// # Errors
    /// The database failed.
    pub async fn co_members(&self, principal: Uuid, people: &[Uuid]) -> Result<Vec<Uuid>, Error> {
        self.co_members_except(principal, people, &[]).await
    }

    /// [`Directory::co_members`] counting only the workspaces not in
    /// `except` (10.6: those where `principal` hasn't agreed to the rules
    /// yet don't let them open DMs).
    ///
    /// # Errors
    /// The database failed.
    pub async fn co_members_except(
        &self,
        principal: Uuid,
        people: &[Uuid],
        except: &[Uuid],
    ) -> Result<Vec<Uuid>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT o.principal_id
               FROM directory.members m
               JOIN directory.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL
               JOIN directory.members o ON o.workspace_id = m.workspace_id AND o.status = 'active'
               WHERE m.principal_id = $1 AND m.status = 'active' AND o.principal_id = ANY($2)
                 AND m.workspace_id <> ALL($3)"#,
            principal,
            people,
            except
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .chain(people.contains(&principal).then_some(principal))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect())
    }

    /// Every workspace (not deleted) and its kind, oldest first: for
    /// one-off steps over all of them (`kizuna migrate`'s backfills).
    ///
    /// # Errors
    /// The database failed.
    pub async fn kinds(&self) -> Result<Vec<(Uuid, Kind)>, Error> {
        Ok(sqlx::query!(
            "SELECT id, kind FROM directory.workspaces WHERE deleted_at IS NULL ORDER BY id"
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.id, Kind::from_db(&r.kind)))
        .collect())
    }

    /// The directory's relationships in `workspace` (its owner and active
    /// members), for the reconcile. Empty for a workspace that isn't one
    /// (a DM's aggregate) or is deleted.
    ///
    /// # Errors
    /// The database failed.
    pub async fn facts(&self, workspace: Uuid) -> Result<Vec<Tuple>, Error> {
        let ws = workspace.to_string();
        let Some(owner) = sqlx::query_scalar!(
            "SELECT owner_id FROM directory.workspaces WHERE id = $1 AND deleted_at IS NULL",
            workspace
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(Vec::new());
        };
        let mut facts = vec![tuple::owner(&ws, &owner.to_string())];
        for p in sqlx::query_scalar!(
            "SELECT principal_id FROM directory.members WHERE workspace_id = $1 AND status = 'active'",
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        {
            facts.push(tuple::member(&ws, &p.to_string()));
        }
        Ok(facts)
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "directory._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("directory");
    migrator
}

/// Creates or updates the `directory` schema. Run as the schema's owner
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
        match sqlx::query_scalar!("SELECT version FROM directory._sqlx_migrations WHERE success")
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
