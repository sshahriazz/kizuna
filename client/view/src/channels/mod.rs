//! Channels, live (S14; plan V4.7, catalog slices 5.1 to 5.5 and 7.5):
//! the create dialog's checks ([`create`]), the browser ([`browse`]), the
//! details panel ([`details`]; a DM's, [`dm_details`]), a channel's menu
//! and membership ([`menu`]), the pins panel ([`pins`]), the Files panel
//! ([`files`]) and the Saved screen with its Scheduled tab ([`saved`]). The sidebar's sections and collapsed
//! categories are the channel list's ([`crate::channel_list::groups`]).

pub mod browse;
pub mod create;
pub mod details;
pub mod dm_details;
pub mod files;
pub mod menu;
pub mod pins;
pub mod saved;
pub mod words;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_keeping;

pub use browse::{BrowseArgs, BrowseModel, BrowseRow, BrowseState, RowAction};
pub use details::{DetailsArgs, DetailsModel};
pub use dm_details::{DmDetailsArgs, DmDetailsModel, DmPerson};
pub use files::{FileRow, FilesArgs, FilesModel, FilesState};
pub use menu::{ChannelMenu, Choice, Membership, SectionChoice, channel_menu, membership};
pub use pins::{PinRow, PinsArgs, PinsModel};
pub use saved::{Item, SavedArgs, SavedModel, SavedRow, SavedTab};
