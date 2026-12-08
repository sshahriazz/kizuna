//! Writing a message in the caller's transaction (slice 6.1): sealing it
//! with the author's data key and committing it as the channel's next
//! message. Split from [`super`] to keep it small; the send, the join
//! messages and thread replies share it.

use kizuna_contract_messaging::{self as contract, Message as _};
use kizuna_module_conversation::Conversation;
use kizuna_module_crypto::{DataKey, Keys, Prepared};
use kizuna_module_messaging::{Head, Kind, Mentions, Messaging, NewMessage, Stored, body_aad};
use kizuna_module_readstate::{NotificationKind, notifications};
use sqlx::PgConnection;
use uuid::Uuid;

use super::super::messages::CANT_SEND_NOW;
use super::super::{Error, unavailable};

/// What a message says, before it is sealed.
pub(in crate::workspaces) enum Content {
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
pub(in crate::workspaces) struct Written {
    pub(in crate::workspaces) workspace: Option<Uuid>,
    pub(in crate::workspaces) channel: Uuid,
    pub(in crate::workspaces) id: Uuid,
    pub(in crate::workspaces) author: Uuid,
    pub(in crate::workspaces) content: Content,
    pub(in crate::workspaces) head: Head,
    /// A reply's original, sealed, as the send's statement read it.
    pub(in crate::workspaces) quoted: Option<Stored>,
    /// The key it was sealed with (a thread reply's copy is sealed with
    /// it too, 9.3).
    pub(in crate::workspaces) key: DataKey,
}

impl Written {
    /// The message's seq and id.
    pub(in crate::workspaces) fn at(&self) -> (i64, Uuid) {
        (self.head.last_seq, self.id)
    }

    pub(in crate::workspaces) fn author(&self) -> Uuid {
        self.author
    }

    pub(in crate::workspaces) fn key(&self) -> &DataKey {
        &self.key
    }

    /// Whom it mentions or replies to directly (not its author), each
    /// once: what their mention counts go up for (8.3).
    pub(super) fn direct(&self) -> Vec<Uuid> {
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
    pub(super) fn told(&self) -> Vec<notifications::New> {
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
pub(in crate::workspaces) fn key_error(e: kizuna_module_crypto::Error) -> Error {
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
pub(in crate::workspaces) async fn write(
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
    // A forum post's activity and replies (its stored sort keys); a no-op
    // anywhere else.
    Conversation::post_written_in(
        conn,
        channel,
        crate::workspaces::messages::created_ms(id),
        posted.head.message_count,
    )
    .await
    .map_err(unavailable)?;
    // Search's event (12.2), in the same transaction.
    crate::workspaces::search_events::message_changed(
        conn,
        crate::workspaces::search_events::Changed {
            workspace,
            channel,
            message: id,
            seq: posted.head.last_seq,
            change: kizuna_contract_events::MessageChange::Created,
            actor: author,
        },
    )
    .await?;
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
