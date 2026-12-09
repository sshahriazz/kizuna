//! Window size classes (docs/04 §5): views branch on the class, never on raw widths. Layout
//! adapts by size class, never by scaling; size class and density are separate.

use gpui::{App, Pixels, Size, Window, size};

use crate::theme::ActiveTheme as _;
use crate::tokens::Layout;

/// The width class of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizeClass {
    /// Below `layout-breakpoint-medium`: one column; sidebars and panels become overlays or
    /// sheets.
    Compact,
    /// The sidebar beside the main pane; the right panel overlays.
    Medium,
    /// From `layout-breakpoint-wide`: the full layout.
    Wide,
}

impl SizeClass {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Medium, Self::Wide];

    #[must_use]
    pub fn from_width(width: Pixels, layout: &Layout) -> Self {
        if width < layout.breakpoint_medium {
            Self::Compact
        } else if width < layout.breakpoint_wide {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    /// The token id (`compact`, `medium`, `wide`).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }
}

/// A window's class on both axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowClass {
    pub width: SizeClass,
    /// Below `layout-breakpoint-short`: the compact header, a lower composer cap, one-line
    /// banners.
    pub short: bool,
}

impl WindowClass {
    #[must_use]
    pub fn from_size(viewport: Size<Pixels>, layout: &Layout) -> Self {
        Self {
            width: SizeClass::from_width(viewport.width, layout),
            short: viewport.height < layout.breakpoint_short,
        }
    }

    /// The class of `window`'s content size now.
    #[must_use]
    pub fn of(window: &Window, cx: &App) -> Self {
        Self::from_size(window.viewport_size(), &cx.theme().layout)
    }
}

/// The smallest size any Kizuna window may be resized to.
#[must_use]
pub fn window_min_size(layout: &Layout) -> Size<Pixels> {
    size(layout.window_min_width, layout.window_min_height)
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;
    use crate::tokens::{Density, Identity};

    #[test]
    fn classes_follow_the_breakpoints() {
        for identity in Identity::ALL {
            for density in Density::ALL {
                let layout = Layout::new(&identity.tokens().density[density.index()]);
                let class = |w: f32| SizeClass::from_width(px(w), &layout);
                assert_eq!(class(360.0), SizeClass::Compact);
                assert_eq!(class(699.9), SizeClass::Compact);
                assert_eq!(class(700.0), SizeClass::Medium);
                assert_eq!(class(899.0), SizeClass::Medium);
                assert_eq!(class(900.0), SizeClass::Wide);
                let short = |h: f32| WindowClass::from_size(size(px(800.0), px(h)), &layout).short;
                assert!(short(559.0));
                assert!(!short(560.0));
                assert_eq!(window_min_size(&layout), size(px(360.0), px(480.0)));
            }
        }
    }
}
