//! Profiles (docs/03 §5.2): read by id (slice 6.1) and changed by their
//! owner (slice 3.4). Who may see them is the caller's to check; the
//! fields were checked by the contract (`profiles::checked`) and are
//! checked again by the table's constraints. A custom status (slice 8.4)
//! comes with the profile, its text still sealed ([`super::status`]).

use kizuna_contract_identity::profiles::{Profile, ProfileChange};
use uuid::Uuid;

use super::status::{ProfileRow, SealedStatus, SealedText};
use super::{Store, db};
use crate::Error;

/// A profile row as the wire has it: the username empty until confirmed.
pub(super) struct Row {
    pub(super) id: Uuid,
    pub(super) username: String,
    pub(super) confirmed: bool,
    pub(super) display_name: String,
    pub(super) pronouns: Option<String>,
    pub(super) title: Option<String>,
    pub(super) timezone: Option<String>,
    pub(super) picture_colour: Option<i16>,
    pub(super) status_emoji: Option<String>,
    pub(super) status_key_id: Option<Uuid>,
    pub(super) status_text_ct: Option<Vec<u8>>,
    pub(super) status_text_nonce: Option<Vec<u8>>,
    /// Milliseconds since the epoch; `None`: never clears.
    pub(super) status_expires_ms: Option<i64>,
    /// It cleared itself already.
    pub(super) status_expired: bool,
}

impl From<Row> for ProfileRow {
    fn from(r: Row) -> Self {
        let status = SealedStatus::of(
            r.status_expired,
            r.status_emoji,
            r.status_key_id
                .zip(r.status_text_ct)
                .zip(r.status_text_nonce)
                .map(|((key_id, ciphertext), nonce)| SealedText {
                    key_id,
                    ciphertext,
                    nonce,
                }),
            r.status_expires_ms,
        );
        let profile = Profile {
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
            status: None,
        };
        Self { profile, status }
    }
}

impl Store {
    /// The profiles of `ids` that exist and aren't erased, in no order,
    /// without their status. The username is empty until confirmed.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn profiles(&self, ids: &[Uuid]) -> Result<Vec<Profile>, Error> {
        let rows = self.profile_rows(ids).await?;
        Ok(rows.into_iter().map(|r| r.profile).collect())
    }

    /// [`Store::profiles`] with each one's status, unless it cleared
    /// itself; its text is still sealed.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn profile_rows(&self, ids: &[Uuid]) -> Result<Vec<ProfileRow>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT p.id, p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!",
                      f.display_name, f.pronouns, f.title, f.timezone, f.picture_colour,
                      f.status_emoji, f.status_key_id, f.status_text_ct, f.status_text_nonce,
                      (extract(epoch FROM f.status_expires_at) * 1000)::int8 AS status_expires_ms,
                      COALESCE(f.status_expires_at <= now(), false) AS "status_expired!"
               FROM identity.principals p JOIN identity.profiles f ON f.principal_id = p.id
               WHERE p.id = ANY($1) AND p.status <> 'erased'"#,
            ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(ProfileRow::from).collect())
    }

    /// Changes `id`'s profile as `change` says (each field `Some` changed,
    /// the rest kept), in one statement; the profile as it is now (with
    /// its status), or `None` for nobody (or someone erased).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (a constraint included).
    pub async fn update_profile(
        &self,
        id: Uuid,
        change: &ProfileChange,
    ) -> Result<Option<ProfileRow>, Error> {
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
                         f.display_name, f.pronouns, f.title, f.timezone, f.picture_colour,
                         f.status_emoji, f.status_key_id, f.status_text_ct, f.status_text_nonce,
                         (extract(epoch FROM f.status_expires_at) * 1000)::int8 AS status_expires_ms,
                         COALESCE(f.status_expires_at <= now(), false) AS "status_expired!""#,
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
        Ok(updated.map(ProfileRow::from))
    }
}
