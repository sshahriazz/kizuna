//! Invites (slice 4.2): links into a workspace.
//!
//! - [`Directory::create_invite`], [`Directory::live_invites`] and
//!   [`Directory::revoke_invite`] for people who manage invites (the app
//!   checks `manage_invites` first).
//! - [`Directory::preview`] for the page shown before signing in.
//! - [`Directory::accept`] in the caller's transaction: the membership, the
//!   use counted and the member count, with the member relationship for the
//!   authz outbox (the app checks bans and records it in the same
//!   transaction). Accepting twice is fine: someone already in gets the
//!   workspace, and the invite isn't counted again. Someone who left or was
//!   kicked comes back with a new invite.

use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_directory::Kind;
use kizuna_contract_directory::invites::Problem;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Directory, Error, Workspace};

/// An invite as people who manage them see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    pub workspace_id: Uuid,
    pub created_by: Uuid,
    pub uses: i32,
    /// `None`: no limit.
    pub max_uses: Option<i32>,
    /// `None`: never.
    pub expires_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub revoked_at_ms: Option<i64>,
}

/// A new invite.
#[derive(Debug, Clone, Copy)]
pub struct NewInvite<'a> {
    /// Canonical (see `kizuna_contract_directory::invites::code_from`).
    pub code: &'a str,
    pub workspace: Uuid,
    pub by: Uuid,
    /// Seconds; `None`: never.
    pub expires_in_s: Option<u32>,
    pub max_uses: Option<u32>,
}

/// An invite looked up before signing in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub code: String,
    pub workspace_name: String,
    pub workspace_kind: Kind,
    pub member_count: i32,
    pub created_by: Uuid,
    pub expires_at_ms: Option<i64>,
    pub problem: Option<Problem>,
    /// The workspace's icon colour (`settings.icon_colour`, as its
    /// overview carries it); `None`: the default.
    pub icon_colour: Option<i32>,
}

/// Why accepting failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptError {
    /// No such invite, its workspace is gone, or it is someone else's.
    Unknown,
    /// Expired, used up or revoked; `inviter` is who made it.
    Problem {
        problem: Problem,
        inviter: Uuid,
    },
    Database(String),
}

impl From<sqlx::Error> for AcceptError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// What accepting did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    /// The workspace, as the new member sees it.
    pub workspace: Workspace,
    /// False when the person was in already (nothing changed).
    pub joined: bool,
    /// The member relationship to write (empty when nothing changed).
    pub facts: Vec<Tuple>,
}

fn problem(revoked: bool, expired: bool, used_up: bool) -> Option<Problem> {
    if revoked {
        Some(Problem::Revoked)
    } else if expired {
        Some(Problem::Expired)
    } else if used_up {
        Some(Problem::UsedUp)
    } else {
        None
    }
}

impl Directory {
    /// Stores a new invite; `None` if the code is taken (make another).
    ///
    /// # Errors
    /// The database failed (or the workspace doesn't exist).
    pub async fn create_invite(&self, new: &NewInvite<'_>) -> Result<Option<Invite>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::create_invite_in(&mut conn, new).await
    }

