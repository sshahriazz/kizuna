//! Direct messages and forum channels (slice 1.10, §6.3 "Threads & DMs"):
//!
//! - [`DmList`]: every direct conversation, searchable; "New message".
//! - [`NewDm`]: the people picker that starts a DM or a group DM.
//! - [`ForumGrid`]: a forum channel's posts as cards, by tag and sorted.
//!
//! Threads themselves (the thread panel and the Threads inbox) are message
//! views, so they live with the message pane (`kizuna-feature-messaging`).
//! The content is mock data (`client-core::mock`).

mod dm_list;
mod forum;
mod new_dm;

pub use dm_list::{DmList, DmListEvent};
pub use forum::{ForumEvent, ForumGrid, Sort};
pub use new_dm::{GROUP_MAX, NewDm, NewDmEvent};

use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::Presence;
use kizuna_ui_kit::screen::{Place, ScreenInfo};

/// This crate's parts of the inventory (§6.3 "Threads & DMs").
pub const SCREENS: [ScreenInfo; 3] = [
    ScreenInfo {
        id: "conversations.dm-list",
        name: "DM list",
        area: "Threads & DMs",
        place: Place::Main,
        covers: &["DM list"],
        path: "⌘⇧K (All direct messages)",
    },
    ScreenInfo {
        id: "conversations.new-dm",
        name: "New DM / group DM picker",
        area: "Threads & DMs",
        place: Place::Overlay,
        covers: &["New DM / group DM picker"],
        path: "⌘N, or \"New message\" in the DM list",
    },
    ScreenInfo {
        id: "conversations.forum",
        name: "Forum channel grid",
        area: "Threads & DMs",
        place: Place::Main,
        covers: &[
            "Forum channel grid",
            "Forum channel grid › posts",
            "Forum channel grid › tags",
            "Forum channel grid › sort",
        ],
        path: "Sidebar → #ideas",
    },
];

/// The kit's presence for a mock person's.
#[must_use]
pub fn presence(p: mock::Presence) -> Presence {
    match p {
        mock::Presence::Online => Presence::Online,
        mock::Presence::Idle => Presence::Idle,
        mock::Presence::DoNotDisturb => Presence::DoNotDisturb,
        mock::Presence::Offline => Presence::Offline,
    }
}

#[cfg(test)]
mod tests;
