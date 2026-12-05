//! Overlays (slice 1.10, §6.3 "Overlays"): what opens over the window.
//!
//! - [`QuickSwitcher`]: ⌘K, go to a channel, DM or person (a dialog's content).
//! - [`SearchOverlay`]: search messages with filters; each result shows the
//!   messages around it (a dialog's content).
//! - [`EmojiPicker`]: search, categories, skin tone (a popover's content).
//! - [`InviteForm`]: the invite link and invites by username (a dialog's
//!   content); [`InviteForm::for_workspace`] makes a real workspace's link
//!   on the server (slice 4.2).
//! - [`CreateChannel`]: a new channel or category (a dialog's content);
//!   [`CreateChannel::for_workspace`] makes it in a real workspace on the
//!   server (slice 5.1).
//! - [`confirm_dialog`]: the standard confirmations (leave, sign out, delete,
//!   revoke), built as a kit `Dialog`.
//!
//! The shell opens each of them; this crate draws the content and says what
//! was chosen through events. Messages, emoji and invite candidates are this
//! crate's mock data ([`mock`]); people and channels come from
//! `client-core::mock`.

pub mod mock;

mod confirm;
mod create_channel;
mod emoji;
mod invite;
mod quick_switcher;
mod search;

pub use confirm::{CANCEL, Confirm, ConfirmView, confirm_dialog};
pub use create_channel::{
    CATEGORY_MAX, COMING_SOON, CREATE, CreateChannel, CreateEvent, CreateKind, Created, NAME_MAX,
    PRIVATE_AVAILABLE, TYPES, category_error, category_rules, channel_error, channel_rules,
    offered, type_available,
};
pub use emoji::{COLUMNS, EmojiEvent, EmojiPicker, EmojiRowDown, EmojiRowUp, GRID, recent};
pub use invite::{BY_USERNAME_SOON, Expiry, InviteEvent, InviteForm, MaxUses};
pub use quick_switcher::{QuickSwitcher, QuickSwitcherEvent, RECENT, Target};
pub use search::{DateRange, Filters, Has, SearchEvent, SearchOverlay, highlights, search};

use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::screen::{Place, ScreenInfo};

/// This crate's parts of the inventory (§6.3 "Overlays").
pub const SCREENS: [ScreenInfo; 6] = [
    ScreenInfo {
        id: "overlays.quick-switcher",
        name: "Quick switcher",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Quick switcher", "Quick switcher › ⌘K"],
        path: "⌘K",
    },
    ScreenInfo {
        id: "overlays.search",
        name: "Search",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Search overlay with filters and results in context"],
        path: "⌘F, or Search in the sidebar",
    },
    ScreenInfo {
        id: "overlays.emoji",
        name: "Emoji picker",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Emoji picker"],
        path: "The composer's emoji button, or Add a reaction on a message",
    },
    ScreenInfo {
        id: "overlays.invite",
        name: "Invite people",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Invite modal"],
        path: "Workspace menu → Invite people",
    },
    ScreenInfo {
        id: "overlays.create-channel",
        name: "Create channel or category",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Create channel / category modal"],
        path: "Workspace menu → Create channel",
    },
    ScreenInfo {
        id: "overlays.confirm",
        name: "Confirmations",
        area: "Overlays",
        place: Place::Overlay,
        covers: &["Confirmations"],
        path: "Workspace menu → Leave workspace",
    },
];

/// This crate's shortcuts (the emoji grid's ↑ ↓); register them with the
/// app's before `shortcuts::apply`.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    emoji::shortcuts()
}

#[cfg(test)]
mod tests;
