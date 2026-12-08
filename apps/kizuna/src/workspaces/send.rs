//! Sending (slice 6.1; replies 7.2; docs/02 §9.1, docs/03 §5.5).
//!
//! - **Checked first:** the body (`kizuna_contract_messaging::body`), the
//!   reply's id if it is one, then `post` (decision cache; fail closed; no
//!   channel and no permission get the same answer).
//! - **The key before the transaction:** the author's data key is got
//!   ready with no transaction open (OpenBao slow or down never holds a
//!   connection).
//! - **One transaction:** the idempotency key first (6.3,
//!   [`super::once`]: a retry gets the first message's id and seq, and
//!   nothing is written or delivered again), the data key if new, then the
//!   head bump and the message, its body (the contract's `Body`) sealed
//!   with AAD tag ‖ channel ‖ message ‖ author ‖ kind ‖ key
//!   (`kizuna_module_messaging::body_aad`). A reply is written only if
//!   its original is in the channel (checked in the same statement; else
//!   `NO_SUCH_MESSAGE` and nothing is written). Its mentions are those
//!   the sender may ping ([`super::mentions`]), stored with it, and the
//!   people it mentions or replies to are told in the inbox (13.1,
//!   [`super::inbox`]) in the same transaction. Its files (11.1) go on
//!   it first, all or nothing ([`super::files`]); with files, its words
//!   may be left out.
//! - **After the commit** the caller replies and delivers it ([`Posted`]):
//!   a reply goes out with its original opened (`MessagePosted.quoted`),
//!   read in the send's own statement, so subscribers show the quote
//!   without asking.

use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_media as media;
use kizuna_contract_messaging as contract;
use kizuna_module_access::{Resource, Store};
use kizuna_module_conversation::{Place, Thread};
use kizuna_module_crypto::Owner;
use kizuna_module_messaging::{Mentions, Messaging, Stored};
use kizuna_module_readstate::ReadStates;
use uuid::Uuid;

use super::automod::Screened;
use super::held::Approval;
use super::messages::{NOT_SET_UP, bytes, created_ms};
use super::once::{self, Key};
use super::{Error, MALFORMED, Workspaces, unavailable};

pub use super::posted::Posted;

#[path = "send_write.rs"]
mod write;
pub(super) use write::{Content, Written, key_error, write};

/// Where a send comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Via {
    /// A person's command, with its idempotency key if it has one.
    Command(Option<Key>),
    /// The job of scheduled message `id` (7.5).
    Scheduled(Uuid),
}

/// What a send did.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    /// Committed now; the caller delivers it.
    New(Box<Posted>),
    /// Sent before with this idempotency key: its answer again, and
    /// nothing to deliver.
    Again(contract::MessageSent),
    /// Held by automod (10.4, [`super::held`]): the answer, and nothing to
    /// deliver.
    Held(contract::MessageSent),
}

/// A reply's id from the wire: empty is none.
fn reply_to(raw: &[u8]) -> Result<Option<Uuid>, Error> {
    if raw.is_empty() {
        return Ok(None);
    }
    Uuid::from_slice(raw)
        .map(Some)
        .map_err(|_| Error::Invalid(MALFORMED.into()))
}

impl Workspaces {
    /// [`Workspaces::send_message_once`] without a key.
    #[cfg(test)]
    pub async fn send_message(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
    ) -> Result<Posted, Error> {
        match self.send_message_once(principal, asked, None).await? {
            Sent::New(posted) => Ok(*posted),
            Sent::Again(_) | Sent::Held(_) => {
                Err(Error::Unavailable("replayed or held without a key".into()))
            }
        }
    }

    /// Sends `asked` as `principal`: checked, sealed with their data key
    /// and committed as the channel's next message. Delivering it is the
    /// caller's, after this returns.
    ///
    /// Once for `key` (docs/03 §5.5): its row goes first in the
    /// transaction, and the message only for a new key; a retry gets the
    /// first message's id and seq ([`Sent::Again`]) and nothing is written
    /// or delivered again.
    ///
    /// # Errors
    /// `Invalid` for a bad body or id, or a key used for another command;
    /// `Forbidden` (`CANNOT_POST`) without post or for no such channel;
    /// `NotFound` (`NO_SUCH_MESSAGE`) for a reply to a message not in the
    /// channel; `Down` when messages can't be sealed (not set up, or
    /// OpenBao down and the key not cached); `Unavailable` when a module
    /// fails.
    pub async fn send_message_once(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
        idem: Option<Key>,
    ) -> Result<Sent, Error> {
        self.send_via(principal, asked, Via::Command(idem), None)
            .await
    }