    /// The same, in the caller's transaction (`conn`). A taken code
    /// doesn't abort it.
    ///
    /// # Errors
    /// The database failed (or the workspace doesn't exist).
    pub async fn create_invite_in(
        conn: &mut PgConnection,
        new: &NewInvite<'_>,
    ) -> Result<Option<Invite>, Error> {
        let row = sqlx::query!(
            r#"INSERT INTO directory.invites (code, workspace_id, created_by, max_uses, expires_at)
               VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5::integer::double precision))
               ON CONFLICT (code) DO NOTHING
               RETURNING (extract(epoch FROM expires_at) * 1000)::bigint AS expires_ms,
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
            new.code,
            new.workspace,
            new.by,
            new.max_uses.map(|n| i32::try_from(n).unwrap_or(i32::MAX)),
            new.expires_in_s
                .map(|s| i32::try_from(s).unwrap_or(i32::MAX)),
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Invite {
            code: new.code.to_owned(),
            workspace_id: new.workspace,
            created_by: new.by,
            uses: 0,
            max_uses: new.max_uses.map(|n| i32::try_from(n).unwrap_or(i32::MAX)),
            expires_at_ms: r.expires_ms,
            created_at_ms: r.created_ms,
            revoked_at_ms: None,
        }))
    }

    /// The workspace's link invites that still work, newest first (at most
    /// 200).
    ///
    /// # Errors
    /// The database failed.
    pub async fn live_invites(&self, workspace: Uuid) -> Result<Vec<Invite>, Error> {
        let rows = sqlx::query!(
            r#"SELECT code, created_by, uses, max_uses,
                      (extract(epoch FROM expires_at) * 1000)::bigint AS expires_ms,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM directory.invites
               WHERE workspace_id = $1 AND revoked_at IS NULL AND invitee_id IS NULL
                 AND (expires_at IS NULL OR expires_at > now())
                 AND (max_uses IS NULL OR uses < max_uses)
               ORDER BY created_at DESC
               LIMIT 200"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Invite {
                code: r.code,
                workspace_id: workspace,
                created_by: r.created_by,
                uses: r.uses,
                max_uses: r.max_uses,
                expires_at_ms: r.expires_ms,
                created_at_ms: r.created_ms,
                revoked_at_ms: None,
            })
            .collect())
    }

    /// Stops invite `code` of `workspace` (again is fine); `None` if there
    /// is no such invite there.
    ///
    /// # Errors
    /// The database failed.
    pub async fn revoke_invite(
        &self,
        workspace: Uuid,
        code: &str,
    ) -> Result<Option<Invite>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::revoke_invite_in(&mut conn, workspace, code).await
    }

    /// The same, in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn revoke_invite_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        code: &str,
    ) -> Result<Option<Invite>, Error> {
        let row = sqlx::query!(
            r#"UPDATE directory.invites SET revoked_at = coalesce(revoked_at, now())
               WHERE code = $1 AND workspace_id = $2
               RETURNING created_by, uses, max_uses,
                         (extract(epoch FROM expires_at) * 1000)::bigint AS expires_ms,
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!",
                         (extract(epoch FROM revoked_at) * 1000)::bigint AS "revoked_ms!""#,
            code,
            workspace
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Invite {
            code: code.to_owned(),
            workspace_id: workspace,
            created_by: r.created_by,
            uses: r.uses,
            max_uses: r.max_uses,
            expires_at_ms: r.expires_ms,
            created_at_ms: r.created_ms,
            revoked_at_ms: Some(r.revoked_ms),
        }))
    }

    /// Invite `code` before signing in: its workspace and whether it can
    /// be used. `None`: no such link invite (or the workspace is gone).
    ///
    /// # Errors
    /// The database failed.
    pub async fn preview(&self, code: &str) -> Result<Option<Preview>, Error> {
        let row = sqlx::query!(
            r#"SELECT i.code, i.created_by, w.name, w.kind, w.member_count,
                      (w.settings ->> 'icon_colour')::int AS icon_colour,
                      (extract(epoch FROM i.expires_at) * 1000)::bigint AS expires_ms,
                      i.revoked_at IS NOT NULL AS "revoked!",
                      (i.expires_at IS NOT NULL AND i.expires_at <= now()) AS "expired!",
                      (i.max_uses IS NOT NULL AND i.uses >= i.max_uses) AS "used_up!"
               FROM directory.invites i
               JOIN directory.workspaces w ON w.id = i.workspace_id
               WHERE i.code = $1 AND i.invitee_id IS NULL AND w.deleted_at IS NULL"#,
            code
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Preview {
            code: r.code,
            workspace_name: r.name,
            workspace_kind: Kind::from_db(&r.kind),
            member_count: r.member_count,
            created_by: r.created_by,
            expires_at_ms: r.expires_ms,
            problem: problem(r.revoked, r.expired, r.used_up),
            icon_colour: r.icon_colour,
        }))
    }

    /// The workspace invite `code` leads to (whether or not it can still
    /// be used), for work done before accepting it (slice 6.1: the key
    /// "joined" is sealed with).
    ///
    /// # Errors
    /// The database failed.
    pub async fn invite_workspace(&self, code: &str) -> Result<Option<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT workspace_id FROM directory.invites WHERE code = $1",
            code
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Joins `principal` to the workspace of invite `code`, in the caller's
    /// transaction (the invite row is locked until it commits, so two
    /// people can't both take its last use).
    ///
    /// # Errors
    /// [`AcceptError`]: unknown, can't be used, or the database failed.
    pub async fn accept(
        conn: &mut PgConnection,
        code: &str,
        principal: Uuid,
    ) -> Result<Accepted, AcceptError> {
        let Some(invite) = sqlx::query!(
            r#"SELECT i.workspace_id, i.created_by, i.invitee_id,
                      i.revoked_at IS NOT NULL AS "revoked!",
                      (i.expires_at IS NOT NULL AND i.expires_at <= now()) AS "expired!",
                      (i.max_uses IS NOT NULL AND i.uses >= i.max_uses) AS "used_up!"
               FROM directory.invites i
               JOIN directory.workspaces w ON w.id = i.workspace_id
               WHERE i.code = $1 AND w.deleted_at IS NULL
               FOR UPDATE OF i"#,
            code
        )
        .fetch_optional(&mut *conn)
        .await?
        else {
            return Err(AcceptError::Unknown);
        };
        if invite.invitee_id.is_some_and(|who| who != principal) {
            return Err(AcceptError::Unknown);
        }
        let workspace = invite.workspace_id;
        if let Some(w) = member_view(conn, workspace, principal).await? {
            return Ok(Accepted {
                workspace: w,
                joined: false,
                facts: Vec::new(),
            });
        }
        if let Some(problem) = problem(invite.revoked, invite.expired, invite.used_up) {
            return Err(AcceptError::Problem {
                problem,
                inviter: invite.created_by,
            });
        }
        sqlx::query!(
            "UPDATE directory.invites SET uses = uses + 1 WHERE code = $1",
            code
        )
        .execute(&mut *conn)
        .await?;
        admit(conn, workspace, principal, Some(invite.created_by)).await
    }
}

