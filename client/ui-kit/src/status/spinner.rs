//! The spinner (docs/04 §9.8 *Spinner*, §8.6 `loader`): for a wait whose length is unknown.
//! `size-icon-md` in a row, a field or the status bar, with its label beside it; `size-icon-xl`
//! when it stands alone, its label under it in `small` `text-muted`. Its colour is the text
//! colour where it sits (`text-muted` alone). It turns on the GPU (§7.3 row 63) and holds
//! still, with its label, under reduce motion. It shows only after `delay-pending`, so a quick
//! wait never flashes it, and it is never full-screen.
//!
//! Screen readers hear a progress indicator named by its label ("Searching…"), read out
//! politely once it shows (§11.3). A button's own spinner is the button's (`button`).

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::pending;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::press::{Politeness, live};
use crate::{ActiveTheme as _, TypographyExt as _};

/// A spinner. Build it with [`spinner`].
#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    label: SharedString,
    alone: bool,
    color: IconColor,
    at_once: bool,
    narrow: bool,
}

/// A spinner labelled `label` (what is happening: "Searching…", "Loading members…"), with
/// element `id`: at `size-icon-md` with its label beside it, in `text-muted`.
#[must_use]
pub fn spinner(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Spinner {
    Spinner {
        id: id.into(),
        label: label.into(),
        alone: false,
        color: IconColor::Muted,
        at_once: false,
        narrow: false,
    }
}

impl Spinner {
    /// It stands alone (a panel loading): `size-icon-xl`, its label under it, `text-muted`.
    #[must_use]
    pub const fn alone(mut self, alone: bool) -> Self {
        self.alone = alone;
        self
    }

    /// The text colour where it sits, beside its label (`text-muted` by default; alone it is
    /// always `text-muted`).
    #[must_use]
    pub const fn color(mut self, color: IconColor) -> Self {
        self.color = color;
        self
    }

    /// Somewhere too narrow for its words (the workspace rail): the glyph alone at
    /// `size-icon-md`, its label heard (its name), not shown.
    #[must_use]
    pub const fn narrow(mut self, narrow: bool) -> Self {
        self.narrow = narrow;
        self
    }

    /// Shows it at once, without waiting for `delay-pending`: for a caller that has already
    /// waited, and the Gallery.
    #[must_use]
    pub const fn at_once(mut self, at_once: bool) -> Self {
        self.at_once = at_once;
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let due = self.at_once || pending::due(&self.id, window, cx);
        let selector = self.id.to_string();
        let holder = div().id(self.id).debug_selector(move || selector);
        if !due {
            return holder;
        }
        let theme = Arc::clone(cx.theme());
        let (size, color) = if self.narrow {
            (IconSize::Md, IconColor::Muted)
        } else if self.alone {
            (IconSize::Xl, IconColor::Muted)
        } else {
            (IconSize::Md, self.color)
        };
        let glyph = icon(Icon::Loader)
            .icon_size(size)
            .color(color)
            .waiting(true);
        let el = holder
            .role(Role::ProgressIndicator)
            .aria_label(self.label.clone())
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .when(self.alone, |el| el.flex_col())
            .type_style(&theme.text.small)
            .text_color(color.of(&theme))
            .child(glyph)
            .when(!self.narrow, |el| el.child(self.label));
        live(el, Politeness::Polite)
    }
}
