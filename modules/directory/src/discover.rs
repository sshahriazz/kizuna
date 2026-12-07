//! Discover and open join (slice 4.8; docs/design/workspace-kinds.md §6):
//! the public communities this server lists, and joining one without an
//! invite.
//!
//! - **Listed** means: a community, not deleted, public, with a
//!   description, at least [`Listing::min_age_secs`] old and
//!   [`Listing::min_members`] big, and not hidden by a server admin. Rules
//!   screening being on is access's: the app passes the workspaces where
//!   it is off as `except`.
//! - **Joining** ([`Directory::join_listed_in`]) checks the same rules in
//!   the caller's transaction, then makes the membership as an invite does
//!   (no inviter).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::invites::{AcceptError, Accepted, admit, member_view};
use crate::{Directory, Error};

/// The server's listing thresholds (`[directory]` in its config).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listing {
    /// How old a community must be, in seconds.
    pub min_age_secs: i64,
    /// How many members it must have.
    pub min_members: i32,
}

/// A community as Discover shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub icon_colour: Option<i32>,
    pub member_count: i32,
    pub created_at_ms: i64,
}

/// `query` as an `ILIKE` pattern matching it anywhere (its `%`, `_` and
/// `\` taken literally); `None` for an empty one.
fn pattern(query: &str) -> Option<String> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(q.len() + 2);
    out.push('%');
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    Some(out)
}

#[allow(clippy::cast_precision_loss)]
fn secs(rules: Listing) -> f64 {
    rules.min_age_secs as f64
}

impl Directory {
    /// The listed communities matching `query` (name or description; empty:
    /// all), most members first, a page of `limit` after `offset`, and how
    /// many match. Those in `except` (rules screening off) are left out.
    ///
    /// # Errors
    /// The database failed.
    pub async fn discover(
        &self,
        rules: Listing,
        query: &str,
        except: &[Uuid],
        (offset, limit): (i64, i64),
    ) -> Result<(Vec<Listed>, i64), Error> {
        let rows = sqlx::query!(
            r#"SELECT w.id, w.name, w.settings ->> 'description' AS "description!",
                      (w.settings ->> 'icon_colour')::int AS icon_colour, w.member_count,
                      (extract(epoch FROM w.created_at) * 1000)::int8 AS "created_at_ms!",
                      count(*) OVER () AS "total!"
               FROM directory.workspaces w
               WHERE w.kind = 'community' AND w.deleted_at IS NULL
                 AND w.discover_hidden_at IS NULL
                 AND coalesce(w.settings ->> 'visibility', 'public') = 'public'
                 AND coalesce(w.settings ->> 'description', '') <> ''
                 AND w.created_at <= now() - make_interval(secs => $1)
                 AND w.member_count >= $2
                 AND w.id <> ALL($3)
                 AND ($4::text IS NULL OR w.name ILIKE $4
                      OR w.settings ->> 'description' ILIKE $4)
               ORDER BY w.member_count DESC, w.id
               OFFSET $5 LIMIT $6"#,
            secs(rules),
            rules.min_members,
            except,
            pattern(query),
            offset,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = rows.first().map_or(0, |r| r.total);
        Ok((
            rows.into_iter()
                .map(|r| Listed {
                    id: r.id,
                    name: r.name,
                    description: r.description,
                    icon_colour: r.icon_colour,
                    member_count: r.member_count,
                    created_at_ms: r.created_at_ms,
                })
                .collect(),
            total,
        ))
    }

    /// `workspace` if it is listed (screening is the caller's to check).
    ///
    /// # Errors
    /// The database failed.
    pub async fn listed(&self, rules: Listing, workspace: Uuid) -> Result<Option<Listed>, Error> {
        let mut conn = self.pool.acquire().await?;
        Ok(Self::listed_in(&mut conn, rules, workspace).await?)
    }

    /// [`Directory::listed`] on the caller's connection.
    async fn listed_in(
        conn: &mut PgConnection,
        rules: Listing,
        workspace: Uuid,
    ) -> Result<Option<Listed>, sqlx::Error> {
        Ok(sqlx::query!(
            r#"SELECT w.id, w.name, w.settings ->> 'description' AS "description!",
                      (w.settings ->> 'icon_colour')::int AS icon_colour, w.member_count,
                      (extract(epoch FROM w.created_at) * 1000)::int8 AS "created_at_ms!"
               FROM directory.workspaces w
               WHERE w.id = $3 AND w.kind = 'community' AND w.deleted_at IS NULL
                 AND w.discover_hidden_at IS NULL
                 AND coalesce(w.settings ->> 'visibility', 'public') = 'public'
                 AND coalesce(w.settings ->> 'description', '') <> ''
                 AND w.created_at <= now() - make_interval(secs => $1)
                 AND w.member_count >= $2"#,
            secs(rules),
            rules.min_members,
            workspace
        )
        .fetch_optional(conn)
        .await?
        .map(|r| Listed {
            id: r.id,
            name: r.name,
            description: r.description,
            icon_colour: r.icon_colour,
            member_count: r.member_count,
            created_at_ms: r.created_at_ms,
        }))
    }

    /// Joins `principal` to listed `workspace` without an invite, in the
    /// caller's transaction: as an invite would, or unchanged when they
    /// are in already; `None` when it isn't listed (screening is the
    /// caller's to check; bans too, as for invites).
    ///
    /// # Errors
    /// The database failed.
    pub async fn join_listed_in(
        conn: &mut PgConnection,
        rules: Listing,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<Accepted>, AcceptError> {
        if let Some(w) = member_view(conn, workspace, principal).await? {
            return Ok(Some(Accepted {
                workspace: w,
                joined: false,
                facts: Vec::new(),
            }));
        }
        if Self::listed_in(conn, rules, workspace).await?.is_none() {
            return Ok(None);
        }
        admit(conn, workspace, principal, None).await.map(Some)
    }

    /// A server admin hides `workspace` from Discover, or shows it again,
    /// in the caller's transaction: whether that changed anything, and its
    /// name (`None`: no such community).
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_discover_hidden_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        hidden: bool,
        by: Uuid,
    ) -> Result<Option<(bool, String)>, Error> {
        let row = sqlx::query!(
            r#"WITH old AS (
                 SELECT id, discover_hidden_at IS NOT NULL AS was FROM directory.workspaces
                 WHERE id = $1 AND kind = 'community' AND deleted_at IS NULL
                 FOR UPDATE
               )
               UPDATE directory.workspaces w
               SET discover_hidden_at = CASE WHEN $2 THEN coalesce(w.discover_hidden_at, now()) END,
                   discover_hidden_by = CASE WHEN $2 THEN coalesce(w.discover_hidden_by, $3) END
               FROM old WHERE w.id = old.id
               RETURNING old.was AS "was!", w.name"#,
            workspace,
            hidden,
            by
        )
        .fetch_optional(conn)
        .await?;
        Ok(row.map(|r| (r.was != hidden, r.name)))
    }
}

#[cfg(test)]
mod tests {
    use super::pattern;

    #[test]
    fn a_search_is_taken_literally() {
        assert_eq!(pattern("  "), None);
        assert_eq!(pattern("book club").as_deref(), Some("%book club%"));
        assert_eq!(pattern("50%_off\\").as_deref(), Some("%50\\%\\_off\\\\%"));
    }
}
