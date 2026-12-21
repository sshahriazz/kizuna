//! How wide a settings screen's side navigation is (docs/04 §9.4 *Side navigation (settings)*,
//! §5.1): Settings and Workspace settings put it where the sidebar is, beside the page, at
//! every window size, so it narrows as the window does and the page keeps its room.
//!
//! - **Wide windows:** `layout-sidebar`.
//! - **Medium windows:** `layout-sidebar-min`.
//! - **Compact windows:** only its icons, `layout-rail` wide: each row is drawn
//!   [`crate::list_item::ListItem::icon_only`] (its icon centred, its name in a tooltip to its
//!   right, heard by screen readers as before); the group labels, the title and Back's key cap
//!   go.

use gpui::{App, Pixels, Window};

use crate::ActiveTheme as _;
use crate::responsive::{SizeClass, WindowClass};

/// The side navigation's width now, and whether it shows its icons alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideNav {
    pub width: Pixels,
    /// A compact window: icons only (names in tooltips), no group labels, title or key cap.
    pub icons_only: bool,
}

/// The side navigation in `window` as it is now.
#[must_use]
pub fn side_nav(window: &Window, cx: &App) -> SideNav {
    let layout = &cx.theme().layout;
    match WindowClass::of(window, cx).width {
        SizeClass::Wide => SideNav {
            width: layout.sidebar,
            icons_only: false,
        },
        SizeClass::Medium => SideNav {
            width: layout.sidebar_min,
            icons_only: false,
        },
        SizeClass::Compact => SideNav {
            width: layout.rail,
            icons_only: true,
        },
    }
}
