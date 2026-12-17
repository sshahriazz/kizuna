//! The screen's own words; the rows' words are the view model's
//! (`kizuna_client_view::channel::words`).
//!
//! **Not in docs/04 yet** (written here for the copy pass to settle):
//!
//! - [`THREADS_LATER`] "Opening threads is coming soon.", the thread summary's description
//!   while the thread pane isn't built.

/// Why the thread summary doesn't open its thread yet.
pub const THREADS_LATER: &str = "Opening threads is coming soon.";
