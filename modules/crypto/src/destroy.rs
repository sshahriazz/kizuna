//! Destroying data keys (slice 14.2; docs/03 §5.9 "Erasure", §11.4):
//! crypto-shredding. A destroyed key's row stays as a tombstone with no
//! wrapped key (`wrapped_dek = NULL`, `destroyed_at`, not active), so
//! "erased" is told apart from "missing"; whatever it sealed, wherever
//! it is stored, can't be opened again.
//!
//! The `_in` steps run in the caller's transaction (the erasure's, with
//! its ledger entry); [`Keys::forget`] then drops the keys from this
//! node's cache once that commits.
//!
//! **No key after the erasure.** A command already past
//! [`Keys::prepare`] when an erasure commits would otherwise store a new
//! key for the person after theirs were destroyed. So the erasure takes
//! the person's transaction-level advisory lock exclusively and marks
//! them in `crypto.erased_principals`; [`Keys::settle`] takes the same
//! lock shared before storing a person's new key and then looks for the
//! mark. A key stored first commits before the erasure's `UPDATE` runs
//! (a new statement under READ COMMITTED sees it, and destroys it); one
//! stored after sees the mark and is refused.

use sqlx::{PgConnection, PgExecutor};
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
        // Waits for transactions storing a new key of theirs to end.
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('crypto.principal:' || $1::uuid::text, 0))",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "INSERT INTO crypto.erased_principals (principal_id) VALUES ($1)
             ON CONFLICT DO NOTHING",
            principal
        )
        .execute(&mut *conn)
        .await?;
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

/// In the caller's transaction: `principal`'s erasure lock, shared (until
/// the transaction ends).
pub(crate) async fn lock_shared(conn: &mut PgConnection, principal: Uuid) -> Result<(), Error> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock_shared(hashtextextended('crypto.principal:' || $1::uuid::text, 0))",
        principal
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Whether `principal` was erased (committed, as `db` sees it).
pub(crate) async fn erased<'c>(db: impl PgExecutor<'c>, principal: Uuid) -> Result<bool, Error> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM crypto.erased_principals WHERE principal_id = $1) AS "erased!""#,
        principal
    )
    .fetch_one(db)
    .await?)
}
