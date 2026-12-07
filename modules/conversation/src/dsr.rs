//! What conversation keeps about a person, for their data export (slice 14.1).

use uuid::Uuid;

use crate::{Conversation, Error};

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

impl Conversation {
    /// What this module keeps about `principal`, for their data export
    /// (14.1; docs/03 §12.2): a JSON object of each table's rows about
    /// them, by table (`conversation.channel_members`, `conversation.channels`, `conversation.dm_pairs`, `conversation.hidden_channels`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        Ok(sqlx::query_scalar::<_, String>(
        concat!(
            "SELECT jsonb_build_object(",
            "'conversation.channel_members', ",
            rows!("conversation.channel_members", "t.principal_id = $1"),
            ", 'conversation.channels', ",
            rows!("conversation.channels", "t.id IN (SELECT channel_id FROM conversation.channel_members WHERE principal_id = $1)"),
            ", 'conversation.dm_pairs', ",
            rows!("conversation.dm_pairs", "t.low_id = $1 OR t.high_id = $1"),
            ", 'conversation.hidden_channels', ",
            rows!("conversation.hidden_channels", "t.principal_id = $1"),
            ")::text"
        ),
        )
        .bind(principal)
        .fetch_one(&self.pool)
        .await?)
    }
}
