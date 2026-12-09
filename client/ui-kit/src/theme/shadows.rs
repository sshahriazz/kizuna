//! Elevation (docs/04 §4.1): shadow lists built once per theme, and each level's edge.

use gpui::{BoxShadow, Hsla, point, px};

use crate::tokens::{ColorSet, ShadowLayer, ShadowSet, Variant};

use super::color::hsla;

/// The five levels of depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Elevation {
    /// Panes, rows, messages, inputs.
    Page,
    /// Cards, files, link previews.
    Sheet,
    /// The composer, a hovered card, the pill, the floating toolbar.
    Lifted,
    /// Menus, popovers, tooltips, toasts, panes over the main pane.
    Overlay,
    /// Dialogs, sheets, the quick switcher, a dragged item.
    Modal,
}

impl Elevation {
    pub const ALL: [Self; 5] = [
        Self::Page,
        Self::Sheet,
        Self::Lifted,
        Self::Overlay,
        Self::Modal,
    ];

    /// The level's number (0–4).
    #[must_use]
    pub const fn level(self) -> usize {
        self as usize
    }
}

/// Every shadow token of one theme as GPUI shadows, built once.
pub(crate) fn build(
    shadows: &ShadowSet<[&'static [ShadowLayer]; 4]>,
    variant: Variant,
) -> ShadowSet<Vec<BoxShadow>> {
    shadows.map(|layers| {
        layers[variant.index()]
            .iter()
            .map(|l| BoxShadow {
                color: hsla(l.rgba),
                offset: point(px(l.x), px(l.y)),
                blur_radius: px(l.blur),
                spread_radius: px(l.spread),
                inset: l.inset,
            })
            .collect()
    })
}

impl<T> ShadowSet<T> {
    /// The shadow of an elevation level.
    #[must_use]
    pub const fn level(&self, elevation: Elevation) -> &T {
        match elevation {
            Elevation::Page => &self.level_0,
            Elevation::Sheet => &self.level_1,
            Elevation::Lifted => &self.level_2,
            Elevation::Overlay => &self.level_3,
            Elevation::Modal => &self.level_4,
        }
    }
}

/// The edge colour of a level's surfaces: none on the page, `border-edge`, or `border-strong`
/// in high contrast (`shared.elevation.levels`).
pub(crate) fn edges(colors: &ColorSet<Hsla>, variant: Variant) -> [Option<Hsla>; 5] {
    let edge = if variant.is_high_contrast() {
        colors.border_strong
    } else {
        colors.border_edge
    };
    [None, Some(edge), Some(edge), Some(edge), Some(edge)]
}
