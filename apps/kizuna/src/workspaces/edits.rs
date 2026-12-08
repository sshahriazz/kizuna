//! Edit and delete (slice 7.1; docs/02 §9.1, docs/03 §5.5): a message's
//! words replaced with their history kept, or the message deleted to a
//! tombstone.
//!
//! - **Edit:** its author's, with `post` in the channel still (a person
//!   who may no longer post doesn't change what they said); never a system
//!   message. The body follows the send rules; empty only for a message
//!   with files. Mentions are taken from the new words as on send and
//!   replace the old ones, but an edit tells nobody new and takes nothing
//!   back (no inbox item, count or alert): what pinged, pinged. The same
//!   words again change nothing. The new body is sealed with the author's
//!   key as it is now, under the message's own AAD (its author and kind
//!   don't change), and the replaced body moves to the message's
//!   revisions as it was ([`Messaging::edit`]).
//! - **Delete:** the author's own (with `see`), or anyone's with
//!   `manage_messages` in a workspace channel; in a DM only your own. One
//!   transaction: the message emptied to a tombstone, its revisions and
//!   reactions gone ([`Messaging::delete`]), its files marked deleted (their
//!   bytes go right after the commit, or with the sweep), the inbox items
//!   it caused removed, and the mention counts it added taken back for
//!   those who hadn't read it. Deleting again changes nothing.
//! - **After the commit** the caller delivers [`MessageChanged`]: the
//!   channel's subscribers who may see it hear the edit (the message as it
//!   is now) or the delete; those whose inbox or counts changed are told.
//! - **Revisions** ([`Workspaces::fetch_revisions`]): for anyone who sees
//!   the channel, newest first, each opened with its own key.
//!
//! [`Messaging::edit`]: kizuna_module_messaging::Messaging::edit
//! [`Messaging::delete`]: kizuna_module_messaging::Messaging::delete

use kizuna_contract_audit as audit;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging::{self as contract, Message as _, edits as e};
use kizuna_contract_readstate as readstate;
use kizuna_module_conversation::{Conversation, Place};
use kizuna_module_crypto::Owner;
use kizuna_module_media::Attachments;
use kizuna_module_messaging::{Edit, Messaging, Stored, body_aad};
use kizuna_module_readstate::{NotificationKind, ReadStates};
use sqlx::PgConnection;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::messages::{CANT_READ_NOW, NOT_SET_UP, bytes};
use super::send::key_error;
use super::{Error, MALFORMED, Workspaces, search_events, unavailable};

/// What an edit or delete changed, for delivery.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageChanged {
    /// None: a DM.
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    /// The channel's seq it took.
    pub seq: u64,
    pub change: MessageChange,
}

/// An edit or a delete.
#[derive(Debug, Clone, PartialEq)]
pub enum MessageChange {
    /// The message as it is now (boxed: a whole message).
    Edited(Box<contract::MessageEdited>),
    Deleted {
        event: contract::MessageDeleted,
        /// The inbox items it caused, removed: whose, and which.
        untold: Vec<(Uuid, Uuid)>,
        /// The mention counts taken back, with their states now.
        uncounted: Vec<(Uuid, readstate::ReadState)>,
    },
}

/// A channel and message id from the wire.
fn named(channel: &[u8], message: &[u8]) -> Result<(Uuid, Uuid), Error> {
    let channel = Uuid::from_slice(channel).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    let message = Uuid::from_slice(message).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    Ok((channel, message))
}

impl Workspaces {
    /// The message `(channel, id)` as stored, if there is one (a
    /// tombstone included).
    pub(super) async fn stored(&self, at: (Uuid, Uuid)) -> Result<Option<Stored>, Error> {
        Ok(self
            .messaging
            .quoted(&[at])
            .await
            .map_err(unavailable)?
            .pop())
    }

