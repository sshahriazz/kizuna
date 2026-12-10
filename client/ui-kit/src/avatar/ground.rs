//! The surface a mark sits on (docs/04 §9.7): a presence mark's ring, an avatar stack's rings and
//! a count badge's ring are cut in its colour, so a mark over an avatar or a tile stays clean.
//! A mark inside a row follows the row's state layer: under the pointer the ring takes the
//! row's hovered colour, and while the mouse holds the row down its pressed colour, so a
//! hovered or pressed row keeps a clean cut too (rows join the press core's
//! [`GROUP`](crate::press::GROUP)). Every presence colour is checked on all of them
//! (`docs/design/palette_model.py`, docs/04 §2.3).
//!
//! A ground is named by its token, never held as a colour, so a theme switch redraws it.

use gpui::{Hsla, StatefulInteractiveElement, Styled};

use crate::Theme;
use crate::press::GROUP;
use crate::theme::over;

/// A surface, by its colour token.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Ground {
    /// `bg-app`: the main pane, the message list, the right panel.
    #[default]
    App,
    /// `bg-sidebar`: the channel sidebar and its DM rows.
    Sidebar,
    /// `bg-rail`: the workspace rail.
    Rail,
    /// `bg-raised`: cards, panels, the composer.
    Raised,
    /// `bg-overlay`: menus, popovers, dialogs.
    Overlay,
    /// `bg-selected`: the selected row.
    Selected,
}

impl Ground {
    pub const ALL: [Self; 6] = [
        Self::App,
        Self::Sidebar,
        Self::Rail,
        Self::Raised,
        Self::Overlay,
        Self::Selected,
    ];

    /// Its colour in `theme`.
    #[must_use]
    pub const fn color(self, theme: &Theme) -> Hsla {
        let c = &theme.colors;
        match self {
            Self::App => c.bg_app,
            Self::Sidebar => c.bg_sidebar,
            Self::Rail => c.bg_rail,
            Self::Raised => c.bg_raised,
            Self::Overlay => c.bg_overlay,
            Self::Selected => c.bg_selected,
        }
    }

    /// Its colour under a row's `bg-hover` state layer.
    #[must_use]
    pub fn hovered(self, theme: &Theme) -> Hsla {
        over(Some(self.color(theme)), theme.colors.bg_hover)
    }

    /// Its colour under a row's `bg-pressed` state layer (pressed replaces hover, §10.1).
    #[must_use]
    pub fn pressed(self, theme: &Theme) -> Hsla {
        over(Some(self.color(theme)), theme.colors.bg_pressed)
    }

    /// The token's name (`bg-app`), as the Gallery and the contrast pairs write it.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::App => "bg-app",
            Self::Sidebar => "bg-sidebar",
            Self::Rail => "bg-rail",
            Self::Raised => "bg-raised",
            Self::Overlay => "bg-overlay",
            Self::Selected => "bg-selected",
        }
    }
}

/// Fills `el` with `ground`'s colour; inside a row (`in_row`), with its hovered colour while
/// the pointer is on the row and its pressed colour while the mouse holds the row down, so the
/// cut follows the row's state layer. (`el` takes an id: GPUI keeps a group's pressed state in
/// the element's own state. A row held by Space or Enter paints its pressed layer from kit
/// state the mark can't see, so there the ring stays plain; the colour still passes on both.)
pub(crate) fn cut<E: Styled + StatefulInteractiveElement>(
    el: E,
    ground: Ground,
    in_row: bool,
    theme: &Theme,
) -> E {
    let el = el.bg(ground.color(theme));
    if in_row {
        let hovered = ground.hovered(theme);
        let pressed = ground.pressed(theme);
        el.group_hover(GROUP, move |s| s.bg(hovered))
            .group_active(GROUP, move |s| s.bg(pressed))
    } else {
        el
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn hovered_and_pressed_grounds_are_the_row_layers_over_it() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                for ground in Ground::ALL {
                    assert_eq!(
                        ground.hovered(&theme),
                        over(Some(ground.color(&theme)), theme.colors.bg_hover)
                    );
                    assert_eq!(
                        ground.pressed(&theme),
                        over(Some(ground.color(&theme)), theme.colors.bg_pressed)
                    );
                }
            }
        }
    }
}
