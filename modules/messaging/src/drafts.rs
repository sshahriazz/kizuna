//! Drafts synced across a person's devices (slice 6.4; docs/01 §6.5,
//! docs/03 §5.5).
//!
//! A draft is a Loro document on the apps; this module keeps its updates
//! as they came, sealed by the app with the person's own key (it never
//! reads them), numbered per person and conversation.
//!
//! - **Put** ([`Messaging::put_draft`], one statement): the head row is
//!   bumped (`last_seq + 1`, the row lock orders a person's devices) and
//!   the update stored under that number, if the draft stays within its
//!   byte budget. With `replaces`, the updates up to that number are
//!   deleted in the same statement: the app sends one snapshot holding
//!   everything it had seen (compaction). Updates after it stay; a CRDT
//!   merges them on top.
//! - **Clear** ([`Messaging::clear_draft`]): the head row is locked first,
//!   then every update up to its number deleted, so an update that
//!   committed meanwhile can't be left behind. The head row stays, empty,
//!   so numbers are never reused, and records the number it was cleared
//!   at: an app that had seen less drops its copy before applying more.
//! - **Read**: a person's drafts' heads ([`Messaging::draft_heads`]), and
//!   one draft's head with its updates after a number, in one snapshot
//!   ([`Messaging::draft`]).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Messaging};

/// Names the column in [`draft_aad`].
const DRAFT_AAD_TAG: &[u8] = b"messaging.draft_updates.update_ct";
/// The length of [`draft_aad`]'s result: the tag and three UUIDs.
pub const DRAFT_AAD_LEN: usize = DRAFT_AAD_TAG.len() + 16 * 3;

/// The associated data a draft update is sealed with: the tag, the
/// person, the conversation and the key. An update moved to another
/// person's or conversation's draft doesn't open. (Its number isn't in
/// it: updates of a CRDT may be replayed or reordered harmlessly.)
#[must_use]
pub fn draft_aad(principal: Uuid, channel: Uuid, key: Uuid) -> [u8; DRAFT_AAD_LEN] {
    let mut aad = [0u8; DRAFT_AAD_LEN];
    let (tag, rest) = aad.split_at_mut(DRAFT_AAD_TAG.len());
    tag.copy_from_slice(DRAFT_AAD_TAG);
    rest[..16].copy_from_slice(principal.as_bytes());
    rest[16..32].copy_from_slice(channel.as_bytes());
    rest[32..].copy_from_slice(key.as_bytes());
    aad
}

/// An update to store, sealed.
#[derive(Debug, Clone, Copy)]
pub struct DraftPut<'a> {
    pub principal: Uuid,
    pub channel: Uuid,
    /// The conversation's workspace (none: a DM).
    pub workspace: Option<Uuid>,
    pub key_id: Uuid,
    pub update_ct: &'a [u8],
    pub update_nonce: &'a [u8],
    /// A snapshot replacing the updates up to this number (compaction).
    pub replaces: Option<i64>,
    /// The most ciphertext bytes the draft may hold after this.
    pub max_bytes: i64,
}

/// An update stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftSaved {
    /// Its number.
    pub seq: i64,
    /// Updates the draft holds now.
    pub updates: i32,
    /// Their ciphertext bytes.
    pub bytes: i64,
}

/// A draft's head: where its numbering stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftHead {
    pub channel: Uuid,
    pub workspace: Option<Uuid>,
    /// The newest update's number.
    pub last_seq: i64,
    /// `last_seq` when it was last cleared (0: never).
    pub cleared_seq: i64,
    /// Updates held (0: empty).
    pub updates: i32,
    pub updated_at_ms: i64,
}

/// One stored update, sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRow {
    pub seq: i64,
    pub key_id: Uuid,
    pub update_ct: Vec<u8>,
    pub update_nonce: Vec<u8>,
}

