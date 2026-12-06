//! Personal invites (slice 4.7, invite by username): an invite for one
//! person, used once, that only they can accept (`invitee_id`; accepting
//! checks it, [`Directory::accept`]). It shows in their Inbox until they
//! join, decline or it expires. Codes are made by the caller, as for links.

use std::collections::HashSet;

use sqlx::PgConnection;
use uuid::Uuid;

use kizuna_contract_directory::Kind;

use crate::{Directory, Error};

/// A personal invite as its invitee's Inbox shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalInvite {
    pub code: String,
    pub workspace_id: Uuid,
    pub workspace_name: String,
    pub kind: Kind,
    pub member_count: i32,
    pub icon_colour: Option<i32>,
    pub invited_by: Uuid,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
}

impl Directory {
    /// A personal invite to `workspace` for `invitee` from `by`, code
    /// `code`, working `expires_s` seconds: when it was made and when it
    /// stops working (Unix ms); `None` when the code is taken (the caller
    /// tries another).
    ///
    /// # Errors
    /// The database failed.
    pub async fn invite_person_in(
        conn: &mut PgConnection,
        code: &str,
        workspace: Uuid,
        by: Uuid,
        invitee: Uuid,
        expires_s: u32,
    ) -> Result<Option<(i64, i64)>, Error> {
        let made = sqlx::query!(
            r#"INSERT INTO directory.invites
                 (code, workspace_id, created_by, max_uses, expires_at, invitee_id)
               VALUES ($1, $2, $3, 1,
                       now() + make_interval(secs => $4::integer::double precision), $5)
               ON CONFLICT (code) DO NOTHING
               RETURNING (extract(epoch FROM created_at) * 1000)::bigint AS "created_at_ms!",
                         (extract(epoch FROM expires_at) * 1000)::bigint AS "expires_at_ms!""#,
            code,
            workspace,
            by,
            i32::try_from(expires_s).unwrap_or(i32::MAX),
            invitee
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(made.map(|m| (m.created_at_ms, m.expires_at_ms)))
    }

    /// Which of `people` hold a personal invite to `workspace` that still
    /// works (not used, declined, revoked or expired). One range of the
    /// invitee index per person.
    ///
    /// # Errors
    /// The database failed.
    pub async fn invited_among(
        &self,
        workspace: Uuid,
        people: &[Uuid],
    ) -> Result<HashSet<Uuid>, Error> {
        if people.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT invitee_id AS "id!" FROM directory.invites
               WHERE invitee_id = ANY($2) AND revoked_at IS NULL AND workspace_id = $1
                 AND uses < max_uses AND (expires_at IS NULL OR expires_at > now())"#,
            workspace,
            people
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }

    /// The personal invites to `principal` they can still accept, newest
    /// first: working, to a workspace that exists and they aren't in.
    ///
    /// # Errors
    /// The database failed.
    pub async fn my_invites(&self, principal: Uuid) -> Result<Vec<PersonalInvite>, Error> {
        let rows = sqlx::query!(
            r#"SELECT i.code, i.workspace_id, w.name AS workspace_name, w.kind, w.member_count,
                      (w.settings ->> 'icon_colour')::int AS icon_colour,
                      i.created_by AS invited_by,
                      (extract(epoch FROM i.created_at) * 1000)::bigint AS "created_at_ms!",
                      coalesce((extract(epoch FROM i.expires_at) * 1000)::bigint, 0)
                        AS "expires_at_ms!"
               FROM directory.invites i
               JOIN directory.workspaces w ON w.id = i.workspace_id
               WHERE i.invitee_id = $1 AND i.revoked_at IS NULL
                 AND i.uses < i.max_uses AND (i.expires_at IS NULL OR i.expires_at > now())
                 AND w.deleted_at IS NULL
                 AND NOT EXISTS (SELECT 1 FROM directory.members m
                                 WHERE m.workspace_id = i.workspace_id
                                   AND m.principal_id = $1 AND m.status = 'active')
               ORDER BY i.created_at DESC, i.code
               LIMIT 200"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| PersonalInvite {
                code: r.code,
                workspace_id: r.workspace_id,
                workspace_name: r.workspace_name,
                kind: Kind::from_db(&r.kind),
                member_count: r.member_count,
                icon_colour: r.icon_colour,
                invited_by: r.invited_by,
                created_at_ms: r.created_at_ms,
                expires_at_ms: r.expires_at_ms,
            })
            .collect())
    }

    /// `principal` turns down their personal invite `code`: it stops
    /// working. Whether it was theirs and still open.
    ///
    /// # Errors
    /// The database failed.
    pub async fn decline(&self, principal: Uuid, code: &str) -> Result<bool, Error> {
        let declined = sqlx::query!(
            "UPDATE directory.invites SET revoked_at = now()
             WHERE code = $1 AND invitee_id = $2 AND revoked_at IS NULL",
            code,
            principal
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(declined > 0)
    }
}
