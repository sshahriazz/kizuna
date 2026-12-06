//! Profiles (docs/03 §5.2): read by id (slice 6.1) and changed by their
//! owner (slice 3.4). Who may see them is the caller's to check; the
//! fields were checked by the contract (`profiles::checked`) and are
//! checked again by the table's constraints.

use kizuna_contract_identity::profiles::{Profile, ProfileChange};
use uuid::Uuid;

use super::{Store, db};
use crate::Error;

/// A profile row as the wire has it: the username empty until confirmed.
struct Row {
    id: Uuid,
    username: String,
    confirmed: bool,
    display_name: String,
    pronouns: Option<String>,
    title: Option<String>,
    timezone: Option<String>,
    picture_colour: Option<i16>,
}

impl From<Row> for Profile {
    fn from(r: Row) -> Self {
        Self {
            principal_id: r.id.as_bytes().to_vec(),
            username: if r.confirmed {
                r.username
            } else {
                String::new()
            },
            display_name: r.display_name,
            pronouns: r.pronouns.unwrap_or_default(),
            title: r.title.unwrap_or_default(),
            timezone: r.timezone.unwrap_or_default(),
            picture_colour: r.picture_colour.and_then(|c| u32::try_from(c).ok()),
        }
    }
}

impl Store {
    /// The profiles of `ids` that exist and aren't erased, in no order.
    /// The username is empty until confirmed.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn profiles(&self, ids: &[Uuid]) -> Result<Vec<Profile>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT p.id, p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!",
                      f.display_name, f.pronouns, f.title, f.timezone, f.picture_colour
               FROM identity.principals p JOIN identity.profiles f ON f.principal_id = p.id
               WHERE p.id = ANY($1) AND p.status <> 'erased'"#,
            ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(Profile::from).collect())
    }

    /// Changes `id`'s profile as `change` says (each field `Some` changed,
    /// the rest kept), in one statement; the profile as it is now, or
    /// `None` for nobody (or someone erased).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (a constraint included).
    pub async fn update_profile(
        &self,
        id: Uuid,
        change: &ProfileChange,
    ) -> Result<Option<Profile>, Error> {
        let set = |o: &Option<Option<String>>| o.is_some();
        let value = |o: &Option<Option<String>>| o.clone().flatten();
        let colour = change
            .picture_colour
            .flatten()
            .and_then(|c| i16::try_from(c).ok());
        let updated = sqlx::query_as!(
            Row,
            r#"UPDATE identity.profiles f
               SET display_name   = COALESCE($2, f.display_name),
                   pronouns       = CASE WHEN $3 THEN $4 ELSE f.pronouns END,
                   title          = CASE WHEN $5 THEN $6 ELSE f.title END,
                   timezone       = CASE WHEN $7 THEN $8 ELSE f.timezone END,
                   picture_colour = CASE WHEN $9 THEN $10 ELSE f.picture_colour END,
                   updated_at     = now()
               FROM identity.principals p
               WHERE f.principal_id = $1 AND p.id = f.principal_id AND p.status <> 'erased'
               RETURNING p.id, p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!",
                         f.display_name, f.pronouns, f.title, f.timezone, f.picture_colour"#,
            id,
            change.display_name.as_deref(),
            set(&change.pronouns),
            value(&change.pronouns),
            set(&change.title),
            value(&change.title),
            set(&change.timezone),
            value(&change.timezone),
            change.picture_colour.is_some(),
            colour,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        Ok(updated.map(Profile::from))
    }
}
