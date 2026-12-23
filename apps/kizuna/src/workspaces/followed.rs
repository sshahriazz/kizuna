//! The threads inbox (slice 9.4; docs/02 §9.33): the threads someone
//! follows and can see now, newest activity first, each with its summary,
//! its root opened and whether it is unread.
//!
//! A fixed number of reads whatever the count: the follows
//! (conversation), the decisions (cache, asked of the parents), the
//! threads' heads (messaging) and read states (readstate) together, the
//! positions at the follow of threads never read (one statement), then
//! the page's roots and their keys in one batch. A thread never read is
//! read up to when they began following it, as a channel is up to the
//! join (docs/03 §5.6). The unread count covers every followed thread
//! asked for, not only the page.
//!
//! Live, the threads' heads reach their followers
//! (`channel_head_advanced`, 9.3) and following changes their other
//! sessions (`channel_member_updated`); "Mark all read" is
//! `readstate.mark_read` with the threads' heads.
//!
//! A thread the person doesn't follow is found by its id
//! ([`Workspaces::fetch_threads`], G86).

use std::collections::{HashMap, HashSet};

use futures_util::future::join_all;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::threads::{
    FETCH_THREADS_MAX, FOLLOWED_PAGE_DEFAULT, FOLLOWED_PAGE_MAX, FetchFollowedThreads,
    FetchThreads, FollowedThread, FollowedThreads, TOO_MANY_THREADS, Threads,
};
use kizuna_module_access::{Resource, Source};
use kizuna_module_conversation::Followed;
use kizuna_module_messaging::ThreadHead;
use kizuna_module_readstate::ReadState;
use uuid::Uuid;

use super::dms::last_message;
use super::messages::created_ms;
use super::threads::{summary, to_contract};
use super::unread::Newest;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// One followed thread, as listed.
struct Row {
    followed: Followed,
    head: Option<ThreadHead>,
    read: i64,
    activity_ms: i64,
}

impl Row {
    fn unread(&self) -> bool {
        self.head
            .as_ref()
            .is_some_and(|h| h.last_message_seq > self.read)
    }

    fn key(&self) -> (i64, Uuid) {
        (self.activity_ms, self.followed.thread.id)
    }
}

fn optional_id(raw: &[u8]) -> Result<Option<Uuid>, Error> {
    if raw.is_empty() {
        return Ok(None);
    }
    Uuid::from_slice(raw)
        .map(Some)
        .map_err(|_| Error::Invalid(MALFORMED.into()))
}

