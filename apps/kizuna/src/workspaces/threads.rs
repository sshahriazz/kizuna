//! Threads (slice 9.3; ADR 011, docs/02 §9.32): a thread is a channel of
//! its own under one message of its channel, with its own seq and read
//! state and its parent's permissions.
//!
//! - **Making one** ([`Workspaces::create_thread`]): post in the channel;
//!   one transaction locks the message (two at once get one thread),
//!   makes the thread (conversation; its maker and the root's author follow it), sets the
//!   message's `thread_id` as the channel's next change (messaging, its
//!   own seq and event, so resync carries it) and writes the thread's
//!   `channel#parent` fact in the authz outbox (the parent's aggregate).
//!   Asked again: the same thread, nothing written.
//! - **Who may** read, reply, react or hear a thread is who may in its
//!   parent: questions about a thread are asked about its parent
//!   ([`Workspaces::asked_of`]), so a revocation there counts at once and
//!   the decision is shared.
//! - **Replies** are sends to the thread's id ([`super::send`]); in the
//!   same transaction the replier follows the thread and has read their
//!   reply, the root's author is told in the inbox (a reply), and with
//!   `also_to_channel` a copy goes in the channel
//!   ([`Workspaces::replied_in`]). Only the copy moves the channel's
//!   head: a thread reply never makes its channel unread.
//! - **Summaries** are the thread's own head (count, last reply, last
//!   writers), kept by each reply; pages carry those of their threads
//!   ([`Workspaces::summaries_of`]), one primary-key read for all, and
//!   which of them the reader follows ([`Workspaces::followed_marks`],
//!   one read of the follows' key).

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::threads::{
    self as contract, CANT_REPLY, NO_SUCH_ROOT, NO_SUCH_THREAD, NOT_THREADABLE,
};
use kizuna_contract_messaging::threads::{ThreadStarted, ThreadSummary};
use kizuna_contract_messaging::{self as messaging};
use kizuna_module_access::{Change, Question, outbox};
use kizuna_module_conversation::{Conversation, NewThread, Thread};
use kizuna_module_crypto::{Keys, Prepared};
use kizuna_module_messaging::{Messaging, ThreadHead};
use kizuna_module_readstate::{Mark, NotificationKind, notifications};
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::{bytes, created_ms};
use super::send::{Content, Written, write};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A thread just made: where to tell, and what.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadBegun {
    pub workspace: Option<Uuid>,
    /// The thread's channel.
    pub channel: Uuid,
    pub event: ThreadStarted,
}

/// What a reply in a thread did besides itself.
pub(super) struct Replied {
    /// The thread's summary after it, for the channel's subscribers.
    pub summary: ThreadSummary,
    /// The copy in the channel (`also_to_channel`).
    pub also: Option<Written>,
}

fn id(raw: &[u8]) -> Result<Uuid, Error> {
    Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))
}

/// `thread` as the contract carries it for someone who does or doesn't
/// follow it.
pub(super) fn to_contract(thread: &Thread, following: bool) -> contract::Thread {
    contract::Thread {
        id: bytes(thread.id),
        channel_id: bytes(thread.parent),
        root_message_id: thread.root.map(bytes).unwrap_or_default(),
        workspace_id: thread.workspace.map(bytes).unwrap_or_default(),
        created_by: bytes(thread.created_by),
        created_at_ms: thread.created_at_ms,
        following,
    }
}

/// A thread's summary from its head (none yet: no replies).
pub(super) fn summary(
    (thread, channel, root): (Uuid, Uuid, Option<Uuid>),
    head: Option<&ThreadHead>,
) -> ThreadSummary {
    ThreadSummary {
        thread_id: bytes(thread),
        channel_id: bytes(channel),
        root_message_id: root.map(bytes).unwrap_or_default(),
        reply_count: head.map_or(0, |h| u32::try_from(h.message_count).unwrap_or(0)),
        last_reply_at_ms: head.and_then(|h| h.last_message_id).map_or(0, created_ms),
        recent_author_ids: head
            .map(|h| h.recent_author_ids.iter().map(|a| bytes(*a)).collect())
            .unwrap_or_default(),
        last_message_seq: head.map_or(0, |h| u64::try_from(h.last_message_seq).unwrap_or(0)),
    }
}

