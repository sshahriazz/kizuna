//! Destroying data keys (slice 14.2; docs/03 §5.9 "Erasure", §11.4):
//! crypto-shredding. A destroyed key's row stays as a tombstone with no
//! wrapped key (`wrapped_dek = NULL`, `destroyed_at`, not active), so
//! "erased" is told apart from "missing"; whatever it sealed, wherever
//! it is stored, can't be opened again.
//!
//! The `_in` steps run in the caller's transaction (the erasure's, with
//! its ledger entry); [`Keys::forget`] then drops the keys from this
//! node's cache once that commits.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Keys, Owner};

impl Keys {
    /// In the caller's transaction: destroys every key of `principal`
    /// (what they wrote in each workspace, and their personal key); the
    /// ids destroyed now (none on a repeat).
    ///
    /// # Errors
    /// [`Error::Database`].
    pub async fn destroy_person_in(
        conn: &mut PgConnection,
        principal: Uuid,
    ) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "UPDATE crypto.data_keys
             SET wrapped_dek = NULL, destroyed_at = now(), active = false
             WHERE principal_id = $1 AND scope IN (1, 2) AND destroyed_at IS NULL
             RETURNING id",
            principal
        )
        .fetch_all(&mut *conn)
        .await?)
    }

    /// In the caller's transaction: destroys keys `ids` if they aren't
    /// already (the erasure ledger's replay after a restore); the ids
    /// destroyed now.
    ///
    /// # Errors
    /// [`Error::Database`].
    pub async fn destroy_in(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<Uuid>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            "UPDATE crypto.data_keys
             SET wrapped_dek = NULL, destroyed_at = now(), active = false
             WHERE id = ANY($1) AND destroyed_at IS NULL
             RETURNING id",
            ids
        )
        .fetch_all(&mut *conn)
        .await?)
    }

    /// Once the destruction committed: keys `ids` and `principal`'s active
    /// keys leave this node's cache (unwrapped keys are wiped as they go).
    pub fn forget(&self, ids: &[Uuid], principal: Uuid) {
        for id in ids {
            self.deks.invalidate(id);
        }
        let theirs: Vec<Owner> = self
            .active
            .iter()
            .filter(|(owner, id)| {
                ids.contains(id)
                    || matches!(
                        **owner,
                        Owner::Author { principal: p, .. } | Owner::Personal(p) if p == principal
                    )
            })
            .map(|(owner, _)| *owner)
            .collect();
        for owner in theirs {
            self.active.invalidate(&owner);
        }
    }
}
