//! Channels, live (S14; plan V4.7, catalog slices 5.1 to 5.5 and 7.5), in GPUI on the kit:
//!
//! - **Create** ([`ChannelDialogs::create`], the workspace menu's Create channel and Create
//!   category): the sample's "Create a channel" dialog, its tabs Channel and Category; the
//!   name's rules ticked as it is typed, the type (text, forum or announcement), the category,
//!   Private with its first people. The channel opens once made.
//! - **The browser** ([`BrowseScreen`], the main pane's "Browse channels"): every channel you
//!   may see, searched by name, with Join, Leave, Hide or Show.
//! - **Details** ([`DetailsPanel`], the right panel's default): a channel's name, kind, topic,
//!   members and maker; Members, Pinned messages and Files; Add people (to a private one), Edit
//!   channel and Archive channel for its managers; Leave or Hide. A DM's person or a group's
//!   people, and what can be done with it.
//! - **Files** ([`FilesPanel`], the details' Files): the files sent there, newest first, each as
//!   its message shows it.
//! - **Sections** ([`row_menu`]): a sidebar channel's menu (right-click, Shift+F10) stars it,
//!   moves it between your sections, makes a new one, leaves or hides it; a section's menu
//!   renames or removes it. Categories collapse (synced).
//! - **Pins** ([`PinsPanel`], the header's Pinned messages): the channel's pinned messages,
//!   each leading to its place in the conversation, Unpin for those who may pin.
//! - **Saved** ([`SavedScreen`], the sidebar's Saved): saved messages with their reminders,
//!   Completed, and Scheduled (reschedule, don't send).
//!
//! Logic in `kizuna_client_view::channels`; the host (the app) wires the sidebar, the header
//! and the right panel, and goes where [`ChannelsEvent`] says.

mod add_people;
mod browser;
mod clock;
mod create;
mod details;
mod dialogs;
mod dm_details;
mod files;
mod forms;
mod pins;
pub mod row_menu;
mod saved;
mod saved_rows;

use gpui::actions;
use kizuna_session::{ChannelId, WorkspaceId};

pub use browser::BrowseScreen;
pub use clock::{Clock, set_clock};
pub use details::{DetailsEvent, DetailsPanel};
pub use dialogs::ChannelDialogs;
pub use files::{FilesEvent, FilesPanel};
pub use kizuna_client_view::inbox::Target;
pub use pins::{PinsEvent, PinsPanel};
pub use saved::SavedScreen;

actions!(
    channels,
    [
        /// Show or hide the open channel's pinned messages in the right panel.
        TogglePins,
        /// Show the open channel's details in the right panel.
        ShowDetails
    ]
);

/// Where the host goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelsEvent {
    /// Open `channel` of `workspace` (made, joined, or pressed in the browser).
    Open {
        workspace: WorkspaceId,
        channel: ChannelId,
    },
    /// Open where a saved or scheduled message is.
    OpenTarget(Target),
    /// People were added to a private channel: its details are out of date.
    PeopleAdded(ChannelId),
}

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The channel browser.
    pub const BROWSE_VIEW: &str = "channel-browser";
    /// The details panel.
    pub const DETAILS_VIEW: &str = "channel-details";
    /// A DM's or group's details.
    pub const DM_DETAILS_VIEW: &str = "dm-details";
    /// The Files panel.
    pub const FILES_VIEW: &str = "channel-files";
    /// The pins panel.
    pub const PINS_VIEW: &str = "channel-pins";
    /// The Saved screen.
    pub const SAVED_VIEW: &str = "saved";
    /// The create dialog's body.
    pub const CREATE_VIEW: &str = "create-channel";
}
