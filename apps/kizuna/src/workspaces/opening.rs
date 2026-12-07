//! Opening stored messages for a reader (history 6.2, resync 2.4, replies
//! 7.2): history, resync and a reply's quote all come through here.
//!
//! - **Keys load together:** one query and one Transit batch call for
//!   those not cached (`Keys::load`); cached keys never reach OpenBao.
//!   OpenBao down with a key not cached refuses the whole lot as
//!   unavailable; never part of it in the clear and part missing.
//! - **Each body** opens with its row's AAD (channel, id, author, kind,
//!   key: `kizuna_module_messaging::body_aad`), then decodes as the
//!   contract's `Body` (default and reply) or `SystemEvent`. A message
//!   whose key is gone (destroyed, docs/03 §11.4) comes back `unreadable`,
//!   in its place. So does one that fails to open or decode, which also
//!   means the row was altered or is broken: that is logged as an error,
//!   and the rest is unaffected.
//! - **Tombstones** (7.1): a deleted message keeps its place (id, seq,
//!   author, kind, reply_to) with `deleted` set and nothing to open; an
//!   edited one carries `edited_at_ms`.
//! - **Files** (11.1): a page's files are read in one query and their
//!   names opened in the same key load ([`super::files::shown`]).
//! - **Link cards** (11.3): those of a page's messages that have them are
//!   read in one query and opened in the same key load
//!   ([`super::link_cards::open_cards`]).
//! - **Quotes** ([`Workspaces::open_with_quoted`]): the originals a page's
//!   replies quote that aren't in it are read by `(channel, id)` in one
//!   statement and opened with the page, in the same key load.

use std::collections::{HashMap, HashSet};

use kizuna_contract_messaging::{self as contract, Message as _};
use kizuna_module_crypto::DataKey;
use kizuna_module_messaging::{BODY_FORMAT_PROTO, Kind, Stored, body_aad};
use uuid::Uuid;

use super::messages::{CANT_READ_NOW, bytes};
use super::{Error, Workspaces, unavailable};

/// `m` as the contract carries it: opened with `key`, or unreadable.
fn opened(m: Stored, key: Option<&DataKey>) -> contract::ChatMessage {
    let kind = match m.kind {
        Kind::Default => contract::MessageKind::Default,
        Kind::Reply => contract::MessageKind::Reply,
        Kind::System => contract::MessageKind::System,
    };
    let mut out = contract::ChatMessage {
        channel_id: bytes(m.channel_id),
        id: bytes(m.id),
        seq: u64::try_from(m.seq).unwrap_or(0),
        author_id: bytes(m.author_id),
        kind: kind.into(),
        created_at_ms: m.created_at_ms,
        reply_to_id: m.reply_to.map(bytes).unwrap_or_default(),
        edited_at_ms: m.edited_at_ms.unwrap_or(0),
        // Its thread, or the thread a copy came from (9.3), even deleted.
        thread_id: m.thread.map(bytes).unwrap_or_default(),
        sent_from_thread_id: m.sent_from_thread.map(bytes).unwrap_or_default(),
        pinned: m.pinned,
        ..contract::ChatMessage::default()
    };
    if m.deleted {
        // A tombstone (7.1): its place, nothing of what it said.
        out.deleted = true;
        return out;
    }
    super::mentions::set(&mut out, &m.mentions);
    // Their counts (7.3); whose they are is the reader's (`mark_mine`).
    out.reactions = m
        .reactions
        .iter()
        .map(|(emoji, count)| contract::ReactionCount {
            emoji: emoji.clone(),
            count: *count,
            me: false,
        })
        .collect();
    let Some(key) = key else {
        // Its key is destroyed (or missing): kept in its place, unreadable.
        out.unreadable = true;
        return out;
    };
    let aad = body_aad(m.channel_id, m.id, m.author_id, m.kind, m.key_id);
    let decoded = key
        .open(&m.body_ct, &m.body_nonce, &aad)
        .ok()
        .filter(|_| m.body_format == BODY_FORMAT_PROTO)
        .and_then(|plain| {
            if m.kind.has_body() {
                contract::Body::decode(plain.as_slice())
                    .ok()
                    .map(|b| out.body = Some(b))
            } else {
                contract::SystemEvent::decode(plain.as_slice())
                    .ok()
                    .map(|e| out.system = Some(e))
            }
        });
    if decoded.is_none() {
        tracing::error!(
            channel = %m.channel_id,
            message = %m.id,
            seq = m.seq,
            key = %m.key_id,
            "a stored message failed its integrity check or doesn't decode: altered or broken"
        );
        out.unreadable = true;
    }
    out
}

/// The originals `stored`'s replies quote that aren't among them, each
/// once, as `(channel, id)`.
fn missing_quotes(stored: &[Stored]) -> Vec<(Uuid, Uuid)> {
    let have: HashSet<(Uuid, Uuid)> = stored.iter().map(|m| (m.channel_id, m.id)).collect();
    let mut wanted: Vec<(Uuid, Uuid)> = stored
        .iter()
        .filter_map(|m| m.reply_to.map(|to| (m.channel_id, to)))
        .filter(|pair| !have.contains(pair))
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    wanted
}