    /// Replaces `principal`'s message's words with `asked`'s: the reply,
    /// and what to deliver if it changed anything.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a bad body; `Forbidden`
    /// (`CANNOT_EDIT`) for someone else's message, a system message, or
    /// without post (or no such channel); `NotFound` (`NO_SUCH_MESSAGE`)
    /// for no such message, or one deleted; `Down` when it can't be sealed
    /// now; `Unavailable` when a module fails.
    pub async fn edit_message(
        &self,
        principal: Uuid,
        asked: &contract::EditMessage,
    ) -> Result<(contract::Edited, Option<MessageChanged>), Error> {
        let (channel, id) = named(&asked.channel_id, &asked.message_id)?;
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Err(Error::Forbidden(e::CANNOT_EDIT));
        };
        if self
            .may_in(principal, channel, ChannelPermission::Post)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(e::CANNOT_EDIT));
        }
        let stored = match self.stored((channel, id)).await? {
            Some(m) if !m.deleted => m,
            _ => return Err(Error::NotFound(contract::NO_SUCH_MESSAGE.into())),
        };
        if stored.author_id != principal || !stored.kind.has_body() {
            return Err(Error::Forbidden(e::CANNOT_EDIT));
        }
        // Checked as on send; with files, the words may be left out.
        let body =
            contract::formatting::checked(asked.body.as_ref(), !stored.attachments.is_empty())
                .map_err(|why| Error::Invalid(why.into()))?;
        let text = body.text.clone();
        contract::mentions(&text).map_err(|why| Error::Invalid(why.into()))?;
        if self.words_of(&stored).await.as_ref() == Some(&body) {
            return Ok((contract::Edited::default(), None));
        }
        let ws = place.workspace();
        let mentions = match &place {
            Place::Workspace(w) => self.kept_mentions(principal, (*w, channel), &text).await?,
            Place::Dm(people) => super::mentions::dm_mentions(&text, people)?,
        };
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(NOT_SET_UP, "no [openbao] transit_key".into()))?;
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let owner = match ws {
            Some(workspace) => Owner::Author {
                workspace,
                principal,
            },
            None => Owner::Personal(principal),
        };
        let key = keys.prepare(owner).await.map_err(key_error)?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let key = keys.settle(&mut tx, key).await.map_err(key_error)?;
        let plain = body.encode_to_vec();
        let sealed = key
            .seal(
                &plain,
                &body_aad(channel, id, principal, stored.kind, key.id()),
            )
            .map_err(unavailable)?;
        let edited = Messaging::edit(
            &mut tx,
            &Edit {
                channel,
                message: id,
                editor: principal,
                mentions: &mentions,
                key_id: key.id(),
                body_ct: &sealed.ciphertext,
                body_nonce: &sealed.nonce,
            },
        )
        .await
        .map_err(|err| match err {
            kizuna_module_messaging::Error::NoSuchMessage => {
                Error::NotFound(contract::NO_SUCH_MESSAGE.into())
            }
            kizuna_module_messaging::Error::NotTheAuthor => Error::Forbidden(e::CANNOT_EDIT),
            other => unavailable(other),
        })?;
        // Its cards are made again from the new words (11.3).
        super::link_cards::enqueue_in(&mut tx, &body, (channel, id), stored.link_cards).await?;
        search_events::message_changed(
            &mut tx,
            search_events::Changed {
                workspace: edited.workspace,
                channel,
                message: id,
                seq: edited.seq,
                change: kizuna_contract_events::MessageChange::Edited,
                actor: principal,
            },
        )
        .await?;
        tx.commit().await.map_err(unavailable)?;
        self.relay.committed();
        let seq = u64::try_from(edited.seq).unwrap_or(0);
        let reply = contract::Edited {
            changed: true,
            seq,
            edited_at_ms: edited.edited_at_ms,
        };
        // The message as it is now, for its subscribers. Edited already:
        // if it can't be read back just now, they catch up by seq.
        let now = match self.stored((channel, id)).await {
            Ok(Some(m)) => self.open_all(vec![m]).await.ok().and_then(|mut v| v.pop()),
            _ => None,
        };
        let Some(message) = now else {
            tracing::warn!(message = %id, "an edited message couldn't be read back: not delivered live");
            return Ok((reply, None));
        };
        let changed = MessageChanged {
            workspace: edited.workspace,
            channel,
            seq,
            change: MessageChange::Edited(Box::new(contract::MessageEdited {
                message: Some(message),
            })),
        };
        Ok((reply, Some(changed)))
    }

    /// `m`'s body now, if it opens (to see whether an edit changes it).
    async fn words_of(&self, m: &Stored) -> Option<contract::Body> {
        let mut bare = m.clone();
        // Only the words are compared: its files needn't be read.
        bare.attachments.clear();
        self.open_all(vec![bare]).await.ok()?.pop()?.body
    }

    /// Deletes `asked`'s message for `principal`: the reply, and what to
    /// deliver if it changed anything.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANNOT_DELETE`) without
    /// see, for someone else's message without `manage_messages` (never in
    /// a DM), or no such channel; `NotFound` (`NO_SUCH_MESSAGE`) for no
    /// such message; `Unavailable` when a module fails.
    pub async fn delete_message(
        &self,
        principal: Uuid,
        asked: &contract::DeleteMessage,
    ) -> Result<(contract::Deleted, Option<MessageChanged>), Error> {
        let (channel, id) = named(&asked.channel_id, &asked.message_id)?;
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Err(Error::Forbidden(e::CANNOT_DELETE));
        };
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(e::CANNOT_DELETE));
        }
        let Some(stored) = self.stored((channel, id)).await? else {
            return Err(Error::NotFound(contract::NO_SUCH_MESSAGE.into()));
        };
        let own = stored.author_id == principal && stored.kind.has_body();
        if !own {
            let moderates = matches!(place, Place::Workspace(_))
                && self
                    .may_in(principal, channel, ChannelPermission::ManageMessages)
                    .await?
                    .is_some();
            if !moderates {
                return Err(Error::Forbidden(e::CANNOT_DELETE));
            }
        }
        if stored.deleted {
            return Ok((contract::Deleted::default(), None));
        }
        // A moderator deleting someone else's: logged (10.5) with the
        // change, its labels read first.
        let entry = match (&place, own) {
            (Place::Workspace(ws), false) => Some(
                Logged::new(*ws, principal, audit::MESSAGE_DELETED)
                    .on(
                        audit_log::PERSON,
                        stored.author_id,
                        self.person_label(stored.author_id).await,
                    )
                    .set("channel", "", self.channel_label(channel).await),
            ),
            _ => None,
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some((changed, files)) = Self::delete_in(&mut tx, &place, (channel, id)).await? else {
            // Deleted meanwhile by someone else.
            return Ok((contract::Deleted::default(), None));
        };
        if let Some(entry) = &entry {
            entry.write(&mut tx).await?;
        }
        tx.commit().await.map_err(unavailable)?;
        self.relay.committed();
        self.drop_files(&files).await;
        let seq = changed.seq;
        Ok((contract::Deleted { changed: true, seq }, Some(changed)))
    }

    /// Deletes message `(channel, id)` of `place`, in the caller's
    /// transaction (no permission asked: the caller's): emptied to a
    /// tombstone, its files marked deleted (theirs to drop after the
    /// commit, [`Workspaces::drop_files`]), the inbox items it caused
    /// removed and the mention counts it added taken back. `None`: deleted
    /// already.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub(super) async fn delete_in(
        tx: &mut PgConnection,
        place: &Place,
        (channel, id): (Uuid, Uuid),
    ) -> Result<Option<(MessageChanged, Vec<kizuna_module_media::Sweepable>)>, Error> {
        let Some(gone) = Messaging::delete(&mut *tx, (channel, id))
            .await
            .map_err(unavailable)?
        else {
            return Ok(None);
        };
        // A forum post's replies, and its votes with its first message.
        Conversation::post_deleted_in(&mut *tx, channel, gone.message_count, gone.message_seq == 1)
            .await
            .map_err(unavailable)?;
        let files = Attachments::discard_in(&mut *tx, &gone.attachments)
            .await
            .map_err(unavailable)?;
        let untold = ReadStates::unnotify_message_in(&mut *tx, id)
            .await
            .map_err(unavailable)?;
        // Whose counts it added (docs/03 §5.6): in a DM every other
        // participant; in a channel those it mentioned or replied to, who
        // are exactly those told of it as such.
        let counted: Vec<Uuid> = match place {
            Place::Dm(people) => people
                .iter()
                .filter(|p| **p != gone.author)
                .copied()
                .collect(),
            Place::Workspace(_) => untold
                .iter()
                .filter(|(_, _, kind)| {
                    matches!(kind, NotificationKind::Mention | NotificationKind::Reply)
                })
                .map(|(p, _, _)| *p)
                .collect(),
        };
        let uncounted = ReadStates::uncount_mentions(&mut *tx, &counted, channel, gone.message_seq)
            .await
            .map_err(unavailable)?;
        search_events::message_changed(
            &mut *tx,
            search_events::Changed {
                workspace: gone.workspace,
                channel,
                message: id,
                seq: gone.seq,
                change: kizuna_contract_events::MessageChange::Deleted,
                actor: gone.author,
            },
        )
        .await?;
        let seq = u64::try_from(gone.seq).unwrap_or(0);
        let changed = MessageChanged {
            workspace: gone.workspace,
            channel,
            seq,
            change: MessageChange::Deleted {
                event: contract::MessageDeleted {
                    channel_id: bytes(channel),
                    message_id: bytes(id),
                },
                untold: untold.into_iter().map(|(p, n, _)| (p, n)).collect(),
                uncounted: uncounted
                    .iter()
                    .map(|(p, s)| (*p, super::unread::stored_to_contract(s)))
                    .collect(),
            },
        };
        Ok(Some((changed, files)))
    }

    /// Deletes the bytes of a deleted message's files; any left (storage
    /// down, or not set up on this node) go with the sweep.
    pub(super) async fn drop_files(&self, files: &[kizuna_module_media::Sweepable]) {
        let Some(store) = &self.files else {
            return;
        };
        let mut gone = Vec::with_capacity(files.len());
        for f in files {
            let Some(key) = &f.object_key else {
                continue;
            };
            match store.blobs.delete(key).await {
                Ok(()) => gone.push(f.id),
                Err(err) => {
                    tracing::warn!(attachment = %f.id, error = %err, "a deleted message's file wasn't deleted: the sweep tries again");
                }
            }
        }
        if let Err(err) = self.media.forget(&gone).await {
            tracing::warn!(error = %err, "deleted files not recorded gone: the sweep tries again");
        }
    }

    /// A message's earlier words, newest first, for anyone who sees the
    /// channel.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`CANNOT_READ`) without
    /// see or for no such channel; `NotFound` (`NO_SUCH_MESSAGE`) for no
    /// such message, or one deleted; `Down` when keys can't be had now;
    /// `Unavailable` when a module fails.
    pub async fn fetch_revisions(
        &self,
        principal: Uuid,
        asked: &contract::FetchRevisions,
    ) -> Result<contract::Revisions, Error> {
        let (channel, id) = named(&asked.channel_id, &asked.message_id)?;
        if self
            .may_in(principal, channel, ChannelPermission::View)
            .await?
            .is_none()
        {
            return Err(Error::Forbidden(contract::CANNOT_READ));
        }
        let stored = match self.stored((channel, id)).await? {
            Some(m) if !m.deleted => m,
            _ => return Err(Error::NotFound(contract::NO_SUCH_MESSAGE.into())),
        };
        let limit = match asked.limit {
            0 => e::REVISIONS_PAGE_DEFAULT,
            n => n.min(e::REVISIONS_PAGE_MAX),
        };
        let before = match asked.before_revision {
            0 => None,
            n => Some(i32::try_from(n).unwrap_or(i32::MAX)),
        };
        // One more than the page says whether there are more.
        let mut revisions = self
            .messaging
            .revisions((channel, id), before, i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let more = revisions.len() > limit as usize;
        revisions.truncate(limit as usize);
        if revisions.is_empty() {
            return Ok(contract::Revisions::default());
        }
        let vault = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        let mut ids: Vec<Uuid> = revisions.iter().map(|r| r.key_id).collect();
        ids.sort_unstable();
        ids.dedup();
        let keys = vault.load(&ids).await.map_err(|err| match err {
            kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
            other => unavailable(other),
        })?;
        let revisions = revisions
            .into_iter()
            .map(|r| {
                let aad = body_aad(channel, id, stored.author_id, stored.kind, r.key_id);
                let body = keys
                    .get(&r.key_id)
                    .and_then(|k| k.open(&r.body_ct, &r.body_nonce, &aad).ok())
                    .and_then(|plain| contract::Body::decode(plain.as_slice()).ok());
                contract::Revision {
                    revision: u32::try_from(r.revision).unwrap_or(0),
                    unreadable: body.is_none(),
                    body,
                    replaced_at_ms: r.replaced_at_ms,
                }
            })
            .collect();
        Ok(contract::Revisions { revisions, more })
    }
}

#[cfg(test)]
#[path = "edits_tests.rs"]
mod tests;