    /// [`Workspaces::send_message_once`], for a command or for a scheduled
    /// message's job (7.5): that is claimed in the send's transaction
    /// (`NotFound` `NOT_SCHEDULED` when it was sent, cancelled or failed
    /// already, and nothing is written). With `approval`, a held message
    /// posted as its author (10.4): not screened again, and marked
    /// approved in the same transaction.
    pub(super) async fn send_via(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
        via: Via,
        approval: Option<Approval<'_>>,
    ) -> Result<Sent, Error> {
        const COMMAND: &str = contract::SEND_MESSAGE;
        let idem = match via {
            Via::Command(idem) => idem,
            Via::Scheduled(_) => None,
        };
        if let Some(sent) = self.replay_send(principal, idem, COMMAND).await? {
            return self.sent_before(sent).await;
        }
        let channel =
            Uuid::from_slice(&asked.channel_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let attachments = super::files::ids(
            &asked.attachment_ids,
            media::ATTACHMENTS_MAX,
            media::TOO_MANY_ATTACHMENTS,
        )?;
        // Checked, its plain text written from its blocks if formatted
        // (6.4); with files, the words may be left out.
        let body = contract::formatting::checked(asked.body.as_ref(), !attachments.is_empty())
            .map_err(|why| Error::Invalid(why.into()))?;
        let text = body.text.clone();
        let reply_to = reply_to(&asked.reply_to_id)?;
        // A new forum post (9.5): its title and tags.
        let new_post = super::forums::asked_post(asked)?;
        // Counted before anything is read: too many is refused alike.
        contract::mentions(&text).map_err(|why| Error::Invalid(why.into()))?;
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Err(Error::Forbidden(contract::CANNOT_POST));
        };
        let ws = place.workspace();
        let decision = self
            .access
            .authorizer()
            .decide(
                principal,
                Resource::Channel {
                    workspace: ws,
                    channel: self.asked_of(channel),
                },
            )
            .await;
        if !decision.allows(ChannelPermission::Post) {
            return Err(self.cannot_post(principal, ws).await);
        }
        self.check_forum(channel, new_post.is_some())?;
        let mentions = match &place {
            Place::Workspace(ws) => self.kept_mentions(principal, (*ws, channel), &text).await?,
            Place::Dm(people) => super::mentions::dm_mentions(&text, people)?,
        };
        // A reply in a thread (9.3): its thread, and whose message it is
        // under (told of the reply).
        let mut thread = self.thread_of(channel).await?;
        let root_author = match &thread {
            Some(Thread {
                parent,
                root: Some(root),
                ..
            }) => self.author_of(*parent, *root).await?,
            _ => None,
        };
        // Slow mode and automod (10.4): a workspace's, not for an approval.
        let mut next_post_at_ms = 0;
        if let (Some(workspace), None) = (ws, &approval) {
            match self
                .screen(principal, (workspace, channel), decision, &text)
                .await?
            {
                Screened::Pass { next_post_at_ms: n } => next_post_at_ms = n,
                // A post's title and tags, or a schedule, can't be held.
                Screened::Hold(_) if new_post.is_some() || matches!(via, Via::Scheduled(_)) => {
                    return Err(Error::Invalid(contract::held::BLOCKED.into()));
                }
                Screened::Hold(word) => {
                    let held = (&body, reply_to, attachments.as_slice());
                    return self.hold(principal, (workspace, channel), held, word).await;
                }
            }
        }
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
            // A DM: the author's personal key (scope 2).
            None => Owner::Personal(principal),
        };
        let key = keys.prepare(owner).await.map_err(key_error)?;
        // Where it goes: the channel, or the new post's thread.
        let target = if new_post.is_some() {
            Uuid::now_v7()
        } else {
            channel
        };
        let id = Uuid::now_v7();
        // Its links get cards after the commit (11.3).
        let has_links = !contract::link_cards::links(&body).is_empty();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        // The key first: the message only for a new one (docs/03 §5.5).
        if let Some(sent) =
            once::claimed_send(&mut tx, principal, idem, COMMAND, target, id).await?
        {
            drop(tx);
            return self.sent_before(sent).await;
        }
        // Slow mode again under a lock (10.4): of two sends at once, the
        // second waits for the first's commit and is refused.
        if next_post_at_ms > 0 {
            next_post_at_ms = self.still_slowed_in(&mut tx, principal, channel).await?;
        }
        // A scheduled message is sent once: claimed first, under its row's
        // lock until the commit.
        if let Via::Scheduled(scheduled) = via
            && !Messaging::claim_scheduled(&mut tx, scheduled, id)
                .await
                .map_err(unavailable)?
        {
            return Err(Error::NotFound(contract::scheduled::NOT_SCHEDULED.into()));
        }
        // A held message approved: marked in this transaction, so it is
        // posted once.
        if let Some(a) = &approval
            && !Store::decide_held_in(&mut tx, a.held, Some(id), a.reason, a.by)
                .await
                .map_err(unavailable)?
        {
            return Err(Error::Invalid(contract::held::REVIEWED_ALREADY.into()));
        }
        if let Some(a) = &approval {
            a.entry.write(&mut tx).await?;
        }
        // Its files first: none that isn't ready sends anything.
        super::files::attach(&mut tx, &attachments, principal, channel, id).await?;
        // The post its first message makes, with its parent fact.
        let made = match &new_post {
            Some(post) => {
                let (t, pending) =
                    Self::make_post_in(&mut tx, channel, post, (target, principal)).await?;
                thread = Some(t);
                Some(pending)
            }
            None => None,
        };
        let mut written = write(
            keys,
            &mut tx,
            key,
            (ws, target, id),
            principal,
            Content::Body {
                body: body.clone(),
                reply_to,
                mentions,
                attachments: attachments.clone(),
                from_thread: None,
            },
        )
        .await?;
        // Direct mentions and replies count in the same transaction, only
        // while unread (docs/03 §5.6); in a DM, every message counts for
        // the others (9.1), but in a DM's thread only for whom it names.
        let counted = match (&place, &thread) {
            (Place::Workspace(_), _) | (Place::Dm(_), Some(_)) => written.direct(),
            (Place::Dm(people), None) => people
                .iter()
                .filter(|p| **p != principal)
                .copied()
                .collect(),
        };
        let mentioned =
            ReadStates::count_mentions(&mut tx, &counted, (target, ws), written.head.last_seq)
                .await
                .map_err(unavailable)?;
        let mut told = written.told();
        let replied = match &thread {
            Some(thread) => {
                // Not a forum post's: a forum takes posts only.
                let also =
                    (asked.also_to_channel && thread.root.is_some()).then(|| Content::Body {
                        body,
                        reply_to: None,
                        mentions: Mentions::default(),
                        attachments: Vec::new(),
                        from_thread: Some(thread.id),
                    });
                let found = (thread, root_author);
                Some(Self::replied_in(keys, &mut tx, found, &written, also, &mut told).await?)
            }
            None => None,
        };
        let told = ReadStates::notify_in(&mut tx, &told)
            .await
            .map_err(unavailable)?;
        if has_links {
            let fetch = super::link_cards::job_args(channel, id);
            kizuna_module_jobs::enqueue_in(
                &mut tx,
                &kizuna_module_jobs::New::of(super::link_cards::LINK_CARDS).args(fetch),
            )
            .await
            .map_err(unavailable)?;
        }
        tx.commit().await.map_err(unavailable)?;
        self.relay.committed();
        if let Some(pending) = &made {
            self.access.committed(pending);
            tracing::info!(post = %target, forum = %channel, by = %principal, "forum post made");
        }
        let quoted = self.quote(written.quoted.take()).await;
        let mut posted = published(written);
        posted.quoted = quoted;
        if let Some(replied) = replied {
            if let (Some(post), Some(t)) = (&new_post, &thread) {
                let first = &posted.message;
                posted.created = Some(super::forums::created(t, post, &replied.summary, first));
            }
            posted.thread = Some(replied.summary);
            posted.also = replied.also.map(|copy| Box::new(published(copy)));
        }
        posted.message.attachments = self.shown_files(&attachments).await.unwrap_or_else(|e| {
            // Sent: its files show when it is read again.
            tracing::warn!(error = %e, "a sent message's files couldn't be shown");
            Vec::new()
        });
        posted.mentioned = mentioned
            .iter()
            .map(|(p, s)| (*p, super::unread::stored_to_contract(s)))
            .collect();
        let text = posted.message.body.as_ref().map(|b| b.text.clone());
        posted.told = told
            .iter()
            .map(|n| (n.principal, super::inbox::to_contract(n, text.clone())))
            .collect();
        // Every message of a DM alerts its others (13.2); a reply in a
        // DM's thread only whom it tells.
        let others: Vec<Uuid> = match (&place, &thread) {
            (Place::Dm(people), None) => people
                .iter()
                .filter(|p| **p != principal)
                .copied()
                .collect(),
            _ => Vec::new(),
        };
        posted.alerts = self.post_alerts(&posted, &others).await;
        // An @here / @everyone kept: a broad mention, alerting at level
        // mentions; by someone who may manage the workspace, urgent too
        // (13.3).
        posted.broad =
            ws.is_some() && (posted.message.mention_everyone || posted.message.mention_here);
        posted.urgent = match ws {
            Some(w) if posted.broad => self.may(principal, w, Capability::ManageWorkspace).await,
            _ => false,
        };
        posted.next_post_at_ms = next_post_at_ms;
        Ok(Sent::New(Box::new(posted)))
    }

    /// A reply's original, opened; `None` if there is none or its key
    /// can't be had now (logged: the reply is sent regardless, and the app
    /// reads the original by its id).
    async fn quote(&self, original: Option<Stored>) -> Option<contract::ChatMessage> {
        let original = original?;
        let id = original.id;
        match self.open_all(vec![original]).await {
            Ok(mut opened) => opened.pop(),
            Err(e) => {
                tracing::warn!(message = %id, error = ?e, "a reply's original couldn't be opened: sent without its quote");
                None
            }
        }
    }

    /// The answer to a send that ran before with its key: message
    /// `(channel, id)`, read again.
    async fn sent_before(&self, (channel, id): (Uuid, Uuid)) -> Result<Sent, Error> {
        let seq = self
            .messaging
            .seq_of(channel, id)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(contract::NO_SUCH_MESSAGE.into()))?;
        Ok(Sent::Again(contract::MessageSent {
            id: bytes(id),
            seq: u64::try_from(seq).unwrap_or(0),
            created_at_ms: created_ms(id),
            channel_id: bytes(channel),
            ..contract::MessageSent::default()
        }))
    }
}

