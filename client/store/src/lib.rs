//! The client's stores: workspaces, channels, messages and people, as the
//! server last said them (ADR 038).
//!
//! - **Plain Rust:** no GPUI and no clock reads; time comes from the
//!   caller.
//! - **Changed only by their caller:** each store keeps what the server
//!   last said and changes only when its caller tells it what was asked,
//!   answered or pushed (`asked`, `replied`, `pushed`), and hands back what
//!   to send next (`take_*`).
//! - **Driven** today by the GPUI session, later by the engine
//!   (docs/CLIENT-WORK.md, C1.1 and C1.2).

mod channel_store;
mod message_store;
mod people_store;
mod workspaces;

pub use channel_store::Channels;
pub use message_store::{
    Delivery, KEEP, LOCAL_PREFIX, Messages, NOT_SENT, Outgoing, Page, RECENT, Window,
};
pub use people_store::People;
pub use workspaces::Workspaces;
