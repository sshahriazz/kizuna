//! Custom status (slice 8.4; docs/03 §5.2): kept on the profile, its text
//! sealed by the caller with the person's own data key ([`status_aad`]),
//! the emoji plain. A status that cleared itself is left out when read,
//! so nothing has to run when it expires.

use kizuna_contract_identity::profiles::Profile;
use sqlx::PgConnection;
use uuid::Uuid;

use super::profiles::Row;
use super::{Store, db};
use crate::Error;

/// Names the column in [`status_aad`].
const STATUS_AAD_TAG: &[u8] = b"identity.profiles.status_text_ct";
/// The length of [`status_aad`]'s result: the tag and two UUIDs.
pub const STATUS_AAD_LEN: usize = STATUS_AAD_TAG.len() + 16 * 2;

/// The associated data a status text is sealed with: the tag, the person
/// and the key. A text moved to another person's profile doesn't open.
#[must_use]
pub fn status_aad(principal: Uuid, key: Uuid) -> [u8; STATUS_AAD_LEN] {
    let mut aad = [0u8; STATUS_AAD_LEN];
    let (tag, rest) = aad.split_at_mut(STATUS_AAD_TAG.len());
    tag.copy_from_slice(STATUS_AAD_TAG);
    rest[..16].copy_from_slice(principal.as_bytes());
    rest[16..].copy_from_slice(key.as_bytes());
    aad
}

/// A status text as kept: sealed with data key `key_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedText {
    pub key_id: Uuid,
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
}

/// A status as kept, its text still sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedStatus {
    /// Empty: none.
    pub emoji: String,
    pub text: Option<SealedText>,
    /// Milliseconds since the epoch; 0: never clears.
    pub expires_at_ms: i64,
}

impl SealedStatus {
    /// The status of a row, unless it has none or it cleared itself.
    pub(super) fn of(
        expired: bool,
        emoji: Option<String>,
        text: Option<SealedText>,
        expires_ms: Option<i64>,
    ) -> Option<Self> {
        if expired || (emoji.is_none() && text.is_none()) {
            return None;
        }
        Some(Self {
            emoji: emoji.unwrap_or_default(),
            text,
            expires_at_ms: expires_ms.unwrap_or(0),
        })
    }
}

/// A profile and its status (`profile.status` left unset: the caller
/// opens the text and fills it in).
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileRow {
    pub profile: Profile,
    pub status: Option<SealedStatus>,
}

/// A status to keep: `None` everywhere clears it.
#[derive(Debug, Clone, Copy, Default)]
pub struct StatusPut<'a> {
    /// Empty or `None`: no emoji.
    pub emoji: Option<&'a str>,
    pub text: Option<&'a SealedText>,
    /// `None`: never clears.
    pub expires_at_ms: Option<i64>,
}

impl Store {
    /// Replaces `id`'s status with `put`, in the caller's transaction
    /// (where the data key was settled); the profile as it is now, or
    /// `None` for nobody (or someone erased).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (a constraint included).
    pub async fn set_status_in(
        conn: &mut PgConnection,
        id: Uuid,
        put: &StatusPut<'_>,
    ) -> Result<Option<ProfileRow>, Error> {
        let emoji = put.emoji.filter(|e| !e.is_empty());
        let none = emoji.is_none() && put.text.is_none();
        let expires = if none { None } else { put.expires_at_ms };
        let row = sqlx::query_as!(
            Row,
            r#"UPDATE identity.profiles f
               SET status_emoji      = $2,
                   status_key_id     = $3,
                   status_text_ct    = $4,
                   status_text_nonce = $5,
                   status_expires_at = to_timestamp($6::int8 / 1000.0),
                   updated_at        = now()
               FROM identity.principals p
               WHERE f.principal_id = $1 AND p.id = f.principal_id AND p.status <> 'erased'
               RETURNING p.id, p.username, p.username_confirmed_at IS NOT NULL AS "confirmed!",
                         f.display_name, f.pronouns, f.title, f.timezone, f.picture_colour, f.avatar_asset_id,
                         f.status_emoji, f.status_key_id, f.status_text_ct, f.status_text_nonce,
                         (extract(epoch FROM f.status_expires_at) * 1000)::int8 AS status_expires_ms,
                         COALESCE(f.status_expires_at <= now(), false) AS "status_expired!""#,
            id,
            emoji,
            put.text.map(|t| t.key_id),
            put.text.map(|t| t.ciphertext.as_slice()),
            put.text.map(|t| t.nonce.as_slice()),
            expires,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(row.map(ProfileRow::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_is_none_when_empty_or_expired() {
        assert_eq!(SealedStatus::of(false, None, None, Some(5)), None);
        assert_eq!(
            SealedStatus::of(true, Some("🌴".into()), None, Some(5)),
            None
        );
        let kept = SealedStatus::of(false, Some("🌴".into()), None, None).unwrap();
        assert_eq!((kept.emoji.as_str(), kept.expires_at_ms), ("🌴", 0));
    }

    #[test]
    fn the_aad_names_the_person_and_the_key() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        assert_ne!(status_aad(a, b), status_aad(b, a));
        assert!(status_aad(a, b).starts_with(STATUS_AAD_TAG));
    }
}
