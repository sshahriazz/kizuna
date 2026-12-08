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

use kizuna_contract_directory::Category;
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
    /// Its owner's category and primary language (follow-up of 4.8);
    /// unspecified / empty: not given.
    pub category: Category,
    pub language: String,
}

/// What Discover is asked for: a search (name or description; empty:
/// all) and the category and language filters (follow-up of 4.8; `None`:
/// any). The language is a checked tag in its canonical case.
#[derive(Debug, Clone, Copy, Default)]
pub struct Search<'a> {
    pub query: &'a str,
    pub category: Option<&'static str>,
    pub language: Option<&'a str>,
}

/// A community hidden from Discover: its card, when and by whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hidden {
    pub listed: Listed,
    pub hidden_at_ms: i64,
    pub hidden_by: Option<Uuid>,
}

/// `query` (trimmed) for `ILIKE` patterns, its `%`, `_` and `\` taken
/// literally; `None` for an empty one.
fn escaped(query: &str) -> Option<String> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(q.len() + 2);
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

/// `query` as an `ILIKE` pattern matching it anywhere; `None` for an
/// empty one.
fn pattern(query: &str) -> Option<String> {
    escaped(query).map(|q| format!("%{q}%"))
}

/// How well a search matches, as `ILIKE` patterns: the name starts with
/// it, a word of the name does (after a space), the name or description
/// has it anywhere. All `None` for an empty search.
struct Patterns {
    starts: Option<String>,
    word: Option<String>,
    anywhere: Option<String>,
}

fn patterns(query: &str) -> Patterns {
    let q = escaped(query);
    Patterns {
        starts: q.as_ref().map(|q| format!("{q}%")),
        word: q.as_ref().map(|q| format!("% {q}%")),
        anywhere: pattern(query),
    }
}

#[allow(clippy::cast_precision_loss)]
fn secs(rules: Listing) -> f64 {
    rules.min_age_secs as f64
}

impl Directory {
    /// The listed communities matching `search` (the query in the name or
    /// description, and the category and language asked; follow-up of
    /// 4.8), a page of `limit` after `offset`, and how many match. With a
    /// query the best matches come first (the name starts with it, then a
    /// word of the name does, then the name has it, then only the
    /// description does), then most members; without, most members first.
    /// Those in `except` (rules screening off) are left out. One query; a
    /// category or language filter reads its own index (0005).
    ///
    /// # Errors
    /// The database failed.
    pub async fn discover(
        &self,
        rules: Listing,
        search: Search<'_>,
        except: &[Uuid],
        (offset, limit): (i64, i64),
    ) -> Result<(Vec<Listed>, i64), Error> {
        let found = patterns(search.query);
        let rows = sqlx::query!(
            r#"SELECT w.id, w.name, w.settings ->> 'description' AS "description!",
                      (w.settings ->> 'icon_colour')::int AS icon_colour, w.member_count,
                      (extract(epoch FROM w.created_at) * 1000)::int8 AS "created_at_ms!",
                      w.settings ->> 'category' AS category,
                      w.settings ->> 'language' AS language,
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
                 AND ($9::text IS NULL OR w.settings ->> 'category' = $9)
                 AND ($10::text IS NULL OR w.settings ->> 'language' = $10)
               ORDER BY CASE WHEN $4 IS NULL OR w.name ILIKE $7 THEN 0
                             WHEN w.name ILIKE $8 THEN 1
                             WHEN w.name ILIKE $4 THEN 2
                             ELSE 3 END,
                        w.member_count DESC, w.id
               OFFSET $5 LIMIT $6"#,
            secs(rules),
            rules.min_members,
            except,
            found.anywhere,
            offset,
            limit,
            found.starts,
            found.word,
            search.category,
            search.language,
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
                    category: Category::from_db(r.category.as_deref()),
                    language: r.language.unwrap_or_default(),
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
                      (extract(epoch FROM w.created_at) * 1000)::int8 AS "created_at_ms!",
                      w.settings ->> 'category' AS category,
                      w.settings ->> 'language' AS language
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
            category: Category::from_db(r.category.as_deref()),
            language: r.language.unwrap_or_default(),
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

impl Directory {
    /// Up to `limit` communities hidden from Discover (not deleted), the
    /// most recently hidden first (then the higher id), after `before`
    /// (`(hidden_at_ms, id)`; `None`: from the newest).
    ///
    /// # Errors
    /// The database failed.
    pub async fn discover_hidden(
        &self,
        before: Option<(i64, Uuid)>,
        limit: i64,
    ) -> Result<Vec<Hidden>, Error> {
        let (before_ms, before_id) = before.unzip();
        let rows = sqlx::query!(
            r#"SELECT h.id, h.name, h.description AS "description!", h.icon_colour,
                      h.member_count, h.created_at_ms AS "created_at_ms!",
                      h.hidden_at_ms AS "hidden_at_ms!", h.discover_hidden_by,
                      h.category, h.language
               FROM (
                 SELECT w.id, w.name, coalesce(w.settings ->> 'description', '') AS description,
                        (w.settings ->> 'icon_colour')::int AS icon_colour, w.member_count,
                        (extract(epoch FROM w.created_at) * 1000)::int8 AS created_at_ms,
                        (extract(epoch FROM w.discover_hidden_at) * 1000)::int8 AS hidden_at_ms,
                        w.discover_hidden_by,
                        w.settings ->> 'category' AS category,
                        w.settings ->> 'language' AS language
                 FROM directory.workspaces w
                 WHERE w.discover_hidden_at IS NOT NULL AND w.deleted_at IS NULL
               ) h
               WHERE $1::int8 IS NULL OR (h.hidden_at_ms, h.id) < ($1, $2::uuid)
               ORDER BY h.hidden_at_ms DESC, h.id DESC
               LIMIT $3"#,
            before_ms,
            before_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Hidden {
                listed: Listed {
                    id: r.id,
                    name: r.name,
                    description: r.description,
                    icon_colour: r.icon_colour,
                    member_count: r.member_count,
                    created_at_ms: r.created_at_ms,
                    category: Category::from_db(r.category.as_deref()),
                    language: r.language.unwrap_or_default(),
                },
                hidden_at_ms: r.hidden_at_ms,
                hidden_by: r.discover_hidden_by,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{pattern, patterns};

    #[test]
    fn a_search_is_taken_literally() {
        assert_eq!(pattern("  "), None);
        assert_eq!(pattern("book club").as_deref(), Some("%book club%"));
        assert_eq!(pattern("50%_off\\").as_deref(), Some("%50\\%\\_off\\\\%"));
        let p = patterns(" chess ");
        assert_eq!(
            (p.starts.as_deref(), p.word.as_deref()),
            (Some("chess%"), Some("% chess%"))
        );
        assert!(patterns("").starts.is_none());
    }
}