impl Workspaces {
    /// `channel` if `principal` may post in it (a thread: in its parent);
    /// `None` for no such channel or no post.
    async fn may_post_in(&self, principal: Uuid, channel: Uuid) -> Result<Option<Uuid>, Error> {
        let Some(place) = self.places(&[channel]).await?.remove(&channel) else {
            return Ok(None);
        };
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Channel {
                    workspace: place.workspace(),
                    channel: self.asked_of(channel),
                    permission: ChannelPermission::Post,
                },
            )
            .await;
        Ok(may.then_some(channel))
    }

    /// The thread under `asked`'s message, made if it has none; its maker
    /// follows a new one. What to tell the channel when one was made.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a message no thread goes under (a
    /// system message, a thread's, a forum's); `Forbidden` (`CANT_REPLY`)
    /// without post or for no such channel; `NotFound` (`NO_SUCH_ROOT`)
    /// for a message not in the channel; `Unavailable` when a module
    /// fails.
    pub async fn create_thread(
        &self,
        principal: Uuid,
        asked: &contract::CreateThread,
    ) -> Result<(contract::Thread, Option<ThreadBegun>), Error> {
        let parent = id(&asked.channel_id)?;
        let root = id(&asked.message_id)?;
        if self.may_post_in(principal, parent).await?.is_none() {
            return Err(Error::Forbidden(CANT_REPLY));
        }
        if self.asked_of(parent) != parent {
            return Err(Error::Invalid(NOT_THREADABLE.into()));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let place = Conversation::thread_parent_in(&mut tx, parent)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::Invalid(NOT_THREADABLE.into()))?;
        let found = Messaging::lock_root_in(&mut tx, parent, root)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(NO_SUCH_ROOT.into()))?;
        if found.system || found.from_thread {
            return Err(Error::Invalid(NOT_THREADABLE.into()));
        }
        let new = NewThread {
            parent,
            root,
            workspace: place.workspace,
            by: principal,
        };
        let (thread, fact) = Conversation::create_thread_in(&mut tx, &new)
            .await
            .map_err(unavailable)?;
        let Some(fact) = fact else {
            // There was one already: the same answer, nothing written.
            drop(tx);
            let following = self
                .conversation
                .follows(thread.id, principal)
                .await
                .map_err(unavailable)?;
            return Ok((to_contract(&thread, following), None));
        };
        // The root's author follows it too (9.4: the threads you started).
        if found.author_id != principal {
            Conversation::follow_in(&mut tx, thread.id, found.author_id, true)
                .await
                .map_err(unavailable)?;
        }
        let seq = Messaging::start_thread_in(&mut tx, parent, root, thread.id)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::Unavailable("the root had a thread".into()))?;
        // The parent's aggregate: its workspace, or the DM itself.
        let aggregate = place.workspace.unwrap_or(parent);
        let pending = outbox::record(&mut tx, aggregate, &[Change::touch(fact)])
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        tracing::info!(thread = %thread.id, channel = %parent, by = %principal, "thread made");
        let begun = ThreadBegun {
            workspace: place.workspace,
            channel: parent,
            event: ThreadStarted {
                channel_id: bytes(parent),
                message_id: bytes(root),
                thread_id: bytes(thread.id),
                seq: u64::try_from(seq).unwrap_or(0),
            },
        };
        Ok((to_contract(&thread, true), Some(begun)))
    }

    /// `principal` follows `asked`'s thread, or stops: the answer, and
    /// whether it changed (then their other sessions are told).
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `NotFound` (`NO_SUCH_THREAD`) for no
    /// such thread or one they can't see; `Unavailable` when a module
    /// fails.
    pub async fn set_thread_following(
        &self,
        principal: Uuid,
        asked: &contract::SetThreadFollowing,
    ) -> Result<(contract::ThreadFollowing, bool), Error> {
        let thread = id(&asked.thread_id)?;
        let seen = self.can_see(principal, &[thread]).await? == [true];
        if !seen || self.asked_of(thread) == thread {
            return Err(Error::NotFound(NO_SUCH_THREAD.into()));
        }
        let mut conn = self.pool.acquire().await.map_err(unavailable)?;
        let changed = Conversation::follow_in(&mut conn, thread, principal, asked.following)
            .await
            .map_err(unavailable)?;
        Ok((
            contract::ThreadFollowing {
                thread_id: asked.thread_id.clone(),
                following: asked.following,
            },
            changed,
        ))
    }

    /// Thread `channel`, when it is one (from the place cache first).
    pub(super) async fn thread_of(&self, channel: Uuid) -> Result<Option<Thread>, Error> {
        if self.asked_of(channel) == channel {
            return Ok(None);
        }
        self.conversation.thread(channel).await.map_err(unavailable)
    }

    /// The author of message `root` of `channel`, if it is there.
    pub(super) async fn author_of(&self, channel: Uuid, root: Uuid) -> Result<Option<Uuid>, Error> {
        Ok(self
            .messaging
            .quoted(&[(channel, root)])
            .await
            .map_err(unavailable)?
            .pop()
            .map(|m| m.author_id))
    }

    /// In a reply's transaction (`conn`), after `written` (the reply in
    /// `thread` by `author`): they follow the thread and have read their
    /// reply; the root's author (`root_author`) is told unless the reply
    /// told them already or is theirs; with `also`, the copy goes in the
    /// channel, sealed with the reply's key.
    pub(super) async fn replied_in(
        keys: &Keys,
        conn: &mut PgConnection,
        (thread, root_author): (&Thread, Option<Uuid>),
        written: &Written,
        also: Option<Content>,
        told: &mut Vec<notifications::New>,
    ) -> Result<Replied, Error> {
        let (seq, reply) = written.at();
        let author = written.author();
        Conversation::follow_in(conn, thread.id, author, true)
            .await
            .map_err(unavailable)?;
        kizuna_module_readstate::ReadStates::mark_in(
            conn,
            author,
            &[Mark {
                channel: thread.id,
                workspace: thread.workspace,
                seq,
                message_id: Some(reply),
            }],
        )
        .await
        .map_err(unavailable)?;
        if let Some(owner) = root_author
            && owner != author
            && !told.iter().any(|n| n.principal == owner)
        {
            told.push(notifications::New {
                principal: owner,
                kind: NotificationKind::Reply,
                workspace: thread.workspace,
                channel: thread.id,
                message: reply,
                actor: author,
                emoji: None,
            });
        }
        let also = match also {
            Some(content) => Some(
                write(
                    keys,
                    conn,
                    Prepared::Ready(written.key().clone()),
                    (thread.workspace, thread.parent, Uuid::now_v7()),
                    author,
                    content,
                )
                .await?,
            ),
            None => None,
        };
        let head = Messaging::thread_heads_in(conn, &[thread.id])
            .await
            .map_err(unavailable)?
            .pop();
        Ok(Replied {
            summary: summary((thread.id, thread.parent, thread.root), head.as_ref()),
            also,
        })
    }

    /// The summaries of the threads under `messages` (each once), read
    /// together from the threads' heads.
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn summaries_of(
        &self,
        messages: &[&messaging::ChatMessage],
    ) -> Result<Vec<ThreadSummary>, Error> {
        let mut wanted: Vec<(Uuid, Uuid, Option<Uuid>)> = Vec::new();
        for m in messages {
            let (Ok(thread), Ok(channel), Ok(root)) = (
                Uuid::from_slice(&m.thread_id),
                Uuid::from_slice(&m.channel_id),
                Uuid::from_slice(&m.id),
            ) else {
                continue;
            };
            if !wanted.iter().any(|(t, _, _)| *t == thread) {
                wanted.push((thread, channel, Some(root)));
            }
        }
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = wanted.iter().map(|(t, _, _)| *t).collect();
        let heads = self
            .messaging
            .thread_heads(&ids)
            .await
            .map_err(unavailable)?;
        Ok(wanted
            .into_iter()
            .map(|w| summary(w, heads.iter().find(|h| h.thread == w.0)))
            .collect())
    }

    /// The threads under `messages` (a page of history, a resync's) that
    /// `principal` follows, each once, by their channel and root:
    /// `History.followed` and `ChannelDelta.followed` (G107). One read of
    /// the follows' key, none for a page without threads.
    ///
    /// # Errors
    /// `Unavailable` when conversation fails.
    pub(super) async fn followed_marks(
        &self,
        principal: Uuid,
        messages: &[&messaging::ChatMessage],
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>, Error> {
        let mut under: Vec<(Uuid, &messaging::ChatMessage)> = messages
            .iter()
            .filter_map(|m| Some((Uuid::from_slice(&m.thread_id).ok()?, *m)))
            .collect();
        under.sort_unstable_by_key(|(thread, _)| *thread);
        under.dedup_by_key(|(thread, _)| *thread);
        let threads: Vec<Uuid> = under.iter().map(|(thread, _)| *thread).collect();
        let followed = self
            .conversation
            .followed_among(principal, &threads)
            .await
            .map_err(unavailable)?;
        Ok(under
            .into_iter()
            .filter(|(thread, _)| followed.contains(thread))
            .map(|(_, m)| (m.channel_id.clone(), m.id.clone()))
            .collect())
    }

    /// Those of `people` who follow thread `thread`: whom its head goes
    /// to (unread, 9.4).
    pub async fn followers_among(&self, thread: Uuid, people: &[Uuid]) -> Vec<Uuid> {
        match self.conversation.followers_among(thread, people).await {
            Ok(followers) => followers,
            Err(e) => {
                tracing::warn!(error = %e, %thread, "followers not readable: no heads told");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