/// Makes `principal` an active member of `workspace` (invited by
/// `invited_by`; `None`: joined from Discover, 4.8), counted, in the
/// caller's transaction. The caller has checked they may.
pub(crate) async fn admit(
    conn: &mut PgConnection,
    workspace: Uuid,
    principal: Uuid,
    invited_by: Option<Uuid>,
) -> Result<Accepted, AcceptError> {
    sqlx::query!(
        r#"INSERT INTO directory.members (workspace_id, principal_id, invited_by)
           VALUES ($1, $2, $3)
           ON CONFLICT (workspace_id, principal_id) DO UPDATE
             SET status = 'active', invited_by = EXCLUDED.invited_by,
                 joined_at = now(), updated_at = now(),
                 rail_position = NULL"#,
        workspace,
        principal,
        invited_by
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE directory.workspaces SET member_count = member_count + 1, updated_at = now()
         WHERE id = $1",
        workspace
    )
    .execute(&mut *conn)
    .await?;
    let w = member_view(conn, workspace, principal)
        .await?
        .ok_or_else(|| AcceptError::Database("membership not readable".into()))?;
    Ok(Accepted {
        workspace: w,
        joined: true,
        facts: vec![tuple::member(
            &workspace.to_string(),
            &principal.to_string(),
        )],
    })
}

/// `workspace` as active member `principal` sees it; `None` if they aren't
/// one.
pub(crate) async fn member_view(
    conn: &mut PgConnection,
    workspace: Uuid,
    principal: Uuid,
) -> Result<Option<Workspace>, sqlx::Error> {
    let row = sqlx::query!(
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
           WHERE m.workspace_id = $1 AND m.principal_id = $2 AND m.status = 'active'
             AND w.deleted_at IS NULL"#,
        workspace,
        principal
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|r| {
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
            visibility: crate::visibility(r.visibility.as_deref(), kind),
            channel_list: r.channel_list,
            description: r.description.unwrap_or_default(),
            icon_colour: r.icon_colour,
            default_channel_ids: r.default_channel_ids,
            link_cards_off: r.link_cards_off,
            icon_id: r.icon_asset_id,
            category: kizuna_contract_directory::Category::from_db(r.category.as_deref()),
            language: r.language.unwrap_or_default(),
        }
    }))
}