/// A committed message as the contract carries it (its quote, if a reply,
/// is the caller's to add: [`Workspaces::send_message_once`]).
pub(super) fn published(w: Written) -> Posted {
    let created_at_ms = created_ms(w.id);
    let sent_from_thread_id = match &w.content {
        Content::Body { from_thread, .. } => from_thread.map(bytes).unwrap_or_default(),
        Content::System(_) => Vec::new(),
    };
    let (kind, body, system, reply_to_id, mentions) = match w.content {
        Content::Body {
            body,
            reply_to,
            mentions,
            ..
        } => (
            if reply_to.is_some() {
                contract::MessageKind::Reply
            } else {
                contract::MessageKind::Default
            },
            Some(body),
            None,
            reply_to.map(bytes).unwrap_or_default(),
            mentions,
        ),
        Content::System(e) => (
            contract::MessageKind::System,
            None,
            Some(e),
            Vec::new(),
            Mentions::default(),
        ),
    };
    let seq = u64::try_from(w.head.last_seq).unwrap_or(0);
    let mut message = contract::ChatMessage {
        channel_id: bytes(w.channel),
        id: bytes(w.id),
        seq,
        author_id: bytes(w.author),
        kind: kind.into(),
        body,
        system,
        created_at_ms,
        unreadable: false,
        reply_to_id,
        sent_from_thread_id,
        ..contract::ChatMessage::default()
    };
    super::mentions::set(&mut message, &mentions);
    let head = contract::ChannelHeadAdvanced {
        workspace_id: w.workspace.map(bytes).unwrap_or_default(),
        channel_id: bytes(w.channel),
        last_seq: seq,
        last_message_seq: u64::try_from(w.head.last_message_seq).unwrap_or(0),
        last_message_id: bytes(w.id),
        last_message_at_ms: created_at_ms,
        pin_count: u32::try_from(w.head.pin_count).unwrap_or(0),
    };
    Posted {
        message,
        quoted: None,
        head,
        workspace: w.workspace,
        channel: w.channel,
        mentioned: Vec::new(),
        told: Vec::new(),
        alerts: Vec::new(),
        broad: false,
        urgent: false,
        thread: None,
        also: None,
        created: None,
        next_post_at_ms: 0,
    }
}

#[cfg(test)]
#[path = "replies_tests.rs"]
mod replies_tests;

#[cfg(test)]
#[path = "rich_tests.rs"]
mod rich_tests;
