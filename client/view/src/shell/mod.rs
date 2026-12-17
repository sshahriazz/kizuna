//! The shell's view models (S2, docs/04 §9.5): what the workspace rail, the
//! channel header, the status bar and the connection banner show. The
//! sidebar's channels are [`crate::ChannelListModel`]'s.
//!
//! Each is built per topic as the crate docs' rules say, so a region of the
//! app's shell redraws only when what it shows changed: the round trip
//! moving redraws the status bar alone, never the banner beside it.

pub mod header;
pub mod rail;
pub mod status_bar;

pub use header::{ChannelHeaderArgs, ChannelHeaderModel, HeaderChannel, members_label};
pub use rail::{RailArgs, RailModel, RailWorkspace};
pub use status_bar::{BannerModel, Link, LinkBanner, StatusBarModel};

/// The rail's region, for screen readers (and the F6 cycle).
pub const RAIL: &str = rail::REGION;
