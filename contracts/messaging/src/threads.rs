//! Threads as messages see them (slice 9.3): the payloads in
//! `proto/kizuna/messaging/v1/threads.proto` (the op table is there). A
//! thread is made with `conversation.create_thread`; its replies are sent
//! with [`crate::SEND_MESSAGE`] to the thread's id.

pub use super::generated::{ThreadStarted, ThreadSummary, ThreadUpdated};

/// `Event.type`: [`ThreadStarted`], to the channel's subscribers.
pub const THREAD_STARTED: &str = "messaging.thread_started";
/// `Event.type`: [`ThreadUpdated`], to the channel's subscribers after
/// each reply in one of its threads.
pub const THREAD_UPDATED: &str = "messaging.thread_updated";
/// How many of a thread's latest distinct writers its summary names.
pub const RECENT_AUTHORS_MAX: usize = 3;
