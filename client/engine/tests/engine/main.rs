//! The engine's tests (C15): plain Rust, a fake clock (moments made up),
//! no window. One test binary.
//!
//! - **Scripted** (`access`, `account`, `compliance`, `conversation`,
//!   `directory`, `events`, `identity`, `intents`, `jump_unread`, `kept_drafts`,
//!   `kept_outbox`, `lifecycle`, `media`,
//!   `messaging`, `own_copies`, `presence_resend`, `readstate`, `readstate_threads`, `retry`, `retry_kinds`, `retry_queue`, `retry_set_state`,
//!   `revisions`, `sending`, `settings`, `snapshots`): a
//!   scripted backend records what the engine sends and hands it the
//!   events a test queues, so each test sees exactly what an intent or an
//!   event marks. The rule under test (C2.1): each intent and
//!   each event marks exactly the topics whose state it changed, and no
//!   others; revisions only grow.
//! - **Simulated** (`simulated`): the simulation (`MockBackend`) end to
//!   end, as views use the engine (moved from `kizuna-session`'s GPUI
//!   tests), driven only by the wakes the engine hands back.
//!
//! What stays in `kizuna-session` is its GPUI wiring: topics and notices
//! as events, the wake timer, the "Slow down" ticker, effects run with
//! the host's vault and state folder.
//!
//! Every module is `cfg(test)` so clippy counts it as test code: the
//! engine forbids unwrap, expect, panic and unchecked indexing elsewhere
//! (clippy.toml's `allow-*-in-tests` cover `#[test]` functions and
//! `#[cfg(test)]` items only).

#[cfg(test)]
mod access;
#[cfg(test)]
mod account;
#[cfg(test)]
mod compliance;
#[cfg(test)]
mod conversation;
#[cfg(test)]
mod directory;
#[cfg(test)]
mod events;
#[cfg(test)]
mod identity;
#[cfg(test)]
mod intents;
#[cfg(test)]
mod jump_unread;
#[cfg(test)]
mod kept_drafts;
#[cfg(test)]
mod kept_outbox;
#[cfg(test)]
mod lifecycle;
#[cfg(test)]
mod media;
#[cfg(test)]
mod messaging;
#[cfg(test)]
mod own_copies;
#[cfg(test)]
mod presence_resend;
#[cfg(test)]
mod readstate;
#[cfg(test)]
mod readstate_threads;
#[cfg(test)]
mod recent_searches;
#[cfg(test)]
mod retry;
#[cfg(test)]
mod retry_kinds;
#[cfg(test)]
mod retry_queue;
#[cfg(test)]
mod retry_set_state;
#[cfg(test)]
mod revisions;
#[cfg(test)]
mod sending;
#[cfg(test)]
mod settings;
#[cfg(test)]
mod simulated;
#[cfg(test)]
mod snapshots;
#[cfg(test)]
mod support;
