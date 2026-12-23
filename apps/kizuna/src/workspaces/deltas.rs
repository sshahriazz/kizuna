//! Resync in one round trip (slice 2.4; ADR 035, docs/02 §9.2): the app's
//! cursors in, back only the channels that moved on.
//!
//! - **Who may ask:** a signed-in person, for channels they can see now
//!   (the decision cache, as subscribing: one check per channel, cached).
//!   Unknown, malformed and unseen channels are refused alike.
//! - **What comes back** is messaging's ([`Messaging::deltas`]): for each
//!   channel past its cursor its head; for an open one the messages since
//!   (opened as history opens them, keys loaded together, with the
//!   originals their replies quote that aren't among them: 7.2,
//!   `ChannelDelta.quoted`), and the older messages whose reactions
//!   changed (7.3, `ChannelDelta.updated`, the reader's own marked; a
//!   message that got a thread, 9.3), the reader's own messages with the
//!   keys their sends went with (O7, [`super::sent_keys`]), their
//!   threads' summaries (`ChannelDelta.threads`), which of them the
//!   reader saved (7.5, `ChannelDelta.saved`; one read for every
//!   channel), which of those threads they follow (G107,
//!   `ChannelDelta.followed`; one read for every channel), or `reload`
//!   when the event log can't cover the gap.
//! - **Every saved item in each open channel** (G37, `ChannelDeltas.saved`),
//!   moved on or not, read alongside the deltas on the saved items' key
//!   prefix: the app learns the mark of every message it holds there, not
//!   only of those past its cursor. A channel with more than
//!   `SAVED_IN_CHANNEL_MAX` is left out.
//! - **Bounds:** at most `DELTAS_CURSORS_MAX` cursors, of which at most
//!   `SUBSCRIBE_MAX` open, and at most `HISTORY_PAGE_MAX` messages per
//!   channel: one reply never holds more than an open page per open
//!   channel.
//!
//! [`Messaging::deltas`]: kizuna_module_messaging::Messaging::deltas

use kizuna_contract_messaging as contract;
use kizuna_module_messaging::{Cursor, Head, Since};
use uuid::Uuid;

use super::messages::{bytes, created_ms};
use super::saved::item_of;
use super::{Error, Workspaces, unavailable};

/// `head` as the contract carries it.
fn advanced(head: &Head) -> contract::ChannelHeadAdvanced {
    let seq = |s: i64| u64::try_from(s).unwrap_or(0);
    contract::ChannelHeadAdvanced {
        workspace_id: head.workspace_id.map(bytes).unwrap_or_default(),
        channel_id: bytes(head.channel_id),
        last_seq: seq(head.last_seq),
        last_message_seq: seq(head.last_message_seq),
        last_message_id: head.last_message_id.map(bytes).unwrap_or_default(),
        last_message_at_ms: head.last_message_id.map_or(0, created_ms),
        pin_count: u32::try_from(head.pin_count).unwrap_or(0),
    }
}