impl Workspaces {
    /// The threads `principal` follows and can see now: `workspace`'s and
    /// the DMs' when one is named, else all.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub(super) async fn followed_seen(
        &self,
        principal: Uuid,
        workspace: Option<Uuid>,
    ) -> Result<Vec<Followed>, Error> {
        let all = self
            .conversation
            .followed_of(principal, workspace)
            .await
            .map_err(unavailable)?;
        let ids: Vec<Uuid> = all.iter().map(|f| f.thread.id).collect();
        let seen = self.can_see(principal, &ids).await?;
        Ok(all
            .into_iter()
            .zip(seen)
            .filter_map(|(f, ok)| ok.then_some(f))
            .collect())
    }

    /// A page of `principal`'s threads inbox.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Unavailable` when a module fails.
    pub async fn fetch_followed_threads(
        &self,
        principal: Uuid,
        asked: &FetchFollowedThreads,
    ) -> Result<FollowedThreads, Error> {
        let workspace = optional_id(&asked.workspace_id)?;
        let before = optional_id(&asked.before_thread_id)?.map(|t| (asked.before_activity_ms, t));
        let limit = match asked.limit {
            0 => FOLLOWED_PAGE_DEFAULT,
            n => n.min(FOLLOWED_PAGE_MAX),
        } as usize;
        let followed = self.followed_seen(principal, workspace).await?;
        let ids: Vec<Uuid> = followed.iter().map(|f| f.thread.id).collect();
        let (heads, stored) = tokio::join!(
            self.messaging.thread_heads(&ids),
            self.readstate.states(principal, &ids),
        );
        let mut heads: HashMap<Uuid, ThreadHead> = heads
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.thread, h))
            .collect();
        let stored: HashMap<Uuid, ReadState> = stored
            .map_err(unavailable)?
            .into_iter()
            .map(|s| (s.channel_id, s))
            .collect();
        let newest: HashMap<Uuid, Newest> = heads
            .values()
            .map(|h| (h.thread, (h.last_message_seq, h.last_message_id)))
            .collect();
        let since: Vec<(Uuid, i64)> = followed.iter().map(|f| (f.thread.id, f.since_ms)).collect();
        let read = self.read_positions(&since, &newest, &stored).await?;
        let mut rows: Vec<Row> = followed
            .into_iter()
            .map(|followed| {
                let id = followed.thread.id;
                let head = heads.remove(&id);
                let activity_ms = head
                    .as_ref()
                    .and_then(|h| h.last_message_id)
                    .map_or(followed.thread.created_at_ms, created_ms);
                Row {
                    read: read.get(&id).copied().unwrap_or(0),
                    followed,
                    head,
                    activity_ms,
                }
            })
            .collect();
        let unread_count = rows.iter().filter(|r| r.unread()).count();
        rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.key()));
        if let Some(before) = before {
            rows.retain(|r| r.key() < before);
        }
        let more = rows.len() > limit;
        rows.truncate(limit);
        let mut roots = self.roots(&rows).await?;
        Ok(FollowedThreads {
            threads: rows
                .iter()
                .map(|r| {
                    let t = &r.followed.thread;
                    let s = summary((t.id, t.parent, t.root), r.head.as_ref());
                    FollowedThread {
                        thread: Some(to_contract(t, true)),
                        reply_count: s.reply_count,
                        last_reply_at_ms: s.last_reply_at_ms,
                        recent_author_ids: s.recent_author_ids,
                        last_message_seq: s.last_message_seq,
                        last_read_seq: u64::try_from(r.read).unwrap_or(0),
                        unread: r.unread(),
                        activity_ms: r.activity_ms,
                        root: t.root.and_then(|root| roots.remove(&root)),
                    }
                })
                .collect(),
            more,
            unread_count: u32::try_from(unread_count).unwrap_or(u32::MAX),
        })
    }

    /// Those of `asked`'s threads that `principal` may see now, followed
    /// or not (G86): one read of the threads, then the decision cache about
    /// each of their channels, once per channel. The rest are left out,
    /// with nothing to tell a thread that isn't there from one that isn't
    /// theirs.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or more than `FETCH_THREADS_MAX`;
    /// `Unavailable` when a module fails, or when what they may see can't
    /// be known just now (never answered as if the thread were gone).
    pub async fn fetch_threads(
        &self,
        principal: Uuid,
        asked: &FetchThreads,
    ) -> Result<Threads, Error> {
        if asked.thread_ids.len() > FETCH_THREADS_MAX {
            return Err(Error::Invalid(TOO_MANY_THREADS.into()));
        }
        let ids = asked
            .thread_ids
            .iter()
            .map(|raw| Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into())))
            .collect::<Result<Vec<_>, _>>()?;
        let found = self
            .conversation
            .threads_among(principal, &ids)
            .await
            .map_err(unavailable)?;
        let parents: HashMap<Uuid, Option<Uuid>> =
            found.iter().map(|(t, _)| (t.parent, t.workspace)).collect();
        let a = self.access.authorizer();
        let decided = join_all(parents.into_iter().map(|(channel, workspace)| async move {
            let resource = Resource::Channel { workspace, channel };
            (channel, a.decide(principal, resource).await)
        }))
        .await;
        if decided.iter().any(|(_, d)| d.source == Source::Unavailable) {
            return Err(Error::Unavailable("who sees the threads is unknown".into()));
        }
        let seen: HashSet<Uuid> = decided
            .into_iter()
            .filter_map(|(c, d)| d.allows(ChannelPermission::View).then_some(c))
            .collect();
        Ok(Threads {
            threads: found
                .iter()
                .filter(|(t, _)| seen.contains(&t.parent))
                .map(|(t, following)| to_contract(t, *following))
                .collect(),
        })
    }

    /// The roots of `rows`' threads, opened, by message id: one read and
    /// one batch of keys for all.
    async fn roots(
        &self,
        rows: &[Row],
    ) -> Result<HashMap<Uuid, kizuna_contract_conversation::LastMessage>, Error> {
        let wanted: Vec<(Uuid, Uuid)> = rows
            .iter()
            .filter_map(|r| Some((r.followed.thread.parent, r.followed.thread.root?)))
            .collect();
        if wanted.is_empty() {
            return Ok(HashMap::new());
        }
        let stored = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let opened = self.open_all(stored).await?;
        Ok(opened
            .into_iter()
            .filter_map(|m| Some((Uuid::from_slice(&m.id).ok()?, last_message(m))))
            .collect())
    }
}

#[cfg(test)]
#[path = "followed_tests.rs"]
mod followed_tests;

#[cfg(test)]
#[path = "thread_lookup_tests.rs"]
mod lookup_tests;
