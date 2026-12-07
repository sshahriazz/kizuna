//! What the directory keeps about a person, for their data export (slice 14.1).

use uuid::Uuid;

use crate::{Directory, Error};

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

impl Directory {
    /// What this module keeps about `principal`, for their data export
    /// (14.1; docs/03 §12.2): a JSON object of each table's rows about
    /// them, by table (`directory.members`, `directory.workspaces`, `directory.invites`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        Ok(sqlx::query_scalar::<_, String>(concat!(
            "SELECT jsonb_build_object(",
            "'directory.members', ",
            rows!("directory.members", "t.principal_id = $1"),
            ", 'directory.workspaces', ",
            rows!("directory.workspaces", "t.owner_id = $1"),
            ", 'directory.invites', ",
            rows!(
                "directory.invites",
                "t.created_by = $1 OR t.invitee_id = $1"
            ),
            ")::text"
        ))
        .bind(principal)
        .fetch_one(&self.pool)
        .await?)
    }
}
