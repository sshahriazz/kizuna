//! The app shell's panes (docs/04 §5, §5.1, §9.5): how wide the sidebar and the right panel
//! are, whether they sit beside the main pane, over it, or not at all; how they open and close;
//! the splitters that resize them by pointer and by keyboard; and the pane header.
//!
//! - [`arrange`]: [`PaneSizes`] (what the person chose) and the window's width and class give
//!   an [`Arrangement`] (what shows), keeping the main pane at least `layout-main-min` wide.
//!   Every limit is a layout token (`layout-sidebar`, `layout-panel` and their ranges,
//!   `layout-main-min`, `layout-rail`, the `line-divider` width).
//! - [`Pane`]: a small view around a pane's content (a cached region) that opens and closes it
//!   on K4's retargetable spring (§7.3 rows 1–4), fades its content and its scrim, and asks for
//!   frames for itself only: the shell's own view never animates.
//! - [`Splitter`]: the focusable separator between a pane and the main pane (WAI-ARIA window
//!   splitter): ← → by `splitter_key_step`, Home and End to the pane's narrowest and widest,
//!   Enter collapses a collapsible pane and brings it back; dragged by the pointer below
//!   `splitter_collapse_fraction` of its minimum it collapses; a double click restores the
//!   default width.
//! - [`PaneHeader`]: a pane's heading row: leading control, title, count, subtitle, actions.
//! - [`WorkspaceHead`]: the sidebar's head, the workspace's name as the workspace menu's button.
//! - [`ToggleSidebar`] (⌘⇧D) and [`ToggleRightPanel`] (⌘.) ([`shortcuts`]), registered by the
//!   kit's `init`.
//!
//! The shell itself (rail, regions, saving the sizes) is the app's (task S2).

mod arrange;
mod header;
mod motion;
mod pane;
mod splitter;
mod workspace_head;

use gpui::{App, actions};

pub use arrange::{Arrangement, PaneSizes, Placement, arrange};
pub use header::{PaneHeader, TitleKind, pane_header};
pub use motion::{PaneFrame, PaneMotion};
pub use pane::{Pane, PaneFill, Side};
pub use splitter::{Edge, OnResize, Splitter, dragged, nudged, splitter};
pub use workspace_head::{WorkspaceHead, workspace_head};

use crate::shortcuts::Shortcut;

actions!(
    shell,
    [
        /// Show or hide the sidebar.
        ToggleSidebar,
        /// Show or hide the right panel.
        ToggleRightPanel
    ]
);

/// The id of the shell's first shortcut, to tell whether they are registered.
const TOGGLE_SIDEBAR: &str = "shell.toggle-sidebar";

/// The shell's own shortcuts; the kit's `init` registers them.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const LAYOUT: &str = "Layout";
    vec![
        Shortcut::new::<ToggleSidebar>(
            TOGGLE_SIDEBAR,
            "Show or hide the sidebar",
            LAYOUT,
            "secondary-shift-d",
            None,
        ),
        Shortcut::new::<ToggleRightPanel>(
            "shell.toggle-right-panel",
            "Show or hide the right panel",
            LAYOUT,
            "secondary-.",
            None,
        ),
    ]
}

/// Registers the shell's shortcuts, unless they are registered already. The kit's `init`
/// calls it.
pub(crate) fn init(cx: &mut App) {
    let registered = cx
        .try_global::<crate::shortcuts::ShortcutRegistry>()
        .is_some_and(|r| r.get(TOGGLE_SIDEBAR).is_some());
    if !registered {
        crate::shortcuts::register(cx, shortcuts());
        crate::shortcuts::apply(cx);
    }
}
