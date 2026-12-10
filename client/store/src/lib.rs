//! The client's stores: workspaces, channels, DMs, threads and forums,
//! messages, people and their presence, the person's sessions,
//! preferences, layout and the invites to them, as the server last said
//! them (ADR 038).
//!
//! - **Plain Rust:** no GPUI and no clock reads; time comes from the
//!   caller.
//! - **Changed only by their caller:** each store keeps what the server
//!   last said and changes only when its caller tells it what was asked,
//!   answered or pushed (`asked`, `replied`, `pushed`), and hands back what
//!   to send next (`take_*`).
//! - **Driven** by the engine (`kizuna-client-engine`; docs/CLIENT-WORK.md,
//!   C1.1 and C1.2), which owns them.

mod channel_store;
mod dm_store;
mod forum_store;
mod invitations;
mod layout_store;
mod message_store;
mod people_store;
mod presences;
mod sessions;
mod settings;
mod thread_store;
mod workspaces;

pub use channel_store::Channels;
pub use dm_store::Dms;
pub use forum_store::Forums;
pub use invitations::Invitations;
pub use layout_store::Layout;
pub use message_store::{
    Delivery, KEEP, LOCAL_PREFIX, LocalId, MessageKey, Messages, NOT_SENT, Outgoing, Page, RECENT,
    Window,
};
pub use people_store::People;
pub use presences::Presences;
pub use sessions::{DeviceSessions, SessionsAnswer};
pub use settings::Settings;
pub use thread_store::Threads;
pub use workspaces::Workspaces;

/// A test's id named `name`: its letters as the id's bytes (zeros after),
/// so ids read as names, order as names do, and different names differ.
/// A name over 16 bytes is refused, never cut (two would be one id).
#[cfg(test)]
fn test_id<T>(name: &str) -> kizuna_client_core::backend::Id<T> {
    assert!(
        name.len() <= 16,
        "a test id's name is at most 16 bytes: {name:?}"
    );
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    kizuna_client_core::backend::Id::from_bytes(bytes)
}
