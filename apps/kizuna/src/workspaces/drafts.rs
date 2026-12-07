//! Drafts synced across a person's devices (slice 6.4; docs/01 §6.5,
//! docs/03 §5.5): the composer's Loro document, kept per person and
//! conversation.
//!
//! - **Update** ([`Workspaces::update_draft`]): for someone who sees the
//!   conversation. The update is sealed with the person's own key (scope 2,
//!   whatever the conversation: a draft is nobody else's) under
//!   [`draft_aad`], and stored ([`Messaging::put_draft`]); the reply asks
//!   for a snapshot once the draft holds many updates, and a draft that
//!   would hold too much is refused until one comes. A snapshot replaces
//!   the updates it covers in the same statement.
//! - **Clear**: the person's own, without a check (sending, or leaving a
//!   conversation they no longer see, empties it all the same).
//! - **Read**: the person's drafts' heads ([`Workspaces::fetch_drafts`]),
//!   and one draft's updates after a number ([`Workspaces::fetch_draft`]),
//!   each opened with its key; one that doesn't open is left out (logged).
//! - **After the commit** the caller relays [`DraftChanged`] to the
//!   person's other sessions.
//!
//! [`Messaging::put_draft`]: kizuna_module_messaging::Messaging::put_draft

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, drafts as d};
use kizuna_module_crypto::Owner;
use kizuna_module_messaging::{DraftHead, DraftPut, Messaging, draft_aad};
use uuid::Uuid;

use super::messages::{CANT_READ_NOW, NOT_SET_UP, bytes};
use super::send::key_error;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A draft's change, for the person's other sessions.
pub type DraftChanged = contract::DraftUpdated;

/// As on the wire.
fn head_of(h: &DraftHead) -> contract::DraftHead {
    contract::DraftHead {
        channel_id: bytes(h.channel),
        workspace_id: h.workspace.map(bytes).unwrap_or_default(),
        last_seq: u64::try_from(h.last_seq).unwrap_or(0),
        cleared_seq: u64::try_from(h.cleared_seq).unwrap_or(0),
        empty: h.updates == 0,
        updated_at_ms: h.updated_at_ms,
    }
}

/// A seq from the wire (they are positive in the database).
fn seq_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

