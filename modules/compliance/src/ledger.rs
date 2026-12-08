//! The erasure ledger (slice 14.2; docs/03 §11.4): which data keys were
//! destroyed, when and why, with the subject as a hash only. Appended in
//! the transaction that destroys the keys; the app copies each entry to
//! object storage and, after a restore, replays both copies so no key a
//! restored database still holds comes back.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Compliance, Error};

/// Why keys were destroyed (`reason`).
pub const USER_ERASURE: &str = "user_erasure";

/// How `subject_ref` was made (`subject_form`): an HMAC-SHA256 with the
/// server's subject key, so only it can tell whose entry it is.
pub const SUBJECT_HMAC_SHA256: &str = "hmac-sha256";
/// The same without a key (none configured; entries from before the key):
/// anyone with a list of ids could tell whose entry it is.
pub const SUBJECT_SHA256: &str = "sha256";

/// One ledger entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    /// The erasure request's id (one entry each).
    pub id: Uuid,
    pub key_ids: Vec<Uuid>,
    pub reason: String,
    /// A hash of the subject (32 bytes): no personal data.
    pub subject_ref: Vec<u8>,
    /// How it was made: [`SUBJECT_HMAC_SHA256`] or [`SUBJECT_SHA256`].
    pub subject_form: String,
    pub executed_at_ms: i64,
}

impl Compliance {
    /// In the caller's transaction (the one destroying the keys): records
    /// `entry`; a second entry with its id changes nothing (`false`).
    ///
    /// # Errors
    /// The database failed (a malformed `subject_ref`, `subject_form` or
    /// `reason` too).
    pub async fn record_erasure_in(
        conn: &mut PgConnection,
        entry: &LedgerEntry,
    ) -> Result<bool, Error> {
        let done = sqlx::query!(
            "INSERT INTO compliance.erasure_ledger
               (id, key_ids, reason, subject_ref, subject_form, executed_at)
             VALUES ($1, $2, $3, $4, $5, to_timestamp($6::int8 / 1000.0))
             ON CONFLICT (id) DO NOTHING",
            entry.id,
            &entry.key_ids,
            entry.reason,
            entry.subject_ref,
            entry.subject_form,
            entry.executed_at_ms
        )
        .execute(&mut *conn)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Ledger entry `id`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn ledger_entry(&self, id: Uuid) -> Result<Option<LedgerEntry>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, key_ids, reason, subject_ref, subject_form,
                 (extract(epoch FROM executed_at) * 1000)::bigint AS "executed_at_ms!"
               FROM compliance.erasure_ledger WHERE id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| LedgerEntry {
            id: r.id,
            key_ids: r.key_ids,
            reason: r.reason,
            subject_ref: r.subject_ref,
            subject_form: r.subject_form,
            executed_at_ms: r.executed_at_ms,
        }))
    }

    /// Every ledger entry, oldest first (the replay after a restore).
    ///
    /// # Errors
    /// The database failed.
    pub async fn ledger(&self) -> Result<Vec<LedgerEntry>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, key_ids, reason, subject_ref, subject_form,
                 (extract(epoch FROM executed_at) * 1000)::bigint AS "executed_at_ms!"
               FROM compliance.erasure_ledger ORDER BY executed_at, id"#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| LedgerEntry {
                id: r.id,
                key_ids: r.key_ids,
                reason: r.reason,
                subject_ref: r.subject_ref,
                subject_form: r.subject_form,
                executed_at_ms: r.executed_at_ms,
            })
            .collect())
    }
}
