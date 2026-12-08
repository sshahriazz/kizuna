//! The inbox (slice 13.1; docs/02 §9.11, docs/03 §5.6): mentions, replies
//! to your messages and reactions to them.
//!
//! - **Written with its cause:** a send writes its mentions and its reply
//!   ([`super::send`], one statement), a reaction its notification for the
//!   message's author ([`super::reactions`]; taken back, it's taken away),
//!   each in that transaction. Never the author themselves; one per person
//!   and message for mentions and replies (a mention wins over a reply).
//! - **Only what you can see now:** listing and counting keep the
//!   notifications of channels the person can see (the decision cache, one
//!   check per channel), so a lost permission hides them.
//! - **The text** is the message's, opened for the reader in one batch
//!   (one read, one key load), as the DM list does.

use std::collections::HashMap;

use kizuna_contract_readstate as contract;
use kizuna_module_readstate::{Notification, NotificationKind as Kind, Which};
use uuid::Uuid;

use super::messages::{bytes, created_ms};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// Rounds of reading past notifications the person can't see, at most,
/// before a page is answered short.
const ROUNDS: usize = 4;

fn kind_to_contract(kind: Kind) -> contract::NotificationKind {
    match kind {
        Kind::Mention => contract::NotificationKind::Mention,
        Kind::Reply => contract::NotificationKind::Reply,
        Kind::Reaction => contract::NotificationKind::Reaction,
    }
}

/// `n` as the contract carries it, with its message's text (`None`:
/// unreadable or gone).
pub(super) fn to_contract(n: &Notification, text: Option<String>) -> contract::Notification {
    contract::Notification {
        id: bytes(n.id),
        kind: kind_to_contract(n.kind).into(),
        workspace_id: n.workspace.map(bytes).unwrap_or_default(),
        channel_id: bytes(n.channel),
        message_id: bytes(n.message),
        actor_id: bytes(n.actor),
        emoji: n.emoji.clone().unwrap_or_default(),
        created_at_ms: created_ms(n.id),
        read: n.read,
        unreadable: text.is_none(),
        text: text.unwrap_or_default(),
    }
}

impl Workspaces {
    /// The texts of `ns`' messages, opened for their reader: one read and
    /// one key load for all. Absent: unreadable or gone.
    async fn texts(&self, ns: &[Notification]) -> Result<HashMap<Uuid, String>, Error> {
        self.message_texts(ns.iter().map(|n| (n.channel, n.message)).collect())
            .await
    }

    /// The texts of messages `(channel, message)`, by message id, opened
    /// with their data keys as history does: one read and one key load for
    /// all. Absent: unreadable or gone.
    pub(super) async fn message_texts(
        &self,
        mut wanted: Vec<(Uuid, Uuid)>,
    ) -> Result<HashMap<Uuid, String>, Error> {
        wanted.sort_unstable();
        wanted.dedup();
        let stored = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        Ok(self
            .open_all(stored)
            .await?
            .into_iter()
            .filter(|m| !m.unreadable)
            .filter_map(|m| Some((Uuid::from_slice(&m.id).ok()?, m.body?.text)))
            .collect())
    }

    /// `n` for its reader, its text opened (delivery of one just made).
    ///
    /// # Errors
    /// `Down` when keys can't be had; `Unavailable` when a module fails.
    pub async fn inbox_item(&self, n: &Notification) -> Result<contract::Notification, Error> {
        let mut texts = self.texts(std::slice::from_ref(n)).await?;
        Ok(to_contract(n, texts.remove(&n.message)))
    }