impl Messaging {
    /// Stores `put` in the caller's transaction (`conn`); `None` when the
    /// draft would pass `max_bytes`: then roll back (a replacing put has
    /// deleted rows in the same statement).
    ///
    /// # Errors
    /// The database failed.
    pub async fn put_draft(
        conn: &mut PgConnection,
        put: &DraftPut<'_>,
    ) -> Result<Option<DraftSaved>, Error> {
        let len = i64::try_from(put.update_ct.len()).unwrap_or(i64::MAX);
        if put.replaces.is_some() {
            // The head first, as clearing does: the rows replaced are then
            // locked in the same order by both, and the next statement's
            // snapshot sees every update numbered before this one.
            sqlx::query!(
                "SELECT 1 AS one FROM messaging.drafts
                 WHERE principal_id = $1 AND channel_id = $2 FOR UPDATE",
                put.principal,
                put.channel
            )
            .fetch_optional(&mut *conn)
            .await?;
        }
        let row = sqlx::query!(
            r#"WITH gone AS (
                 DELETE FROM messaging.draft_updates
                 WHERE principal_id = $1 AND channel_id = $2 AND seq <= $9::bigint
                 RETURNING octet_length(update_ct)::bigint AS n
               ), freed AS (
                 SELECT count(*)::integer AS rows, COALESCE(sum(n), 0)::bigint AS bytes FROM gone
               ), head AS (
                 INSERT INTO messaging.drafts AS d
                   (principal_id, channel_id, workspace_id, last_seq, updates, bytes)
                 SELECT $1, $2, $3, 1, 1, $4::bigint WHERE $4::bigint <= $8::bigint
                 ON CONFLICT (principal_id, channel_id) DO UPDATE
                   SET last_seq   = d.last_seq + 1,
                       updates    = d.updates - (SELECT rows FROM freed) + 1,
                       bytes      = d.bytes - (SELECT bytes FROM freed) + EXCLUDED.bytes,
                       updated_at = now()
                   WHERE d.bytes - (SELECT bytes FROM freed) + EXCLUDED.bytes <= $8::bigint
                 RETURNING d.last_seq, d.updates, d.bytes
               ), stored AS (
                 INSERT INTO messaging.draft_updates
                   (principal_id, channel_id, seq, key_id, update_ct, update_nonce)
                 SELECT $1, $2, head.last_seq, $5, $6, $7 FROM head
               )
               SELECT last_seq AS "seq!", updates AS "updates!", bytes AS "bytes!" FROM head"#,
            put.principal,
            put.channel,
            put.workspace,
            len,
            put.key_id,
            put.update_ct,
            put.update_nonce,
            put.max_bytes,
            put.replaces.unwrap_or(0)
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| DraftSaved {
            seq: r.seq,
            updates: r.updates,
            bytes: r.bytes,
        }))
    }

    /// Clears `principal`'s draft of `channel` in the caller's transaction:
    /// its number then, or `None` when there was none with words.
    ///
    /// # Errors
    /// The database failed.
    pub async fn clear_draft(
        conn: &mut PgConnection,
        principal: Uuid,
        channel: Uuid,
    ) -> Result<Option<i64>, Error> {
        // The head first: an update committing meanwhile is waited for,
        // and the next statement's snapshot sees it.
        let Some(head) = sqlx::query!(
            r#"UPDATE messaging.drafts d
               SET updates = 0, bytes = 0, cleared_seq = d.last_seq, updated_at = now()
               WHERE principal_id = $1 AND channel_id = $2
               RETURNING new.last_seq AS "last_seq!", old.updates AS "had!""#,
            principal,
            channel
        )
        .fetch_optional(&mut *conn)
        .await?
        else {
            return Ok(None);
        };
        sqlx::query!(
            "DELETE FROM messaging.draft_updates
             WHERE principal_id = $1 AND channel_id = $2 AND seq <= $3",
            principal,
            channel,
            head.last_seq
        )
        .execute(&mut *conn)
        .await?;
        Ok((head.had > 0).then_some(head.last_seq))
    }

    /// `principal`'s drafts, most recently changed first, at most `limit`
    /// (the empty ones too: an app that holds words for one learns it was
    /// cleared).
    ///
    /// # Errors
    /// The database failed.
    pub async fn draft_heads(&self, principal: Uuid, limit: i64) -> Result<Vec<DraftHead>, Error> {
        let rows = sqlx::query!(
            r#"SELECT channel_id, workspace_id, last_seq, cleared_seq, updates,
                      (extract(epoch FROM updated_at) * 1000)::bigint AS "updated_ms!"
               FROM messaging.drafts
               WHERE principal_id = $1
               ORDER BY updated_at DESC
               LIMIT $2"#,
            principal,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| DraftHead {
                channel: r.channel_id,
                workspace: r.workspace_id,
                last_seq: r.last_seq,
                cleared_seq: r.cleared_seq,
                updates: r.updates,
                updated_at_ms: r.updated_ms,
            })
            .collect())
    }

    /// `principal`'s draft of `channel`: its head and its updates numbered
    /// above `after`, in order, as of one moment; `None` when there was
    /// never one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn draft(
        &self,
        principal: Uuid,
        channel: Uuid,
        after: i64,
    ) -> Result<Option<(DraftHead, Vec<DraftRow>)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT h.workspace_id, h.last_seq, h.cleared_seq, h.updates,
                      (extract(epoch FROM h.updated_at) * 1000)::bigint AS "updated_ms!",
                      u.seq AS "seq?", u.key_id AS "key_id?",
                      u.update_ct AS "update_ct?", u.update_nonce AS "update_nonce?"
               FROM messaging.drafts h
               LEFT JOIN messaging.draft_updates u
                 ON u.principal_id = h.principal_id AND u.channel_id = h.channel_id
                AND u.seq > $3
               WHERE h.principal_id = $1 AND h.channel_id = $2
               ORDER BY u.seq"#,
            principal,
            channel,
            after
        )
        .fetch_all(&self.pool)
        .await?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let head = DraftHead {
            channel,
            workspace: first.workspace_id,
            last_seq: first.last_seq,
            cleared_seq: first.cleared_seq,
            updates: first.updates,
            updated_at_ms: first.updated_ms,
        };
        let updates = rows
            .into_iter()
            .filter_map(|r| {
                Some(DraftRow {
                    seq: r.seq?,
                    key_id: r.key_id?,
                    update_ct: r.update_ct?,
                    update_nonce: r.update_nonce?,
                })
            })
            .collect();
        Ok(Some((head, updates)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_aad_binds_person_conversation_and_key() {
        let (p, c, k) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let aad = draft_aad(p, c, k);
        assert_eq!(aad.len(), DRAFT_AAD_TAG.len() + 48);
        assert!(aad.starts_with(DRAFT_AAD_TAG));
        assert_ne!(draft_aad(c, p, k), aad, "order matters");
        assert_ne!(draft_aad(p, c, p), aad, "the key counts");
    }
}
