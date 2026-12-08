//! Window size classes (§5.1): views branch on the class, never on raw widths.

use gpui::{Pixels, Size, Window, px, size};

use crate::tokens::layout;

/// Width class of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizeClass {
    /// < 700 px: one column; sidebars and panels become overlays or sheets.
    Compact,
    /// 700–899 px: sidebar beside the main pane; right panel overlays.
    Medium,
    /// ≥ 900 px: the full layout.
    Wide,
}

impl SizeClass {
    #[must_use]
    pub fn from_width(width: f32) -> Self {
        if width < layout::BREAKPOINT_MEDIUM {
            Self::Compact
        } else if width < layout::BREAKPOINT_WIDE {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    /// The class of `window`'s current content size.
    #[must_use]
    pub fn of(window: &Window) -> Self {
        Self::from_width(f32::from(window.viewport_size().width))
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Medium => "Medium",
            Self::Wide => "Wide",
        }
    }
}

/// Below `layout-breakpoint-short`: use the tighter vertical rhythm.
#[must_use]
pub fn is_short(window: &Window) -> bool {
    f32::from(window.viewport_size().height) < layout::BREAKPOINT_SHORT
}

/// The smallest size any Kizuna window may be resized to.
#[must_use]
pub fn window_min_size() -> Size<Pixels> {
    size(px(layout::WINDOW_MIN_WIDTH), px(layout::WINDOW_MIN_HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_follow_the_documented_breakpoints() {
        assert_eq!(SizeClass::from_width(360.0), SizeClass::Compact);
        assert_eq!(SizeClass::from_width(699.9), SizeClass::Compact);
        assert_eq!(SizeClass::from_width(700.0), SizeClass::Medium);
        assert_eq!(SizeClass::from_width(899.0), SizeClass::Medium);
        assert_eq!(SizeClass::from_width(900.0), SizeClass::Wide);
        assert!(SizeClass::Compact < SizeClass::Wide);
    }
}
