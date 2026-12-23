//! Threads (slices 9.3, 9.4) on the wire.

use kizuna_client_core::backend::{
    ChannelId, ConversationReply, FollowedThread, FollowedThreads, IdError, MessageId, Push,
    Thread, ThreadFollowing, ThreadsQuery,
};
use kizuna_contract_conversation::threads;
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{id, ids, maybe_id, optional_id};
use super::super::{Fault, Request, decode};
use super::dms::last_message;

pub(super) fn create(channel: ChannelId, message: MessageId) -> Request {
    Request::new(
        threads::CREATE_THREAD,
        &threads::CreateThread {
            channel_id: channel.to_wire(),
            message_id: message.to_wire(),
        },
    )
}

pub(super) fn follow(thread: ChannelId, following: bool) -> Request {
    Request::new(
        threads::SET_THREAD_FOLLOWING,
        &threads::SetThreadFollowing {
            thread_id: thread.to_wire(),
            following,
        },
    )
}

pub(super) fn fetch(query: &ThreadsQuery) -> Request {
    let (before_activity_ms, before_thread) = match query.before {
        Some((activity_ms, thread)) => (activity_ms, Some(thread)),
        None => (0, None),
    };
    Request::new(
        threads::FETCH_FOLLOWED_THREADS,
        &threads::FetchFollowedThreads {
            workspace_id: optional_id(query.workspace),
            before_activity_ms,
            before_thread_id: optional_id(before_thread),
            limit: query.limit,
        },
    )
}

pub(super) fn by_id(asked: &[ChannelId]) -> Request {
    Request::new(
        threads::FETCH_THREADS,
        &threads::FetchThreads {
            thread_ids: asked.iter().map(|t| t.to_wire()).collect(),
        },
    )
}

pub(super) fn found(any: &Any) -> Result<ConversationReply, Fault> {
    let page: threads::Threads = decode(any, threads::THREADS_TYPE)?;
    let found = page
        .threads
        .into_iter()
        .map(thread)
        .collect::<Result<_, _>>()?;
    Ok(ConversationReply::Threads(found))
}

pub(super) fn made(any: &Any) -> Result<ConversationReply, Fault> {
    let t: threads::Thread = decode(any, threads::THREAD_TYPE)?;
    Ok(ConversationReply::Thread(thread(t)?))
}

pub(super) fn followed(any: &Any) -> Result<ConversationReply, Fault> {
    let f: threads::ThreadFollowing = decode(any, threads::THREAD_FOLLOWING_TYPE)?;
    Ok(ConversationReply::ThreadFollowing(following(&f)?))
}

pub(super) fn inbox(any: &Any) -> Result<ConversationReply, Fault> {
    let page: threads::FollowedThreads = decode(any, threads::FOLLOWED_THREADS_TYPE)?;
    let mut rows = Vec::with_capacity(page.threads.len());
    for row in page.threads {
        // A row without its thread isn't a row.
        let Some(t) = row.thread else {
            return Err(Fault::NotUnderstood);
        };
        rows.push(FollowedThread {
            thread: thread(t)?,
            reply_count: row.reply_count,
            last_reply_at_ms: row.last_reply_at_ms,
            recent_authors: ids(&row.recent_author_ids)?,
            last_message_seq: row.last_message_seq,
            last_read_seq: row.last_read_seq,
            unread: row.unread,
            activity_ms: row.activity_ms,
            root: row.root.map(last_message).transpose()?,
        });
    }
    Ok(ConversationReply::FollowedThreads(FollowedThreads {
        threads: rows,
        more: page.more,
        unread_count: page.unread_count,
    }))
}

/// `conversation.channel_member_updated`: following a thread, or not.
pub(super) fn push(payload: &[u8]) -> Result<Option<Push>, IdError> {
    match threads::ThreadFollowing::decode(payload) {
        Ok(f) => Ok(Some(Push::ThreadFollowing(following(&f)?))),
        Err(_) => Ok(None),
    }
}

/// A thread as the app keeps it.
pub(super) fn thread(t: threads::Thread) -> Result<Thread, IdError> {
    Ok(Thread {
        id: id(&t.id)?,
        channel: id(&t.channel_id)?,
        root: maybe_id(&t.root_message_id)?,
        workspace: maybe_id(&t.workspace_id)?,
        created_by: maybe_id(&t.created_by)?,
        created_at_ms: t.created_at_ms,
        following: t.following,
    })
}

fn following(f: &threads::ThreadFollowing) -> Result<ThreadFollowing, IdError> {
    Ok(ThreadFollowing {
        thread: id(&f.thread_id)?,
        following: f.following,
    })
}