impl Workspaces {
    /// Applies `asked` to `principal`'s draft: the reply, and what the
    /// person's other sessions hear (none when nothing changed).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, an update that is empty, too big, or
    /// sent with `clear`, or a draft that would hold too much
    /// (`DRAFT_FULL`); `Forbidden` (`CANNOT_DRAFT`) without see (or no such
    /// conversation); `Down` when it can't be sealed now; `Unavailable`
    /// when a module fails.
    pub async fn update_draft(
        &self,
        principal: Uuid,
        asked: &contract::UpdateDraft,
    ) -> Result<(contract::DraftSaved, Option<DraftChanged>), Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if asked.clear {
            if !asked.update.is_empty() || asked.replaces_seq != 0 {
                return Err(Error::Invalid(MALFORMED.into()));
            }
            return self.clear_draft(principal, channel).await;
        }
        if asked.update.is_empty() || asked.update.len() > d::DRAFT_UPDATE_MAX {
            return Err(Error::Invalid(MALFORMED.into()));
        }
        let Some(workspace) = self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
        else {
            return Err(Error::Forbidden(d::CANNOT_DRAFT));
        };
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(NOT_SET_UP, "no [openbao] transit_key".into()))?;
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let key = keys
            .prepare(Owner::Personal(principal))
            .await
            .map_err(key_error)?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let key = keys.settle(&mut tx, key).await.map_err(key_error)?;
        let sealed = key
            .seal(&asked.update, &draft_aad(principal, channel, key.id()))
            .map_err(unavailable)?;
        let replaces = (asked.replaces_seq > 0).then(|| seq_of(asked.replaces_seq));
        let saved = Messaging::put_draft(
            &mut tx,
            &DraftPut {
                principal,
                channel,
                workspace,
                key_id: key.id(),
                update_ct: &sealed.ciphertext,
                update_nonce: &sealed.nonce,
                replaces,
                max_bytes: d::DRAFT_BYTES_MAX,
            },
        )
        .await
        .map_err(unavailable)?;
        let Some(saved) = saved else {
            // Rolled back: a snapshot's deletes go with it.
            return Err(Error::Invalid(d::DRAFT_FULL.into()));
        };
        tx.commit().await.map_err(unavailable)?;
        let seq = u64::try_from(saved.seq).unwrap_or(0);
        let reply = contract::DraftSaved {
            seq,
            compact: saved.updates > d::DRAFT_COMPACT_AFTER || saved.bytes > d::DRAFT_BYTES_MAX / 2,
        };
        let changed = contract::DraftUpdated {
            channel_id: asked.channel_id.clone(),
            seq,
            update: asked.update.clone(),
            replaces_seq: asked.replaces_seq,
            cleared: false,
        };
        Ok((reply, Some(changed)))
    }

    /// Empties `principal`'s draft of `channel`.
    async fn clear_draft(
        &self,
        principal: Uuid,
        channel: Uuid,
    ) -> Result<(contract::DraftSaved, Option<DraftChanged>), Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let cleared = Messaging::clear_draft(&mut tx, principal, channel)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        let Some(seq) = cleared else {
            return Ok((contract::DraftSaved::default(), None));
        };
        let seq = u64::try_from(seq).unwrap_or(0);
        let changed = contract::DraftUpdated {
            channel_id: bytes(channel),
            seq,
            cleared: true,
            ..contract::DraftUpdated::default()
        };
        Ok((
            contract::DraftSaved {
                seq,
                compact: false,
            },
            Some(changed),
        ))
    }

    /// `principal`'s drafts' heads, most recently changed first: only of
    /// conversations they can still see (10.4 follow-up; a draft where
    /// they lost access is kept, unlisted, until they can again).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn fetch_drafts(&self, principal: Uuid) -> Result<contract::Drafts, Error> {
        let heads = self
            .messaging
            .draft_heads(principal, d::DRAFTS_MAX)
            .await
            .map_err(unavailable)?;
        let channels: Vec<Uuid> = heads.iter().map(|h| h.channel).collect();
        let seen = self.can_see(principal, &channels).await?;
        Ok(contract::Drafts {
            drafts: heads
                .iter()
                .zip(seen)
                .filter(|&(_, s)| s)
                .map(|(h, _)| head_of(h))
                .collect(),
        })
    }

    /// `principal`'s draft of `asked`'s conversation after a number,
    /// opened. A conversation never drafted, or one they can't see now,
    /// answers an empty draft.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Down` when keys can't be had now;
    /// `Unavailable` when a module fails.
    pub async fn fetch_draft(
        &self,
        principal: Uuid,
        asked: &contract::FetchDraft,
    ) -> Result<contract::Draft, Error> {
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        // A conversation they can no longer see answers as never drafted
        // (10.4 follow-up).
        let seen = self.can_see(principal, &[channel]).await?.first() == Some(&true);
        let found = if seen {
            self.messaging
                .draft(principal, channel, seq_of(asked.after_seq))
                .await
                .map_err(unavailable)?
        } else {
            None
        };
        let Some((head, rows)) = found else {
            return Ok(contract::Draft {
                head: Some(contract::DraftHead {
                    channel_id: bytes(channel),
                    empty: true,
                    ..contract::DraftHead::default()
                }),
                updates: Vec::new(),
            });
        };
        let mut updates = Vec::with_capacity(rows.len());
        if !rows.is_empty() {
            let vault = self
                .keys
                .as_ref()
                .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
            let mut ids: Vec<Uuid> = rows.iter().map(|r| r.key_id).collect();
            ids.sort_unstable();
            ids.dedup();
            let keys = vault.load(&ids).await.map_err(|err| match err {
                kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
                other => unavailable(other),
            })?;
            for r in rows {
                let aad = draft_aad(principal, channel, r.key_id);
                match keys
                    .get(&r.key_id)
                    .and_then(|k| k.open(&r.update_ct, &r.update_nonce, &aad).ok())
                {
                    Some(update) => updates.push(contract::DraftUpdate {
                        seq: u64::try_from(r.seq).unwrap_or(0),
                        update,
                    }),
                    None => {
                        tracing::warn!(seq = r.seq, "a draft update didn't open: left out");
                    }
                }
            }
        }
        Ok(contract::Draft {
            head: Some(head_of(&head)),
            updates,
        })
    }
}

#[cfg(test)]
#[path = "drafts_tests.rs"]
mod tests;
