//! The screen's own words; the rows' words are the view model's
//! (`kizuna_client_view::channel::words`).
//!
//! **Not in docs/04 yet** (written here for the copy pass to settle):
//!
//! - [`THREADS_LATER`] "Opening threads is coming soon.", the thread summary's description
//!   while the thread pane isn't built.
//! - [`PROFILES_LATER`] "Profiles are coming soon.", the author's name's description (a
//!   disabled link) while profiles aren't built.

/// Why the thread summary doesn't open its thread yet.
pub const THREADS_LATER: &str = "Opening threads is coming soon.";

/// Why an author's name doesn't open their profile yet.
pub const PROFILES_LATER: &str = "Profiles are coming soon.";
