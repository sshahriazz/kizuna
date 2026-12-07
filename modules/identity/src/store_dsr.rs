//! What identity keeps about a person, for their data export (slice 14.1).

use uuid::Uuid;

use super::{Store, db};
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
    /// them, by table (`identity.principals`, `identity.external_identities`, `identity.profiles`, `identity.user_preferences`, `identity.devices`, `identity.sessions`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        sqlx::query_scalar::<_, String>(concat!(
            "SELECT jsonb_build_object(",
            "'identity.principals', ",
            rows!("identity.principals", "t.id = $1"),
            ", 'identity.external_identities', ",
            rows!("identity.external_identities", "t.principal_id = $1"),
            ", 'identity.profiles', ",
            rows!("identity.profiles", "t.principal_id = $1"),
            ", 'identity.user_preferences', ",
            rows!("identity.user_preferences", "t.principal_id = $1"),
            ", 'identity.devices', ",
            rows!("identity.devices", "t.principal_id = $1"),
            ", 'identity.sessions', ",
            rows!("identity.sessions", "t.principal_id = $1"),
            ")::text"
        ))
        .bind(principal)
        .fetch_one(&self.pool)
        .await
        .map_err(db)
    }
}
