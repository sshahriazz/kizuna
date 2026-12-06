//! People search (slice 4.7): "invite by username" across the server.
//! Active people only, never the asker; an exact @username first, then by
//! display name ignoring case.
//!
//! Two index ranges (the start of a confirmed @username, the start of the
//! lowercased display name; `0005_people_search.sql`), each cut at the
//! limit, merged and cut again; then the profiles of those found. Words
//! inside a name aren't matched here (no index serves them across the
//! server; a workspace's member search does, `find_among`). At the design
//! point this moves to the people search index (docs/03 §9).

use kizuna_contract_identity::profiles::Profile;
use uuid::Uuid;

use super::find::like_prefix;
use super::{Store, db};
use crate::Error;

impl Store {
    /// Up to `limit` active people whose confirmed @username or display
    /// name starts with `query` (ignoring case), not `asker`; an exact
    /// @username first, then by display name.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn search_people(
        &self,
        query: &str,
        limit: u32,
        asker: Uuid,
    ) -> Result<Vec<Profile>, Error> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let prefix = like_prefix(query);
        let exact = query.trim().to_lowercase();
        let ids = sqlx::query_scalar!(
            r#"WITH hits AS (
                 (SELECT p.id FROM identity.principals p
                  WHERE p.username_confirmed_at IS NOT NULL AND p.status = 'active'
                    AND p.username LIKE $1
                  ORDER BY p.username LIMIT $2)
                 UNION
                 (SELECT f.principal_id FROM identity.profiles f
                  WHERE lower(f.display_name) LIKE $1
                  ORDER BY lower(f.display_name) LIMIT $2)
               )
               SELECT p.id AS "id!"
               FROM hits
               JOIN identity.principals p ON p.id = hits.id
               JOIN identity.profiles f ON f.principal_id = p.id
               WHERE p.status = 'active' AND p.kind = 'human' AND p.id <> $3
               ORDER BY (p.username_confirmed_at IS NOT NULL AND p.username = $4) DESC,
                        lower(f.display_name), p.id
               LIMIT $2"#,
            prefix,
            i64::from(limit),
            asker,
            exact,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        let mut found = self.profiles(&ids).await?;
        found.sort_by_key(|p| {
            ids.iter()
                .position(|id| id.as_bytes().as_slice() == p.principal_id.as_slice())
        });
        Ok(found)
    }
}