    /// `principal`'s unread notifications per tab, of channels they can
    /// see now.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub async fn inbox_counts(&self, principal: Uuid) -> Result<contract::InboxCounts, Error> {
        let rows = self
            .readstate
            .unread_counts(principal)
            .await
            .map_err(unavailable)?;
        let mut channels: Vec<Uuid> = rows.iter().map(|(c, _, _)| *c).collect();
        channels.sort_unstable();
        channels.dedup();
        let seen: HashMap<Uuid, bool> = channels
            .iter()
            .copied()
            .zip(self.can_see(principal, &channels).await?)
            .collect();
        let mut out = contract::InboxCounts::default();
        for (channel, kind, n) in rows {
            if !seen.get(&channel).copied().unwrap_or(false) {
                continue;
            }
            let n = u32::try_from(n).unwrap_or(u32::MAX);
            out.all = out.all.saturating_add(n);
            let tab = match kind {
                Kind::Mention => &mut out.mentions,
                Kind::Reply => &mut out.replies,
                Kind::Reaction => &mut out.reactions,
            };
            *tab = tab.saturating_add(n);
        }
        Ok(out)
    }

    /// A page of `principal`'s notifications, newest first, with the
    /// counts per tab.
    ///
    /// # Errors
    /// `Invalid` for a malformed cursor; `Down` when keys can't be had;
    /// `Unavailable` when a module fails.
    pub async fn fetch_notifications(
        &self,
        principal: Uuid,
        asked: &contract::FetchNotifications,
    ) -> Result<contract::Notifications, Error> {
        let kind = match asked.kind() {
            contract::NotificationKind::Unspecified => None,
            contract::NotificationKind::Mention => Some(Kind::Mention),
            contract::NotificationKind::Reply => Some(Kind::Reply),
            contract::NotificationKind::Reaction => Some(Kind::Reaction),
        };
        let limit = match asked.limit {
            0 => contract::NOTIFICATIONS_PAGE_DEFAULT,
            n => n.min(contract::NOTIFICATIONS_PAGE_MAX),
        } as usize;
        let mut before = if asked.before_id.is_empty() {
            None
        } else {
            Some(Uuid::from_slice(&asked.before_id).map_err(|_| Error::Invalid(MALFORMED.into()))?)
        };
        // One more than the page says whether there are more; past those
        // in channels the person can't see now, a few rounds at most.
        let want = limit + 1;
        let mut shown: Vec<Notification> = Vec::with_capacity(want);
        for _ in 0..ROUNDS {
            let read = self
                .readstate
                .notifications(
                    principal,
                    kind,
                    before,
                    i64::try_from(want).unwrap_or(i64::MAX),
                )
                .await
                .map_err(unavailable)?;
            let exhausted = read.len() < want;
            before = read.last().map(|n| n.id);
            let mut channels: Vec<Uuid> = read.iter().map(|n| n.channel).collect();
            channels.sort_unstable();
            channels.dedup();
            let seen: HashMap<Uuid, bool> = channels
                .iter()
                .copied()
                .zip(self.can_see(principal, &channels).await?)
                .collect();
            shown.extend(
                read.into_iter()
                    .filter(|n| seen.get(&n.channel).copied().unwrap_or(false)),
            );
            if exhausted || shown.len() >= want {
                break;
            }
        }
        let more = shown.len() > limit;
        shown.truncate(limit);
        let mut texts = self.texts(&shown).await?;
        let notifications = shown
            .iter()
            .map(|n| to_contract(n, texts.remove(&n.message)))
            .collect();
        Ok(contract::Notifications {
            notifications,
            more,
            unread: Some(self.inbox_counts(principal).await?),
        })
    }

    /// Marks `asked`'s notifications of `principal` read or unread; the
    /// change as the other sessions hear it, with the counts now.
    ///
    /// # Errors
    /// `Invalid` for no target or more than one, too many ids, or a
    /// malformed id; `Unavailable` when a module fails.
    pub async fn set_notifications_read(
        &self,
        principal: Uuid,
        asked: &contract::SetNotificationsRead,
    ) -> Result<contract::NotificationsUpdated, Error> {
        let targets = usize::from(!asked.ids.is_empty())
            + usize::from(asked.all)
            + usize::from(!asked.channel_id.is_empty());
        if targets != 1 {
            return Err(Error::Invalid(contract::ONE_TARGET.into()));
        }
        if asked.ids.len() > contract::NOTIFICATION_IDS_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_NOTIFICATIONS.into()));
        }
        let malformed = |_| Error::Invalid(MALFORMED.into());
        let ids = asked
            .ids
            .iter()
            .map(|id| Uuid::from_slice(id).map_err(malformed))
            .collect::<Result<Vec<_>, _>>()?;
        let which = if asked.all {
            Which::All
        } else if asked.channel_id.is_empty() {
            Which::Ids(&ids)
        } else {
            Which::Channel(Uuid::from_slice(&asked.channel_id).map_err(malformed)?)
        };
        self.readstate
            .set_read(principal, which, asked.read)
            .await
            .map_err(unavailable)?;
        Ok(contract::NotificationsUpdated {
            ids: asked.ids.clone(),
            all: asked.all,
            channel_id: asked.channel_id.clone(),
            read: asked.read,
            removed_ids: Vec::new(),
            unread: Some(self.inbox_counts(principal).await?),
        })
    }
}

#[cfg(test)]
#[path = "inbox_tests.rs"]
mod tests;