impl Workspaces {
    /// What changed past `asked`'s cursors, for `principal`.
    ///
    /// # Errors
    /// `Invalid` (`TOO_MANY_CHANNELS`) past the bounds; `Down` when keys
    /// can't be had; `Unavailable` when a module fails.
    pub async fn fetch_channel_deltas(
        &self,
        principal: Uuid,
        asked: &contract::FetchChannelDeltas,
    ) -> Result<contract::ChannelDeltas, Error> {
        let open = asked.cursors.iter().filter(|c| c.open).count();
        if asked.cursors.len() > contract::DELTAS_CURSORS_MAX || open > contract::SUBSCRIBE_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_CHANNELS.into()));
        }
        let mut cursors: Vec<Cursor> = Vec::with_capacity(asked.cursors.len());
        let mut refused = Vec::new();
        for c in &asked.cursors {
            match Uuid::from_slice(&c.channel_id) {
                Ok(channel) if !cursors.iter().any(|k| k.channel == channel) => {
                    cursors.push(Cursor {
                        channel,
                        after: i64::try_from(c.last_seq).unwrap_or(i64::MAX),
                        open: c.open,
                    });
                }
                Ok(_) => {}
                Err(_) => refused.push(c.channel_id.clone()),
            }
        }
        let ids: Vec<Uuid> = cursors.iter().map(|c| c.channel).collect();
        let seen = self.can_see(principal, &ids).await?;
        let mut allowed = Vec::with_capacity(cursors.len());
        for (cursor, ok) in cursors.into_iter().zip(seen) {
            if ok {
                allowed.push(cursor);
            } else {
                refused.push(bytes(cursor.channel));
            }
        }
        let page = usize::try_from(contract::HISTORY_PAGE_MAX).unwrap_or(usize::MAX);
        // Every saved item of the reader's in each open channel (G37), with
        // the deltas: the app learns the mark of every message it holds.
        let open: Vec<Uuid> = allowed
            .iter()
            .filter(|c| c.open)
            .map(|c| c.channel)
            .collect();
        let (deltas, saved_in) = tokio::try_join!(
            async {
                self.messaging
                    .deltas(&allowed, page)
                    .await
                    .map_err(unavailable)
            },
            async {
                self.messaging
                    .saved_in(principal, &open, contract::SAVED_IN_CHANNEL_MAX)
                    .await
                    .map_err(unavailable)
            },
        )?;
        // Every channel's messages open together: one key load for all.
        // Per channel: how many new, then how many updated.
        let mut counts: Vec<(usize, usize)> = Vec::with_capacity(deltas.len());
        let mut stored = Vec::new();
        let mut channels = Vec::with_capacity(deltas.len());
        for d in deltas {
            let mut out = contract::ChannelDelta {
                head: Some(advanced(&d.head)),
                ..contract::ChannelDelta::default()
            };
            match d.since {
                None => counts.push((0, 0)),
                Some(Since::Reload) => {
                    out.reload = true;
                    counts.push((0, 0));
                }
                Some(Since::Messages { created, updated }) => {
                    counts.push((created.len(), updated.len()));
                    stored.extend(created);
                    stored.extend(updated);
                }
            }
            channels.push(out);
        }
        let (mut opened, quoted) = self.open_with_quoted(stored).await?;
        self.mark_own(principal, &mut opened).await?;
        // Their threads' summaries (9.3), which of them the reader saved
        // (7.5) and which threads they follow (G107): one read each for
        // every channel, together.
        let shown: Vec<&contract::ChatMessage> = opened.iter().collect();
        let (summaries, saved, followed) = tokio::try_join!(
            self.summaries_of(&shown),
            self.saved_marks(principal, &shown),
            self.followed_marks(principal, &shown)
        )?;
        let mut opened = opened.into_iter();
        for (out, (new, updated)) in channels.iter_mut().zip(counts) {
            out.messages = opened.by_ref().take(new).collect();
            out.updated = opened.by_ref().take(updated).collect();
            let channel = out.head.as_ref().map(|h| h.channel_id.clone());
            out.threads = summaries
                .iter()
                .filter(|s| Some(&s.channel_id) == channel.as_ref())
                .cloned()
                .collect();
            out.saved = saved
                .iter()
                .filter(|s| Some(&s.channel_id) == channel.as_ref())
                .cloned()
                .collect();
            out.followed = followed
                .iter()
                .filter(|(c, _)| Some(c) == channel.as_ref())
                .map(|(_, root)| root.clone())
                .collect();
        }
        // Each original goes with its channel's delta.
        for q in quoted {
            if let Some(out) = channels.iter_mut().find(|d| {
                d.head
                    .as_ref()
                    .is_some_and(|h| h.channel_id == q.channel_id)
            }) {
                out.quoted.push(q);
            }
        }
        let saved = saved_in
            .into_iter()
            .map(|(channel, items)| contract::ChannelSaved {
                channel_id: bytes(channel),
                items: items.iter().map(item_of).collect(),
            })
            .collect();
        Ok(contract::ChannelDeltas {
            channels,
            refused,
            saved,
        })
    }
}
