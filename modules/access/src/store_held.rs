//! Messages automod's word filter held (slice 10.4; docs/03 §5.3):
//! kept sealed (the caller seals), a workspace's queue, an author's own
//! (their data export), and the decision, in the caller's transaction.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Store, reason};
use crate::Error;

/// A message held for review, sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRow {
    pub id: Uuid,
    pub workspace: Uuid,
    pub channel: Uuid,
    pub author: Uuid,
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub reply_to: Option<Uuid>,
    pub attachments: Vec<Uuid>,
    pub matched: String,
    pub status: String,
    pub decided_by: Option<Uuid>,
    pub decided_at_ms: Option<i64>,
    pub reason: Option<String>,
    pub message_id: Option<Uuid>,
}

impl Store {
    /// Keeps a held message (sealed by the caller), in the caller's
    /// transaction (with its data key settled).
    ///
    /// # Errors
    /// The database failed.
    pub async fn hold_in(conn: &mut PgConnection, held: &HeldRow) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO access.held_messages
               (id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                reply_to_id, attachment_ids, rule, matched)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'word_filter', $10)",
            held.id,
            held.workspace,
            held.channel,
            held.author,
            held.key_id,
            &held.body_ct,
            &held.body_nonce,
            held.reply_to,
            &held.attachments,
            held.matched
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// `workspace`'s pending held messages, oldest first, after `after`, at
    /// most `limit`, and how many are pending.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_messages(
        &self,
        workspace: Uuid,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<(Vec<HeldRow>, i64), Error> {
        let rows = sqlx::query!(
            r#"SELECT id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                      reply_to_id, attachment_ids, matched, status, decided_by,
                      (extract(epoch FROM decided_at) * 1000)::int8 AS decided_at_ms,
                      reason, message_id
               FROM access.held_messages
               WHERE workspace_id = $1 AND status = 'pending' AND ($2::uuid IS NULL OR id > $2)
               ORDER BY id LIMIT $3"#,
            workspace,
            after,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM access.held_messages
               WHERE workspace_id = $1 AND status = 'pending'"#,
            workspace
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((
            rows.into_iter()
                .map(|r| HeldRow {
                    id: r.id,
                    workspace: r.workspace_id,
                    channel: r.channel_id,
                    author: r.author_id,
                    key_id: r.key_id,
                    body_ct: r.body_ct,
                    body_nonce: r.body_nonce,
                    reply_to: r.reply_to_id,
                    attachments: r.attachment_ids,
                    matched: r.matched,
                    status: r.status,
                    decided_by: r.decided_by,
                    decided_at_ms: r.decided_at_ms,
                    reason: r.reason,
                    message_id: r.message_id,
                })
                .collect(),
            total,
        ))
    }

    /// Every message of `author`'s that was held, whatever was decided,
    /// oldest first (their data export; a rejected one's body is empty).
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_by(&self, author: Uuid) -> Result<Vec<HeldRow>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                      reply_to_id, attachment_ids, matched, status, decided_by,
                      (extract(epoch FROM decided_at) * 1000)::int8 AS decided_at_ms,
                      reason, message_id
               FROM access.held_messages
               WHERE author_id = $1
               ORDER BY id"#,
            author
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| HeldRow {
                id: r.id,
                workspace: r.workspace_id,
                channel: r.channel_id,
                author: r.author_id,
                key_id: r.key_id,
                body_ct: r.body_ct,
                body_nonce: r.body_nonce,
                reply_to: r.reply_to_id,
                attachments: r.attachment_ids,
                matched: r.matched,
                status: r.status,
                decided_by: r.decided_by,
                decided_at_ms: r.decided_at_ms,
                reason: r.reason,
                message_id: r.message_id,
            })
            .collect())
    }

    /// One held message, locked for its decision, in the caller's
    /// transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_one_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<HeldRow>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                      reply_to_id, attachment_ids, matched, status, decided_by,
                      (extract(epoch FROM decided_at) * 1000)::int8 AS decided_at_ms,
                      reason, message_id
               FROM access.held_messages WHERE id = $1 FOR UPDATE"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| HeldRow {
            id: r.id,
            workspace: r.workspace_id,
            channel: r.channel_id,
            author: r.author_id,
            key_id: r.key_id,
            body_ct: r.body_ct,
            body_nonce: r.body_nonce,
            reply_to: r.reply_to_id,
            attachments: r.attachment_ids,
            matched: r.matched,
            status: r.status,
            decided_by: r.decided_by,
            decided_at_ms: r.decided_at_ms,
            reason: r.reason,
            message_id: r.message_id,
        }))
    }

    /// Decides a pending held message, in the caller's transaction:
    /// approved (posted as `message_id`) or rejected (its body emptied).
    /// Whether it was pending.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a long reason.
    pub async fn decide_held_in(
        conn: &mut PgConnection,
        id: Uuid,
        approved: Option<Uuid>,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<bool, Error> {
        reason(why)?;
        let done = sqlx::query!(
            "UPDATE access.held_messages
             SET status = CASE WHEN $2::uuid IS NULL THEN 'rejected' ELSE 'approved' END,
                 message_id = $2, reason = $3, decided_by = $4, decided_at = now(),
                 body_ct = CASE WHEN $2::uuid IS NULL THEN ''::bytea ELSE body_ct END
             WHERE id = $1 AND status = 'pending'",
            id,
            approved,
            why,
            by
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(done > 0)
    }
}
