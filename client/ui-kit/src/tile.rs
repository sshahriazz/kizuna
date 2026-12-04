//! Tiles (§9 Rail): square or round pressables that *are* a picture.
//!
//! - [`tile`]: a 40-px rounded square holding initials or an icon (a
//!   workspace in the rail). Selected, it takes the accent fill.
//! - [`avatar_button`]: a round button around an avatar (you, in the rail).
//!   It keeps `space-1` round the avatar so the focus ring, drawn inside
//!   the button, is never under the picture.
//!
//! Hover, pressed, focus and disabled come from [`crate::press`].

use gpui::{
    Div, ElementId, IntoElement, RenderOnce, Role, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use crate::press::{Feel, Press, deeper, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// Side of a [`tile`].
pub const TILE: f32 = 40.0;

/// A tile or an avatar button. Build it with [`tile`] or [`avatar_button`].
#[derive(IntoElement)]
pub struct Tile {
    base: Stateful<Div>,
    press: Press,
    selected: Option<bool>,
    round: bool,
}

pressable_element!(Tile);

/// A 40-px tile with role `role` (`ListBoxOption`, `Button`) named `label`;
/// add its initials or icon as a child.
pub fn tile(id: impl Into<ElementId>, role: Role, label: impl Into<SharedString>) -> Tile {
    Tile {
        base: div().id(id).role(role).aria_label(label.into()),
        press: Press::default(),
        selected: None,
        round: false,
    }
}

/// A round button named `label` around an avatar (add it as the child,
/// `decorative`, since the button carries the name).
pub fn avatar_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Tile {
    Tile {
        base: div().id(id).role(Role::Button).aria_label(label.into()),
        press: Press::default(),
        selected: None,
        round: true,
    }
}

impl Tile {
    /// The open or chosen tile (`aria-selected`, accent fill).
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
}

impl RenderOnce for Tile {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let Self {
            base,
            press,
            selected,
            round,
        } = self;
        if round {
            let base = base
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .p(px(space::S1))
                .rounded_full();
            return press.wire(base, Feel::layer(&theme), &theme, window, cx);
        }
        let on = selected == Some(true);
        let fill = if on { c.accent_solid } else { c.bg_hover };
        let base = base
            .when_some(selected, |d, s| d.aria_selected(s))
            .relative()
            .size(px(TILE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(radius::LG))
            .bg(fill)
            .type_style(&typography::BODY_STRONG)
            .text_color(if on { c.text_on_accent } else { c.text_primary });
        // At rest a tile already shows the hover layer, so hover and press
        // each go one step denser.
        let feel = if on {
            Feel::on(fill, &theme)
        } else {
            let hover = deeper(fill, &theme);
            Feel {
                hover,
                pressed: deeper(hover, &theme),
                ..Feel::on(fill, &theme)
            }
        };
        press.wire(base, feel, &theme, window, cx)
    }
}
