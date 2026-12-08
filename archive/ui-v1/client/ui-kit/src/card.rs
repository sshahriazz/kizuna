//! Cards (§9 Cards): a raised, outlined block that is one thing (a forum
//! post, a pinned message, a search result, a link preview, an option to
//! choose). [`card`] is clickable; [`panel`] is the same block when it is
//! only a container (a settings section, a table).
//!
//! States: hover brings the border up to `border-strong` and lays the hover
//! layer over the fill; pressed goes one step deeper; **checked** (a card
//! that is a radio option) is accent-outlined on `accent-subtle`.

use gpui::{Div, ElementId, IntoElement, RenderOnce, Role, Stateful, Window, div, prelude::*, px};

use crate::FocusGlow as _;
use crate::press::{Feel, Press, deeper, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::TypographyExt;

/// A clickable card. Build it with [`card`].
#[derive(IntoElement)]
pub struct Card {
    base: Stateful<Div>,
    press: Press,
    checked: Option<bool>,
}

pressable_element!(Card);

/// A clickable card with role `role` (`ListItem`, `Link`, `RadioButton`…),
/// named `label` for screen readers.
/// A flex column with `space-3` padding and `space-2` between children;
/// the layout is set here, so a caller's `flex_row()` or `items_center()`
/// wins.
pub fn card(id: impl Into<ElementId>, role: Role, label: impl Into<gpui::SharedString>) -> Card {
    Card {
        base: layout(div().id(id).role(role).aria_label(label.into())),
        press: Press::default(),
        checked: None,
    }
}

impl Card {
    /// A card that is a radio option: accent-outlined while chosen.
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let on = self.checked == Some(true);
        let (fill, border) = if on {
            (c.accent_subtle, c.accent_solid)
        } else {
            (c.bg_raised, c.border_subtle)
        };
        let base = paint(self.base, fill, border).when_some(self.checked, |d, checked| {
            d.aria_toggled(if checked {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
        });
        let feel = Feel {
            hover: fill.blend(c.bg_hover),
            pressed: deeper(fill.blend(c.bg_hover), &theme),
            hover_border: Some(if on { c.accent_solid } else { c.border_strong }),
            glow_on: fill,
            text: false,
        };
        self.press.wire(base, feel, &theme, window, cx)
    }
}

/// The card look on any element: fill, border, radius, padding, column.
fn surface<E: Styled + ParentElement>(e: E, fill: gpui::Hsla, border: gpui::Hsla) -> E {
    paint(layout(e), fill, border)
}

/// A card's layout: a column, `space-3` in, `space-2` between children.
fn layout<E: Styled>(e: E) -> E {
    e.flex().flex_col().gap(px(space::S2)).p(px(space::S3))
}

/// A card's paint: fill, border, radius.
fn paint<E: Styled>(e: E, fill: gpui::Hsla, border: gpui::Hsla) -> E {
    e.rounded(px(radius::LG))
        .border_1()
        .border_color(border)
        .bg(fill)
}

/// A card that only contains (a section, a table, a list): the same block,
/// not clickable. Add a role and a name when it is a landmark or a list.
pub fn panel(theme: &Theme) -> Div {
    surface(div(), theme.colors.bg_raised, theme.colors.border_subtle)
}

/// A [`panel`] that warns: outlined in `tone` over its tint ("Stop every
/// agent" in danger). Neutral is the plain panel.
pub fn toned_panel(tone: crate::badge::Tone, theme: &Theme) -> Div {
    match tone {
        crate::badge::Tone::Neutral => panel(theme),
        t => surface(
            div(),
            theme.colors.bg_raised.blend(t.tint(theme)),
            t.solid(theme),
        ),
    }
}

/// A [`panel`] that holds [`panel_row`]s edge to edge (no padding of its
/// own): a table, a list of settings.
pub fn table(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.colors.border_subtle)
        .bg(theme.colors.bg_raised)
        .overflow_hidden()
}

/// One row of a [`table`], at least 48 px tall, ruled off from the row
/// above (`first`: no rule).
pub fn panel_row(first: bool, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::S3))
        .px(px(space::S4))
        .py(px(space::S2))
        .min_h(px(48.0))
        .when(!first, |d| {
            d.border_t_1().border_color(theme.colors.border_subtle)
        })
}

/// A recessed box (`bg-sunken`): a preview, a read-only value, a closed
/// composer's notice.
pub fn well(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S2))
        .p(px(space::S3))
        .rounded(px(radius::MD))
        .bg(theme.colors.bg_sunken)
}

/// The frame of a focusable list (`List` named `label`): outlined, with a
/// little room around its rows. Track the list's focus on it.
pub fn list_box(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .p(px(space::S1))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.colors.border_subtle)
        // When the list itself holds focus (its rows are its active
        // descendants), the ring goes round the list.
        .focus_glow_on(theme, theme.colors.bg_app)
}

/// A surface that floats over the window (a notification, the sign-in
/// card, a panel over the content): `bg-overlay`, the overlay shadow.
pub fn floating(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(radius::XL))
        .border_1()
        .border_color(theme.colors.border_strong)
        .bg(theme.colors.bg_overlay)
        .shadow(theme.shadow(crate::Elevation::Overlay))
}

/// What follows the pointer while something is dragged.
pub fn drag_ghost(label: impl Into<gpui::SharedString>, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .px(px(space::S3))
        .py(px(space::S1_5))
        .rounded(px(radius::MD))
        .bg(c.bg_overlay)
        .border_1()
        .border_color(c.accent_solid)
        .shadow(theme.shadow(crate::Elevation::Drag))
        .type_style(&crate::typography::BODY_STRONG)
        .text_color(c.text_primary)
        .child(label.into())
}
