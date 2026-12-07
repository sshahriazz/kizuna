//! What messaging keeps about a person besides their messages, for their
//! data export (slice 14.1). Their messages, opened, come from
//! [`Messaging::authored_channels`] and [`Messaging::authored_page`].

use uuid::Uuid;

use crate::edits::Revision;
use crate::{Error, Messaging, Row, Stored};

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

impl Messaging {
    /// What this module keeps about `principal`, for their data export
    /// (14.1; docs/03 §12.2): a JSON object of each table's rows about
    /// them, by table (`messaging.reactions`, `messaging.pins`, `messaging.saved_items`, `messaging.drafts`, `messaging.draft_updates`, `messaging.scheduled_messages`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        Ok(sqlx::query_scalar::<_, String>(concat!(
            "SELECT jsonb_build_object(",
            "'messaging.reactions', ",
            rows!("messaging.reactions", "t.principal_id = $1"),
            ", 'messaging.pins', ",
            rows!("messaging.pins", "t.pinned_by = $1"),
            ", 'messaging.saved_items', ",
            rows!("messaging.saved_items", "t.principal_id = $1"),
            ", 'messaging.drafts', ",
            rows!("messaging.drafts", "t.principal_id = $1"),
            ", 'messaging.draft_updates', ",
            rows!("messaging.draft_updates", "t.principal_id = $1"),
            ", 'messaging.scheduled_messages', ",
            rows!("messaging.scheduled_messages", "t.author_id = $1"),
            ")::text"
        ))
        .bind(principal)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The channels `principal` has written in (any kind, deleted ones
    /// too), for their data export: the author index only.
    ///
    /// # Errors
    /// The database failed.
    pub async fn authored_channels(&self, principal: Uuid) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT DISTINCT channel_id FROM messaging.messages WHERE author_id = $1",
            principal
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Up to `take` of `principal`'s messages in `channel` with a seq above
    /// `after`, oldest first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn authored_page(
        &self,
        channel: Uuid,
        principal: Uuid,
        after: i64,
        take: i64,
    ) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                      body_nonce, body_format, mention_user_ids, mention_role_ids,
                      mention_everyone, mention_here, attachment_ids,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM edited_at) * 1000)::bigint AS "edited_ms?",
                      deleted_at IS NOT NULL AS "deleted!",
                      messaging.reaction_emojis(reaction_summary) AS "reaction_emojis!",
                      messaging.reaction_counts(reaction_summary) AS "reaction_counts!",
                      thread_id, flags
               FROM messaging.messages
               WHERE channel_id = $1 AND author_id = $2 AND seq > $3
               ORDER BY seq
               LIMIT $4"#,
            channel,
            principal,
            after,
            take
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
    }

    /// The earlier words of `channel`'s messages `ids` (edits, 7.1), by
    /// message, oldest revision first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn revisions_of(
        &self,
        channel: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Revision)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT message_id, revision, editor_id, key_id, body_ct, body_nonce,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "replaced_ms!"
               FROM messaging.message_revisions
               WHERE channel_id = $1 AND message_id = ANY($2)
               ORDER BY message_id, revision"#,
            channel,
            ids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.message_id,
                    Revision {
                        revision: r.revision,
                        editor: r.editor_id,
                        key_id: r.key_id,
                        body_ct: r.body_ct,
                        body_nonce: r.body_nonce,
                        replaced_at_ms: r.replaced_ms,
                    },
                )
            })
            .collect())
    }
}
