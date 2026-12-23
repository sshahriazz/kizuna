//! Threads (slice 9.3): making one under a message, and following it. A
//! thread made now goes to the channel's subscribers as
//! `messaging.thread_started` in the channel's order; following changes go
//! to the person's other sessions as `conversation.channel_member_updated`.
//! Replies are sends to the thread's id (`messaging.send_message`). The
//! threads inbox (9.4) is `conversation.fetch_followed_threads`; threads by
//! their ids (G86), `conversation.fetch_threads`. Split from [`super`] to keep it small.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::threads::{
    CHANNEL_MEMBER_UPDATED, CreateThread, FOLLOWED_THREADS_TYPE, FetchFollowedThreads,
    FetchThreads, SetThreadFollowing, THREAD_FOLLOWING_TYPE, THREAD_TYPE, THREADS_TYPE,
};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::channels;
use crate::gateway::registry::Push;
use crate::workspaces;

/// `conversation.create_thread` (post in the channel): the thread.
pub(super) async fn create_thread(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = CreateThread::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .create_thread(caller.principal, &asked)
        .await
    {
        Ok((thread, begun)) => {
            if let Some(begun) = &begun {
                channels::deliver_thread_started(commands.here(), begun).await;
            }
            ok(THREAD_TYPE, thread.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.set_thread_following` (see the thread): where it stands;
/// the caller's other sessions hear it when it changed.
pub(super) async fn set_thread_following(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = SetThreadFollowing::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .set_thread_following(caller.principal, &asked)
        .await
    {
        Ok((following, changed)) => {
            let payload = following.encode_to_vec();
            if changed {
                let push = Push::new(CHANNEL_MEMBER_UPDATED, payload.clone());
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            ok(THREAD_FOLLOWING_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_followed_threads`: a page of the caller's threads
/// inbox (9.4).
pub(super) async fn fetch_followed_threads(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = FetchFollowedThreads::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_followed_threads(caller.principal, &asked)
        .await
    {
        Ok(page) => ok(FOLLOWED_THREADS_TYPE, page.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `conversation.fetch_threads`: those of the threads named that the caller
/// may see now (G86).
pub(super) async fn fetch_threads(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = FetchThreads::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_threads(caller.principal, &asked)
        .await
    {
        Ok(found) => ok(THREADS_TYPE, found.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