impl Workspaces {
    /// `stored` opened, in order: their keys loaded together (one query
    /// and one Transit batch call for those not cached), each body opened
    /// or marked unreadable.
    ///
    /// # Errors
    /// `Down` when keys can't be had (not set up, or OpenBao down and a key
    /// not cached); `Unavailable` when a module fails.
    pub(super) async fn open_all(
        &self,
        stored: Vec<Stored>,
    ) -> Result<Vec<contract::ChatMessage>, Error> {
        if stored.is_empty() {
            return Ok(Vec::new());
        }
        let vault = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        // Their files (11.1), read together; their names open in the same
        // key load as the bodies.
        let file_ids: Vec<Uuid> = stored
            .iter()
            .flat_map(|m| m.attachments.iter().copied())
            .collect();
        let files = if file_ids.is_empty() {
            Vec::new()
        } else {
            self.media.get(&file_ids).await.map_err(unavailable)?
        };
        // Their link cards (11.3), sealed with their keys.
        let carded: Vec<Uuid> = stored
            .iter()
            .filter(|m| m.link_cards && !m.deleted)
            .map(|m| m.id)
            .collect();
        let cards = if carded.is_empty() {
            HashMap::new()
        } else {
            self.messaging
                .link_cards(&carded)
                .await
                .map_err(unavailable)?
        };
        // A tombstone has nothing to open.
        let mut ids: Vec<Uuid> = stored
            .iter()
            .filter(|m| !m.deleted)
            .map(|m| m.key_id)
            .collect();
        ids.extend(files.iter().map(|f| f.key_id));
        ids.extend(cards.values().map(|c| c.key_id));
        ids.sort_unstable();
        ids.dedup();
        let keys = vault.load(&ids).await.map_err(|e| match e {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
            other => unavailable(other),
        })?;
        let files: HashMap<Uuid, contract::Attachment> = files
            .iter()
            .map(|f| (f.id, super::files::shown(f, keys.get(&f.key_id))))
            .collect();
        Ok(stored
            .into_iter()
            .map(|m| {
                let attachments: Vec<contract::Attachment> = m
                    .attachments
                    .iter()
                    .filter_map(|id| files.get(id).cloned())
                    .collect();
                let key = keys.get(&m.key_id);
                let at = (m.channel_id, m.id);
                let mut out = opened(m, key);
                out.attachments = attachments;
                if let Some(sealed) = cards.get(&at.1).filter(|_| !out.unreadable) {
                    out.link_cards = super::link_cards::open_cards(sealed, &keys, at);
                }
                out
            })
            .collect())
    }

    /// `stored` opened, in order, and the originals their replies quote
    /// that aren't among them (in no particular order): read in one
    /// statement, opened in the same key load.
    ///
    /// # Errors
    /// As [`Workspaces::open_all`].
    pub(super) async fn open_with_quoted(
        &self,
        stored: Vec<Stored>,
    ) -> Result<(Vec<contract::ChatMessage>, Vec<contract::ChatMessage>), Error> {
        let wanted = missing_quotes(&stored);
        let quoted = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let n = stored.len();
        let mut all = stored;
        all.extend(quoted);
        let mut opened = self.open_all(all).await?;
        let quoted = opened.split_off(n);
        Ok((opened, quoted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(channel: Uuid, id: Uuid, reply_to: Option<Uuid>) -> Stored {
        Stored {
            channel_id: channel,
            id,
            seq: 1,
            author_id: Uuid::nil(),
            kind: if reply_to.is_some() {
                Kind::Reply
            } else {
                Kind::Default
            },
            reply_to,
            mentions: kizuna_module_messaging::Mentions::default(),
            attachments: Vec::new(),
            key_id: Uuid::nil(),
            body_ct: Vec::new(),
            body_nonce: Vec::new(),
            body_format: BODY_FORMAT_PROTO,
            created_at_ms: 0,
            edited_at_ms: None,
            deleted: false,
            pinned: false,
            reactions: Vec::new(),
            thread: None,
            sent_from_thread: None,
            link_cards: false,
        }
    }

    #[test]
    fn only_quotes_outside_the_page_are_read_and_each_once() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let (inside, outside, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let page = [
            stored(a, inside, None),
            stored(a, Uuid::now_v7(), Some(inside)),
            stored(a, Uuid::now_v7(), Some(outside)),
            stored(a, Uuid::now_v7(), Some(outside)),
            stored(b, Uuid::now_v7(), Some(other)),
        ];
        let mut expected = vec![(a, outside), (b, other)];
        expected.sort_unstable();
        assert_eq!(missing_quotes(&page), expected);
        assert!(missing_quotes(&[]).is_empty());
    }

    #[test]
    fn a_tombstone_opens_without_a_key_and_says_nothing() {
        let (c, id, to) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut m = stored(c, id, Some(to));
        m.deleted = true;
        m.edited_at_ms = Some(7);
        m.reactions = vec![("👍".into(), 1)];
        let out = opened(m, None);
        assert!(out.deleted && !out.unreadable);
        assert!(out.body.is_none() && out.reactions.is_empty());
        assert_eq!((out.reply_to_id, out.edited_at_ms), (bytes(to), 7));
    }

    #[test]
    fn without_a_key_a_message_keeps_its_place_and_its_reply_to() {
        let (c, id, to) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let out = opened(stored(c, id, Some(to)), None);
        assert!(out.unreadable && out.body.is_none());
        assert_eq!(out.kind(), contract::MessageKind::Reply);
        assert_eq!(out.reply_to_id, bytes(to));
    }
}
