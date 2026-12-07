//! Erasing a person (slice 14.2; docs/03 §11.4 step 5): what stays is a
//! pseudonymous "Deleted user" shell (their id, so history stays whole),
//! with the username replaced, the profile wiped, and their sign-in
//! identities, devices, sessions and preferences deleted. The principal
//! is marked `erased`, so nothing signs in as them again.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Store, db};
use crate::Error;

/// The name an erased person is shown with.
pub const DELETED_NAME: &str = "Deleted user";

/// What erasing a person ended or left to clean up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Erased {
    /// Their sessions that were live (to close their connections).
    pub sessions: Vec<Uuid>,
    /// Their profile picture, if they had one (the app deletes it).
    pub avatar: Option<Uuid>,
}

/// The username an erased person is left with: `deleted.` and 24 hex
/// digits of their id (unique, and fits `[a-z0-9_.]{3,32}`).
#[must_use]
pub fn erased_username(principal: Uuid) -> String {
    let hex = principal.simple().to_string();
    format!("deleted.{}", &hex[hex.len() - 24..])
}

impl Store {
    /// `principal`'s sign-in identities: `(issuer, subject)`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn sign_in_ids(&self, principal: Uuid) -> Result<Vec<(String, String)>, Error> {
        let rows = sqlx::query!(
            "SELECT issuer, subject FROM identity.external_identities WHERE principal_id = $1",
            principal
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(|r| (r.issuer, r.subject)).collect())
    }

    /// In the caller's transaction: erases `principal` as the module docs
    /// say. Safe to repeat (a second time finds nothing left to end).
    ///
    /// # Errors
    /// The database failed.
    pub async fn erase_in(conn: &mut PgConnection, principal: Uuid) -> Result<Erased, Error> {
        let sessions = sqlx::query_scalar!(
            "UPDATE identity.sessions SET revoked_at = now(), revoke_reason = 'erasure'
             WHERE principal_id = $1 AND revoked_at IS NULL
             RETURNING id",
            principal
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM identity.sessions WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM identity.devices WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM identity.external_identities WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM identity.user_preferences WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        let avatar = sqlx::query_scalar!(
            r#"WITH old AS (
                 SELECT avatar_asset_id FROM identity.profiles WHERE principal_id = $1 FOR UPDATE
               )
               UPDATE identity.profiles
               SET display_name = $2, avatar_asset_id = NULL, pronouns = NULL, title = NULL,
                   timezone = NULL, key_id = NULL, bio_ct = NULL, bio_nonce = NULL,
                   status_emoji = NULL, status_text_ct = NULL, status_text_nonce = NULL,
                   status_key_id = NULL, status_expires_at = NULL, updated_at = now()
               WHERE principal_id = $1
               RETURNING (SELECT avatar_asset_id FROM old) AS avatar"#,
            principal,
            DELETED_NAME
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .flatten();
        sqlx::query!(
            "UPDATE identity.principals
             SET username = $2, status = 'erased', erased_at = coalesce(erased_at, now()),
                 updated_at = now()
             WHERE id = $1",
            principal,
            erased_username(principal)
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(Erased { sessions, avatar })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_erased_username_is_valid_and_unique_per_person() {
        let a = erased_username(Uuid::now_v7());
        let b = erased_username(Uuid::now_v7());
        assert_ne!(a, b);
        for name in [a, b] {
            assert!(name.len() <= 32 && name.starts_with("deleted."));
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
            );
        }
    }
}
