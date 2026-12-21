//! Accessibility (docs/04 §11.1, §11.3, §11.4): the OS settings the UI follows, the text size,
//! and the accessibility tree as screen readers get it.
//!
//! - [`Prefs`]: reduce motion (the OS's or the person's own), increase contrast (the OS's) and
//!   the text size, 90–130 % (the OS's, or the person's own with ⌘+ ⌘− ⌘0), always show
//!   focus rings and underline links (the person's own), and how each reaches GPUI, the theme
//!   and the kit (the table in `a11y/prefs.rs`).
//! - [`use_os_settings`]: the app's one call to follow the platform's settings (macOS reads
//!   them through AppKit; GPUI reads only the text size) and to let the tree be turned on.
//! - [`follow`]: per window, re-reads the OS settings whenever the window becomes active.
//! - [`text`]: text a screen reader can read on its own.
//! - [`Snapshot`]: GPUI's AccessKit tree as plain data, for the Gallery's inspector and the
//!   snapshot tests, with [`Snapshot::problems`].
//! - [`cached`]: a cached region (a view drawn again only for its own changes) that a screen
//!   reader keeps on a partial redraw: uncached while the tree is on.
//!
//! Live regions ("Copied", the connection's state) need an AccessKit property GPUI sets only
//! through `a11y_synthetic_children`, which the press core owns (T1's rule 6): they go through
//! [`crate::press::live`] (K16), as the status components and the copy field do (K19).

mod cached;
mod os;
mod parse;
mod prefs;
mod snapshot;

use gpui::{ElementId, SharedString};

pub use cached::{cached, measure, measure_laid_out};
pub use os::{
    Activator, activate, platform_activate, platform_prefs, set_activator, use_os_settings,
};
pub use parse::DumpError;
pub(crate) use prefs::init;
pub use prefs::{
    OsPrefs, Prefs, PrefsSource, TEXT_SCALE_STEP, follow, prefs, refresh_os_prefs, set_focus_rings,
    set_os_prefs, set_prefs_source, set_reduce_motion, set_text_scale, set_underline_links,
    step_text_scale,
};
pub use snapshot::{Node, Snapshot};

/// Text a screen reader can read on its own (an AccessKit `Label`).
///
/// Plain strings are not in the accessibility tree (§11.3); use this for text that is not
/// already the name of its container. `id` must be unique among the ids under the nearest
/// ancestor that has one.
#[must_use]
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> gpui::Text {
    gpui::Text::new(id.into(), text.into())
}
