//! Link cards (slice 11.3; docs/02 §9.43, docs/03 §5.5): the cards of a
//! message's links, kept sealed with the message's key
//! (`messaging.link_cards`, one row per message).
//!
//! - **Set** ([`Messaging::set_link_cards_in`]): in one statement the
//!   row (or none: the cards gone), the message's flags bit5, and the
//!   channel's next seq with a `channel_events` row of kind 8, so resync
//!   returns the message with its cards; never unread. A deleted message
//!   gets none.
//! - **Read** ([`Messaging::link_cards`]): the rows of a page's messages
//!   that have the flag, in one query.
//! - A delete takes them in its own statement (7.1).

use std::collections::HashMap;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, EventKind, Messaging};

/// The AAD tag of a message's sealed cards.
pub const LINK_CARDS_AAD_TAG: &[u8] = b"kizuna/messaging/v1/link_cards";
/// The AAD's length: the tag, channel, message and key.
pub const LINK_CARDS_AAD_LEN: usize = LINK_CARDS_AAD_TAG.len() + 16 * 3;

/// The AAD sealing message `message`'s cards (in `channel`, with `key`).
#[must_use]
pub fn link_cards_aad(channel: Uuid, message: Uuid, key: Uuid) -> [u8; LINK_CARDS_AAD_LEN] {
    let mut aad = [0u8; LINK_CARDS_AAD_LEN];
    let (tag, rest) = aad.split_at_mut(LINK_CARDS_AAD_TAG.len());
    tag.copy_from_slice(LINK_CARDS_AAD_TAG);
    rest[..16].copy_from_slice(channel.as_bytes());
    rest[16..32].copy_from_slice(message.as_bytes());
    rest[32..].copy_from_slice(key.as_bytes());
    aad
}

/// A message's cards, sealed (`messaging.v1.LinkCards`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedCards {
    pub key_id: Uuid,
    pub ct: Vec<u8>,
    pub nonce: Vec<u8>,
}

/// What setting a message's cards did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardsSet {
    /// The channel's seq it took.
    pub seq: i64,
    /// None: a DM.
    pub workspace: Option<Uuid>,
}

impl Messaging {
    /// Sets message `id`'s cards in `channel` (`None`: takes them), in the
    /// caller's transaction; `None` when the message is gone or deleted
    /// (nothing written).
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_link_cards_in(
        conn: &mut PgConnection,
        (channel, id): (Uuid, Uuid),
        cards: Option<&SealedCards>,
    ) -> Result<Option<CardsSet>, Error> {
        let (key, ct, nonce) = match cards {
            Some(c) => (
                Some(c.key_id),
                Some(c.ct.as_slice()),
                Some(c.nonce.as_slice()),
            ),
            None => (None, None, None),
        };
        let row = sqlx::query!(
            r#"WITH flagged AS (
                 UPDATE messaging.messages m
                 SET flags = CASE WHEN $3::uuid IS NULL THEN m.flags & ~32 ELSE m.flags | 32 END
                 WHERE m.channel_id = $1 AND m.id = $2 AND m.deleted_at IS NULL
                 RETURNING m.id
               ), kept AS (
                 INSERT INTO messaging.link_cards (message_id, channel_id, key_id, cards_ct, cards_nonce)
                 SELECT $2, $1, $3, $4, $5 FROM flagged WHERE $3::uuid IS NOT NULL
                 ON CONFLICT (message_id) DO UPDATE
                   SET key_id = excluded.key_id, cards_ct = excluded.cards_ct,
                       cards_nonce = excluded.cards_nonce, fetched_at = now()
               ), dropped AS (
                 DELETE FROM messaging.link_cards
                 WHERE message_id = $2 AND $3::uuid IS NULL AND EXISTS (SELECT 1 FROM flagged)
               ), head AS (
                 UPDATE messaging.channel_heads h
                 SET last_seq = h.last_seq + 1, updated_at = now()
                 WHERE h.channel_id = $1 AND EXISTS (SELECT 1 FROM flagged)
                 RETURNING h.workspace_id, h.last_seq
               ), logged AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $6, $2 FROM head
               )
               SELECT workspace_id, last_seq AS "seq!" FROM head"#,
            channel,
            id,
            key,
            ct,
            nonce,
            EventKind::LinkCards.as_db()
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| CardsSet {
            seq: r.seq,
            workspace: r.workspace_id,
        }))
    }

    /// The sealed cards of messages `ids` that have them.
    ///
    /// # Errors
    /// The database failed.
    pub async fn link_cards(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, SealedCards>, Error> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            "SELECT message_id, key_id, cards_ct, cards_nonce
             FROM messaging.link_cards WHERE message_id = ANY($1)",
            ids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.message_id,
                    SealedCards {
                        key_id: r.key_id,
                        ct: r.cards_ct,
                        nonce: r.cards_nonce,
                    },
                )
            })
            .collect())
    }
}
