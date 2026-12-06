//! Finding people by name among a given set (slice 7.4: the `@` picker,
//! later the member list, DM picker and access pickers). Who is in the set
//! (a workspace's members) is the caller's to say; identity matches their
//! names.
//!
//! One statement on the primary key for the set (`= ANY`), filtered by
//! name, sorted and paged, with the total. That is fine while a workspace
//! is thousands of people; at the design point (100k), typeahead moves to
//! the `kizuna-people-v1` search index (docs/03 §9).

use kizuna_contract_identity::profiles::Profile;
use uuid::Uuid;

use super::{Store, db};
use crate::Error;

/// A page of people found, and how many match in all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// By display name ignoring case, then id.
    pub profiles: Vec<Profile>,
    pub total: u32,
}

/// `query` as a `LIKE` prefix: trimmed, lowercased, with `\`, `%` and `_`
/// escaped (`\` is Postgres's default `LIKE` escape).
fn like_prefix(query: &str) -> String {
    let mut out = String::with_capacity(query.len() + 1);
    for c in query.trim().to_lowercase().chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

impl Store {
    /// Of `ids` (existing, not erased), those whose display name, a word
    /// of it, or confirmed username starts with `query` (ignoring case;
    /// empty: all), sorted by display name then id: `limit` of them from
    /// `offset`, and how many match in all.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn find_among(
        &self,
        ids: &[Uuid],
        query: &str,
        offset: u32,
        limit: u32,
    ) -> Result<Found, Error> {
        if ids.is_empty() || limit == 0 {
            return Ok(Found::default());
        }
        let prefix = like_prefix(query);
        let rows = sqlx::query!(
            r#"WITH m AS (
                 SELECT p.id, p.username, p.username_confirmed_at IS NOT NULL AS confirmed,
                        f.display_name
                 FROM identity.principals p
                 JOIN identity.profiles f ON f.principal_id = p.id
                 WHERE p.id = ANY($1) AND p.status <> 'erased'
                   AND ($2 = '%'
                        OR lower(f.display_name) LIKE $2
                        OR lower(f.display_name) LIKE '% ' || $2
                        OR (p.username_confirmed_at IS NOT NULL AND p.username LIKE $2))
               )
               SELECT c.total AS "total!", page.id AS "id?", page.username AS "username?",
                      page.confirmed AS "confirmed?", page.display_name AS "display_name?"
               FROM (SELECT count(*) AS total FROM m) c
               LEFT JOIN LATERAL (
                 SELECT * FROM m ORDER BY lower(m.display_name), m.id OFFSET $3 LIMIT $4
               ) page ON true"#,
            ids,
            prefix,
            i64::from(offset),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        let total = rows
            .first()
            .map_or(0, |r| u32::try_from(r.total).unwrap_or(u32::MAX));
        let profiles = rows
            .into_iter()
            .filter_map(|r| {
                Some(Profile {
                    principal_id: r.id?.as_bytes().to_vec(),
                    username: if r.confirmed? {
                        r.username?
                    } else {
                        String::new()
                    },
                    display_name: r.display_name?,
                    ..Profile::default()
                })
            })
            .collect();
        Ok(Found { profiles, total })
    }
}

#[cfg(test)]
mod tests {
    use super::like_prefix;

    #[test]
    fn a_query_is_a_literal_prefix() {
        assert_eq!(like_prefix("  Mei "), "mei%");
        assert_eq!(like_prefix(""), "%");
        assert_eq!(like_prefix("50%_off\\"), "50\\%\\_off\\\\%");
        assert_eq!(like_prefix("ÉMILE"), "émile%");
    }
}
