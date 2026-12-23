//! Threads (slice 9.3): the payloads of
//! `proto/kizuna/conversation/v1/threads.proto` (the op table is there).

pub use super::generated::{
    CreateThread, FetchFollowedThreads, FetchThreads, FollowedThread, FollowedThreads,
    SetThreadFollowing, Thread, ThreadFollowing, Threads,
};

/// `Command.type`: [`CreateThread`] → [`Thread`] (post in the channel).
pub const CREATE_THREAD: &str = "conversation.create_thread";
/// `Command.type`: [`SetThreadFollowing`] → [`ThreadFollowing`] (see the
/// thread).
pub const SET_THREAD_FOLLOWING: &str = "conversation.set_thread_following";
/// `Command.type`: [`FetchFollowedThreads`] → [`FollowedThreads`] (9.4).
pub const FETCH_FOLLOWED_THREADS: &str = "conversation.fetch_followed_threads";
/// [`FollowedThreads`] as the reply's `Any`.
pub const FOLLOWED_THREADS_TYPE: &str =
    "type.googleapis.com/kizuna.conversation.v1.FollowedThreads";
/// Threads per page when the caller doesn't say (the mock lists 40).
pub const FOLLOWED_PAGE_DEFAULT: u32 = 40;
/// At most this many threads per page.
pub const FOLLOWED_PAGE_MAX: u32 = 100;
/// `Command.type`: [`FetchThreads`] → [`Threads`]: threads by their ids,
/// followed or not (G86).
pub const FETCH_THREADS: &str = "conversation.fetch_threads";
/// [`Threads`] as the reply's `Any`.
pub const THREADS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Threads";
/// At most this many threads in one [`FetchThreads`].
pub const FETCH_THREADS_MAX: usize = 100;
/// `Event.type`: [`ThreadFollowing`], to the person's other sessions.
pub const CHANNEL_MEMBER_UPDATED: &str = "conversation.channel_member_updated";
/// [`Thread`] as the reply's `Any`.
pub const THREAD_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.Thread";
/// [`ThreadFollowing`] as the reply's `Any`.
pub const THREAD_FOLLOWING_TYPE: &str =
    "type.googleapis.com/kizuna.conversation.v1.ThreadFollowing";

/// No such channel, or no post there (one answer, so channels can't be
/// probed).
pub const CANT_REPLY: &str = "You can't reply in this channel.";
/// The message isn't in the channel (or was deleted).
pub const NO_SUCH_ROOT: &str = "That message isn't here any more.";
/// A system message, or a message in a thread: no thread under it.
pub const NOT_THREADABLE: &str = "This message can't have a thread.";
/// No such thread, or not the caller's to see (one answer).
pub const NO_SUCH_THREAD: &str = "That thread isn't there any more.";
/// More than [`FETCH_THREADS_MAX`] threads asked for at once.
pub const TOO_MANY_THREADS: &str = "Too many threads at once.";
