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

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_media as media;
use kizuna_contract_messaging::{self as contract, Message as _};
use kizuna_module_access::Question;
use kizuna_module_conversation::{Place, Thread};
use kizuna_module_crypto::{DataKey, Keys, Owner, Prepared};
use kizuna_module_messaging::{Head, Kind, Mentions, Messaging, NewMessage, Stored, body_aad};
use kizuna_module_readstate::{NotificationKind, ReadStates, notifications};
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::{CANT_SEND_NOW, NOT_SET_UP, bytes, created_ms};
use super::once::{self, Key};
use super::{Error, MALFORMED, Workspaces, unavailable};

pub use super::posted::Posted;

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
}

/// What a message says, before it is sealed.
pub(super) enum Content {
    /// A person's words.
    Body {
        body: contract::Body,
        /// A reply to that message of the channel.
        reply_to: Option<Uuid>,
        /// Whom it may ping, checked.
        mentions: Mentions,
        /// Its files (11.1), attached in this transaction.
        attachments: Vec<Uuid>,
        /// A copy of a reply in this thread (9.3, `also_to_channel`).
        from_thread: Option<Uuid>,
    },
    System(contract::SystemEvent),
}

/// A message written in a transaction that hasn't committed yet.
pub(super) struct Written {
    workspace: Option<Uuid>,
    channel: Uuid,
    id: Uuid,
    author: Uuid,
    content: Content,
    head: Head,
    /// A reply's original, sealed, as the send's statement read it.
    quoted: Option<Stored>,
    /// The key it was sealed with (a thread reply's copy is sealed with
    /// it too, 9.3).
    key: DataKey,
}

impl Written {
    /// The message's seq and id.
    pub(super) fn at(&self) -> (i64, Uuid) {
        (self.head.last_seq, self.id)
    }

    pub(super) fn author(&self) -> Uuid {
        self.author
    }

    pub(super) fn key(&self) -> &DataKey {
        &self.key
    }

    /// Whom it mentions or replies to directly (not its author), each
    /// once: what their mention counts go up for (8.3).
    fn direct(&self) -> Vec<Uuid> {
        let Content::Body { mentions, .. } = &self.content else {
            return Vec::new();
        };
        let mut people: Vec<Uuid> = mentions.users.clone();
        if let Some(original) = &self.quoted {
            people.push(original.author_id);
        }
        people.retain(|p| *p != self.author);
        people.sort_unstable();
        people.dedup();
        people
    }

    /// Whom the inbox tells (13.1): those it mentions, and the author of
    /// the message it replies to if not mentioned too; never its author.
    fn told(&self) -> Vec<notifications::New> {
        let Content::Body { mentions, .. } = &self.content else {
            return Vec::new();
        };
        let new = |principal, kind| notifications::New {
            principal,
            kind,
            workspace: self.workspace,
            channel: self.channel,
            message: self.id,
            actor: self.author,
            emoji: None,
        };
        let mut people: Vec<Uuid> = mentions.users.clone();
        people.retain(|p| *p != self.author);
        people.sort_unstable();
        people.dedup();
        let mut out: Vec<notifications::New> = people
            .iter()
            .map(|p| new(*p, NotificationKind::Mention))
            .collect();
        if let Some(original) = &self.quoted
            && original.author_id != self.author
            && !people.contains(&original.author_id)
        {
            out.push(new(original.author_id, NotificationKind::Reply));
        }
        out
    }
}

/// A data-key failure as the sender sees it.
pub(super) fn key_error(e: kizuna_module_crypto::Error) -> Error {
    match e {
        kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_SEND_NOW, why),
        other => unavailable(other),
    }
}

/// Seals `content` with `key` (got ready before the transaction) and
/// writes it as `channel`'s next message `id`, in the caller's transaction
/// (`conn`): the key first if new, then the head and the message.
///
/// # Errors
/// `NotFound` (`NO_SUCH_MESSAGE`) for a reply whose original isn't in the
/// channel; `Down` or `Unavailable` as [`key_error`] and the database.
pub(super) async fn write(
    keys: &Keys,
    conn: &mut PgConnection,
    key: Prepared,
    (workspace, channel, id): (Option<Uuid>, Uuid, Uuid),
    author: Uuid,
    content: Content,
) -> Result<Written, Error> {
    let key = keys.settle(&mut *conn, key).await.map_err(key_error)?;
    let (kind, reply_to, mentions, attachments, plain) = match &content {
        Content::Body {
            body,
            reply_to,
            mentions,
            attachments,
            ..
        } => (
            if reply_to.is_some() {
                Kind::Reply
            } else {
                Kind::Default
            },
            *reply_to,
            mentions.clone(),
            attachments.as_slice(),
            body.encode_to_vec(),
        ),
        Content::System(e) => (
            Kind::System,
            None,
            Mentions::default(),
            &[][..],
            e.encode_to_vec(),
        ),
    };
    let sealed = key
        .seal(&plain, &body_aad(channel, id, author, kind, key.id()))
        .map_err(unavailable)?;
    let posted = Messaging::post(
        conn,
        &NewMessage {
            channel,
            workspace,
            id,
            author,
            kind,
            reply_to,
            mentions,
            attachments,
            sent_from_thread: match &content {
                Content::Body { from_thread, .. } => *from_thread,
                Content::System(_) => None,
            },
            key_id: key.id(),
            body_ct: &sealed.ciphertext,
            body_nonce: &sealed.nonce,
        },
    )
    .await
    .map_err(|e| match e {
        kizuna_module_messaging::Error::NoSuchReply => {
            Error::NotFound(contract::NO_SUCH_MESSAGE.into())
        }
        other => unavailable(other),
    })?;
    Ok(Written {
        workspace,
        channel,
        id,
        author,
        content,
        head: posted.head,
        quoted: posted.quoted,
        key,
    })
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
            Sent::Again(_) => Err(Error::Unavailable("replayed without a key".into())),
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
        self.send_via(principal, asked, Via::Command(idem)).await
    }

    /// [`Workspaces::send_message_once`], for a command or for a scheduled
    /// message's job (7.5): that is claimed in the send's transaction
    /// (`NotFound` `NOT_SCHEDULED` when it was sent, cancelled or failed
    /// already, and nothing is written).
    pub(super) async fn send_via(
        &self,
        principal: Uuid,
        asked: &contract::SendMessage,
        via: Via,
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
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace: ws,
                    channel: self.asked_of(channel),
                    permission: ChannelPermission::Post,
                },
            )
            .await;
        if !may {
            return Err(Error::Forbidden(contract::CANNOT_POST));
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
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        // The key first: the message only for a new one (docs/03 §5.5).
        if let Some(sent) =
            once::claimed_send(&mut tx, principal, idem, COMMAND, target, id).await?
        {
            drop(tx);
            return self.sent_before(sent).await;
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
        tx.commit().await.map_err(unavailable)?;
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
        thread: None,
        also: None,
        created: None,
    }
}

#[cfg(test)]
#[path = "replies_tests.rs"]
mod replies_tests;

#[cfg(test)]
#[path = "rich_tests.rs"]
mod rich_tests;
