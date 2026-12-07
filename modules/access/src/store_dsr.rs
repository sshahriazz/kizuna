//! What access keeps about a person, for their data export (slice 14.1).

use uuid::Uuid;

use super::Store;
use crate::Error;

/// One table's rows about the person (`$where`, `$1` the person) as a
/// JSON array: every column but ciphertexts, nonces, hashes and object
/// keys (`*_ct`, `*_nonce`, `*_hash`, `*_sha256`, `*object_key`), which
/// are either not theirs to read or opened by the app.
macro_rules! rows {
    ($table:literal, $where:literal) => {
        concat!(
            "(SELECT COALESCE(jsonb_agg(c.r), '[]'::jsonb) FROM ",
            $table,
            " t CROSS JOIN LATERAL (SELECT jsonb_object_agg(k, v) AS r FROM jsonb_each(to_jsonb(t)) AS e(k, v) \
             WHERE k !~ '(_ct|_nonce|_hash|_sha256|object_key)$') c WHERE ",
            $where,
            ")"
        )
    };
}

impl Store {
    /// What this module keeps about `principal`, for their data export
    /// (14.1; docs/03 §12.2): a JSON object of each table's rows about
    /// them, by table (`access.member_roles`, `access.roles`, `access.channel_access`, `access.rules_agreements`, `access.bans`, `access.timeouts`, `access.channel_mutes`, `access.held_messages`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        Ok(sqlx::query_scalar::<_, String>(concat!(
            "SELECT jsonb_build_object(",
            "'access.member_roles', ",
            rows!("access.member_roles", "t.principal_id = $1"),
            ", 'access.roles', ",
            rows!(
                "access.roles",
                "t.id IN (SELECT role_id FROM access.member_roles WHERE principal_id = $1)"
            ),
            ", 'access.channel_access', ",
            rows!(
                "access.channel_access",
                "t.subject_kind = 0 AND t.subject_id = $1"
            ),
            ", 'access.rules_agreements', ",
            rows!("access.rules_agreements", "t.principal_id = $1"),
            ", 'access.bans', ",
            rows!("access.bans", "t.principal_id = $1"),
            ", 'access.timeouts', ",
            rows!("access.timeouts", "t.principal_id = $1"),
            ", 'access.channel_mutes', ",
            rows!("access.channel_mutes", "t.principal_id = $1"),
            ", 'access.held_messages', ",
            rows!("access.held_messages", "t.author_id = $1"),
            ")::text"
        ))
        .bind(principal)
        .fetch_one(&self.pool)
        .await?)
    }
}
