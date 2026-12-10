//! Conversation's commands about threads: making one under a message,
//! following it, and the threads the person follows.

use kizuna_client_core::backend::{
    ChannelId, ConversationCommand, ConversationReply, ErrorCode, MessageId, MessagingCommand,
    MessagingReply, Thread, ThreadFollowing, ThreadsQuery,
};
use kizuna_contract_conversation::threads;

use super::{general_of_a_team, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "create_thread",
        covers: &[threads::CREATE_THREAD],
        run: create_thread,
    },
    Scenario {
        name: "set_thread_following",
        covers: &[threads::SET_THREAD_FOLLOWING],
        run: set_thread_following,
    },
    Scenario {
        name: "fetch_followed_threads",
        covers: &[threads::FETCH_FOLLOWED_THREADS],
        run: fetch_followed_threads,
    },
];

/// The person says `text` in `channel`; the message's id.
fn say(w: &mut dyn World, channel: ChannelId, text: &str) -> Result<MessageId, Failure> {
    let sent = w.me().messaging(MessagingCommand::SendMessage {
        channel,
        text: text.into(),
    })?;
    Ok(want!(sent, MessagingReply::MessageSent { id, .. } => id))
}

fn create(channel: ChannelId, message: MessageId) -> ConversationCommand {
    ConversationCommand::CreateThread { channel, message }
}

/// A thread under a new message ("Lunch?") in a new team's #general.
fn a_thread(w: &mut dyn World) -> Result<Thread, Failure> {
    let general = general_of_a_team(w)?;
    let root = say(w, general, "Lunch?")?;
    Ok(want!(
        w.me().conversation(create(general, root))?,
        ConversationReply::Thread(t) => t
    ))
}

fn follow(thread: ChannelId, following: bool) -> ConversationCommand {
    ConversationCommand::SetThreadFollowing { thread, following }
}

/// The threads the person follows: each one's id and its root's text.
fn followed(w: &mut dyn World) -> Result<Vec<(ChannelId, Option<String>)>, Failure> {
    let fetched = w
        .me()
        .conversation(ConversationCommand::FetchFollowedThreads(
            ThreadsQuery::default(),
        ))?;
    let page = want!(fetched, ConversationReply::FollowedThreads(page) => page);
    Ok(page
        .threads
        .iter()
        .map(|t| (t.thread.id, t.root.as_ref().map(|m| m.text.clone())))
        .collect())
}

fn create_thread(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let general = general_of_a_team(w)?;
    let root = say(w, general, "Lunch?")?;
    let thread = want!(
        w.me().conversation(create(general, root))?,
        ConversationReply::Thread(t) => t
    );
    same!(
        (
            thread.channel,
            thread.root,
            thread.created_by,
            thread.following
        ),
        (general, Some(root), Some(me), true),
        "a thread under it, followed by its maker"
    );
    same!(
        w.me().conversation(create(general, root))?,
        ConversationReply::Thread(thread.clone()),
        "the same one again"
    );
    w.me().refused(
        create(general, unknown()),
        ErrorCode::NotFound,
        threads::NO_SUCH_ROOT,
    )
}

fn set_thread_following(w: &mut dyn World) -> Result<(), Failure> {
    let thread = a_thread(w)?.id;
    same!(
        w.me().conversation(follow(thread, false))?,
        ConversationReply::ThreadFollowing(ThreadFollowing {
            thread,
            following: false,
        }),
        "unfollowed"
    );
    same!(
        w.me().conversation(follow(thread, true))?,
        ConversationReply::ThreadFollowing(ThreadFollowing {
            thread,
            following: true,
        }),
        "followed again"
    );
    w.me().refused(
        follow(unknown(), true),
        ErrorCode::NotFound,
        threads::NO_SUCH_THREAD,
    )
}

fn fetch_followed_threads(w: &mut dyn World) -> Result<(), Failure> {
    let thread = a_thread(w)?.id;
    same!(
        followed(w)?,
        [(thread, Some("Lunch?".to_owned()))],
        "the thread, under its message"
    );
    w.me().conversation(follow(thread, false))?;
    ensure!(followed(w)?.is_empty(), "none once unfollowed");
    Ok(())
}
