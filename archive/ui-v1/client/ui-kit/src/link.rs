//! Links (§9 Links): inline text that does something: open a URL, a
//! person, the message being replied to, a thread. Underlined on hover,
//! dimmed while pressed, the focus ring on the keyboard.
//!
//! [`link`] is accent text (`accent-text`); [`text_link`] keeps the colour
//! of the text around it (an author's name, a quoted reply), so only hover
//! shows it is clickable.

use gpui::{
    Div, ElementId, IntoElement, RenderOnce, Role, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use crate::press::{Feel, Press, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};

/// A link. Build it with [`link`] or [`text_link`].
#[derive(IntoElement)]
pub struct Link {
    base: Stateful<Div>,
    press: Press,
    accent: bool,
}

pressable_element!(Link);

fn new(id: impl Into<ElementId>, label: SharedString, accent: bool) -> Link {
    Link {
        base: div().id(id).role(Role::Link).aria_label(label),
        press: Press::default(),
        accent,
    }
}

/// Accent text named `label` (add the text, or anything else, as children).
pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Link {
    new(id, label.into(), true)
}

/// Text that keeps its colour, named `label`, with the link's states.
pub fn text_link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Link {
    new(id, label.into(), false)
}

impl RenderOnce for Link {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        // Room for the inset focus ring round the text, given back by the
        // margins so the text sits where it would without it.
        let base = self
            .base
            .px(px(space::S1))
            .mx(px(-space::S1))
            .py(px(space::S0_5))
            .my(px(-space::S0_5))
            .rounded(px(radius::SM))
            .when(self.accent, |d| d.text_color(theme.colors.accent_text));
        self.press
            .wire(base, Feel::text(&theme), &theme, window, cx)
    }
}
