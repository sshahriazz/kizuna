//! Link cards (slice 11.3; docs/02 §9.43): owner decision 2026-12-07, the
//! server fetches a message's links' pages after it commits, through the
//! isolated fetcher ([`crate::link_cards`]), and keeps their cards sealed
//! with the message's key.
//!
//! - **Enqueued** ([`enqueue_in`]) in the send's or edit's transaction,
//!   when the body has links (an edit also when it had cards): a durable
//!   job ([`LINK_CARDS`], its own queue), args the ids only (a link is
//!   message content: never in a job, never logged).
//! - **The job** ([`Workspaces::make_link_cards`]) reads the message as it
//!   is now, its workspace's setting (admins can turn cards off: then
//!   nothing is fetched), fetches its first links' cards (cached per
//!   link), seals them with the message's key and stores them with the
//!   channel's next seq ([`Messaging::set_link_cards_in`]); nothing when
//!   they're as they were, or the message is gone. Repeated or concurrent
//!   runs agree: the last stored is the body's cards now.
//! - **Read:** every read opens them with the message ([`open_cards`], in
//!   the page's key load); live, `messaging.link_cards_updated` goes to
//!   the channel's subscribers who can see it.

use std::collections::HashMap;
use std::time::Duration;

use kizuna_contract_messaging::{self as contract, Message as _, link_cards as lc};
use kizuna_module_crypto::DataKey;
use kizuna_module_jobs::{Kind, New, enqueue_in as enqueue};
use kizuna_module_messaging::{Messaging, SealedCards, link_cards_aad};
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::{CANT_READ_NOW, bytes};
use super::{Error, Workspaces, unavailable};
use crate::link_cards::LinkCards;

/// The job that makes a message's cards: args `{"channel", "message"}`.
pub const LINK_CARDS: Kind = Kind {
    name: "messaging.link_cards",
    queue: "links",
    max_attempts: 3,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// A message's cards just changed: for its channel's subscribers.
#[derive(Debug, Clone, PartialEq)]
pub struct CardsChanged {
    /// None: a DM.
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    pub event: lc::LinkCardsUpdated,
}

/// The job's arguments: the ids only.
#[must_use]
pub fn job_args(channel: Uuid, message: Uuid) -> String {
    serde_json::json!({ "channel": channel.to_string(), "message": message.to_string() })
        .to_string()
}

/// The ids in the job's arguments; `None` when they aren't these.
#[must_use]
pub fn link_cards_job_of(args: &str) -> Option<(Uuid, Uuid)> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    let id = |k: &str| v.get(k)?.as_str()?.parse().ok();
    Some((id("channel")?, id("message")?))
}

/// In a send's or edit's transaction: the job that makes message
/// `(channel, message)`'s cards, if `body` has links or the message had
/// cards (an edit may take them).
///
/// # Errors
/// `Unavailable`: the database failed.
pub(super) async fn enqueue_in(
    conn: &mut PgConnection,
    body: &contract::Body,
    (channel, message): (Uuid, Uuid),
    had_cards: bool,
) -> Result<(), Error> {
    if !had_cards && lc::links(body).is_empty() {
        return Ok(());
    }
    enqueue(conn, &New::of(LINK_CARDS).args(job_args(channel, message)))
        .await
        .map_err(unavailable)?;
    Ok(())
}

/// A message's cards opened with `keys`; none when they don't open (the
/// key is gone, or the row was altered: logged).
pub(super) fn open_cards(
    sealed: &SealedCards,
    keys: &HashMap<Uuid, DataKey>,
    (channel, message): (Uuid, Uuid),
) -> Vec<lc::LinkCard> {
    let aad = link_cards_aad(channel, message, sealed.key_id);
    let opened = keys
        .get(&sealed.key_id)
        .and_then(|k| k.open(&sealed.ct, &sealed.nonce, &aad).ok())
        .and_then(|plain| lc::LinkCards::decode(plain.as_slice()).ok());
    if opened.is_none() && keys.contains_key(&sealed.key_id) {
        tracing::error!(%channel, %message, "a message's link cards don't open: altered or broken");
    }
    opened.map(|c| c.cards).unwrap_or_default()
}

impl Workspaces {
    /// With the link fetcher; `None`: no message gets cards.
    #[must_use]
    pub fn with_link_cards(self, links: Option<LinkCards>) -> Self {
        Self { links, ..self }
    }

    /// The job: makes message `(channel, message)`'s cards as its body is
    /// now, and stores them if they changed.
    ///
    /// # Errors
    /// `Down` or `Unavailable` when it should be tried again (OpenBao or
    /// the database down).
    pub async fn make_link_cards(
        &self,
        channel: Uuid,
        message: Uuid,
    ) -> Result<Option<CardsChanged>, Error> {
        let Some(stored) = self.stored((channel, message)).await? else {
            return Ok(None);
        };
        if stored.deleted || !stored.kind.has_body() {
            return Ok(None);
        }
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Ok(None);
        };
        let off = match place.workspace() {
            Some(ws) => self
                .directory
                .link_cards_off(ws)
                .await
                .map_err(unavailable)?,
            None => false,
        };
        let (key_id, author) = (stored.key_id, stored.author_id);
        let Some(now) = self.open_all(vec![stored]).await?.pop() else {
            return Ok(None);
        };
        let links = match (&self.links, &now.body) {
            (Some(_), Some(body)) if !off && !now.unreadable => lc::links(body),
            _ => Vec::new(),
        };
        let mut cards = Vec::with_capacity(links.len());
        if let Some(fetcher) = &self.links {
            for link in &links {
                if let Some(card) = fetcher.card(link).await {
                    cards.push(card);
                }
            }
        }
        if cards == now.link_cards {
            return Ok(None);
        }
        let sealed = if cards.is_empty() {
            None
        } else {
            let vault = self
                .keys
                .as_ref()
                .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
            let keys = vault.load(&[key_id]).await.map_err(|e| match e {
                kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
                other => unavailable(other),
            })?;
            let Some(key) = keys.get(&key_id) else {
                // Its key is gone: it has nothing to show cards under.
                return Ok(None);
            };
            let plain = lc::LinkCards {
                cards: cards.clone(),
            }
            .encode_to_vec();
            let s = key
                .seal(&plain, &link_cards_aad(channel, message, key_id))
                .map_err(unavailable)?;
            Some(SealedCards {
                key_id,
                ct: s.ciphertext,
                nonce: s.nonce.to_vec(),
            })
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let set = Messaging::set_link_cards_in(&mut tx, (channel, message), sealed.as_ref())
            .await
            .map_err(unavailable)?;
        if let Some(set) = &set {
            super::search_events::message_changed(
                &mut tx,
                super::search_events::Changed {
                    workspace: set.workspace,
                    channel,
                    message,
                    seq: set.seq,
                    change: kizuna_contract_events::MessageChange::LinkCards,
                    actor: author,
                },
            )
            .await?;
        }
        tx.commit().await.map_err(unavailable)?;
        if set.is_some() {
            self.relay.committed();
        }
        Ok(set.map(|set| CardsChanged {
            workspace: set.workspace,
            channel,
            event: lc::LinkCardsUpdated {
                channel_id: bytes(channel),
                message_id: bytes(message),
                seq: u64::try_from(set.seq).unwrap_or(0),
                cards,
            },
        }))
    }
}

#[cfg(test)]
#[path = "link_cards_tests.rs"]
mod tests;
