//! What a digest gathers (slice 13.4; docs/02 §9.51): the unread mentions
//! and replies told since the last one, in channels the person can still
//! see, and the DMs with unread messages that came since; named, with a
//! short snippet of each message (the owner's decision, 2026-12-08).
//!
//! - **The snippets** are the messages' text opened with their data keys
//!   as history does (one read and one key load for all,
//!   [`Workspaces::message_texts`]): a DM's is its newest message's. That
//!   text leaves kizuna's encryption in the mail. Keys not to be had now:
//!   the digest goes without snippets (logged), as before.
//! - **Made safe for plain text** in [`super::digest_snippet::snippet`].

use std::collections::HashMap;

use kizuna_contract_messaging::mentions as asked_in;
use kizuna_module_conversation::Dm;
use kizuna_module_readstate::Due;
use uuid::Uuid;

use super::digest_snippet::snippet;
use super::digest_text::{DmLine, Gathered, MentionLine};
use super::{Error, Workspaces, unavailable};

/// The most mentions a digest reads.
const MENTIONS_MAX: i64 = 100;

/// A DM with unread messages: how many, and its newest message.
pub(super) type UnreadDm = (Dm, i64, Uuid);

impl Workspaces {
    /// What is new and unread for `principal` since `due.since_ms`.
    pub(super) async fn gather(&self, principal: Uuid, due: Due) -> Result<Gathered, Error> {
        let mentions = self
            .readstate
            .unread_since(principal, due.since_ms, MENTIONS_MAX)
            .await
            .map_err(unavailable)?;
        let mut channels: Vec<Uuid> = mentions.iter().map(|m| m.channel).collect();
        channels.sort_unstable();
        channels.dedup();
        let seen = self.can_see(principal, &channels).await?;
        let visible: Vec<Uuid> = channels
            .iter()
            .zip(seen)
            .filter_map(|(c, ok)| ok.then_some(*c))
            .collect();
        let mentions: Vec<_> = mentions
            .into_iter()
            .filter(|m| visible.contains(&m.channel))
            .collect();
        let dms = self.unread_dms(principal, (due.since_ms, i64::MAX)).await?;

        // The messages' text, opened.
        let mut wanted: Vec<(Uuid, Uuid)> =
            mentions.iter().map(|m| (m.channel, m.message)).collect();
        wanted.extend(dms.iter().map(|(d, _, last)| (d.channel, *last)));
        let texts = self.message_texts(wanted).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "digest snippets not opened: sent without them");
            HashMap::new()
        });

        // Names: people (those mentioned in the snippets too), channels,
        // workspaces.
        let mut people: Vec<Uuid> = mentions.iter().map(|m| m.actor).collect();
        people.push(principal);
        people.extend(dms.iter().flat_map(|(d, _, _)| d.others.iter().copied()));
        for text in texts.values() {
            if let Ok(asked) = asked_in(text) {
                people.extend(asked.users.iter().map(|u| Uuid::from_bytes(*u)));
            }
        }
        people.sort_unstable();
        people.dedup();
        let (profiles, channel_names, workspaces) = tokio::join!(
            self.identity.store().profiles(&people),
            self.conversation.names(&visible),
            self.directory.my_workspaces(principal),
        );
        let names: HashMap<Uuid, String> = profiles
            .map_err(unavailable)?
            .into_iter()
            .filter_map(|p| Some((Uuid::from_slice(&p.principal_id).ok()?, p.display_name)))
            .collect();
        let channel_names = channel_names.map_err(unavailable)?;
        let workspace_names: HashMap<Uuid, String> = workspaces
            .map_err(unavailable)?
            .into_iter()
            .map(|w| (w.id, w.name))
            .collect();
        let name_of = |p: &Uuid| names.get(p).cloned().unwrap_or_else(|| "Someone".into());
        let snippet_of =
            |message: &Uuid| snippet(texts.get(message)?, &|p: Uuid| names.get(&p).cloned());
        Ok(Gathered {
            name: name_of(&principal),
            every: due.every,
            mentions: mentions
                .iter()
                .map(|m| {
                    let place = match (channel_names.get(&m.channel), m.workspace) {
                        (Some(c), Some(w)) => match workspace_names.get(&w) {
                            Some(w) => format!("#{c} ({w})"),
                            None => format!("#{c}"),
                        },
                        (Some(c), None) => format!("#{c}"),
                        (None, _) => "a direct message".to_owned(),
                    };
                    MentionLine {
                        actor: name_of(&m.actor),
                        place,
                        reply: m.reply,
                        snippet: snippet_of(&m.message),
                    }
                })
                .collect(),
            dms: dms
                .iter()
                .map(|(d, unread, last)| DmLine {
                    with: d.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| {
                        d.others.iter().map(&name_of).collect::<Vec<_>>().join(", ")
                    }),
                    unread: *unread,
                    snippet: snippet_of(last),
                })
                .collect(),
        })
    }

    /// `principal`'s DMs with unread messages, the newest of which came
    /// after `since_ms` and before `until_ms`, with how many are unread
    /// and the newest's id.
    pub(super) async fn unread_dms(
        &self,
        principal: Uuid,
        (since_ms, until_ms): (i64, i64),
    ) -> Result<Vec<UnreadDm>, Error> {
        let dms = self
            .conversation
            .dms_of(principal)
            .await
            .map_err(unavailable)?;
        let ids: Vec<Uuid> = dms.iter().map(|d| d.channel).collect();
        let (heads, stored) = tokio::join!(
            self.messaging.unread_heads(&ids),
            self.readstate.states(principal, &ids),
        );
        let newest: HashMap<Uuid, super::unread::Newest> = heads
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.channel_id, (h.last_message_seq, h.last_message_id)))
            .collect();
        let stored = stored
            .map_err(unavailable)?
            .into_iter()
            .map(|s| (s.channel_id, s))
            .collect();
        let joined: Vec<(Uuid, i64)> = dms.iter().map(|d| (d.channel, d.joined_at_ms)).collect();
        let read = self.read_positions(&joined, &newest, &stored).await?;
        Ok(dms
            .into_iter()
            .filter_map(|d| {
                let (head, last) = *newest.get(&d.channel)?;
                let unread = head - read.get(&d.channel).copied().unwrap_or(head);
                let last = last?;
                let at = super::messages::created_ms(last);
                let fresh = at > since_ms && at < until_ms;
                (unread > 0 && fresh).then_some((d, unread, last))
            })
            .collect())
    }
}
