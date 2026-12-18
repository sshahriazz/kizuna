//! Cards and the surfaces beside them (docs/04 §9.8 "Card, panel and well").
//!
//! A **card** is one thing you can open or act on: a forum post, a pinned message, a thread in
//! the threads inbox, an integration, an approval. `bg-raised`, `border-edge`, `radius-md`,
//! `shadow-1` (level 1), padded `space-3` with its parts `space-3` apart. A **choice card** is
//! a radio option drawn as a card (first run's "Create" or "Join", a channel's kind): chosen,
//! it takes `accent-subtle` with an `accent-solid` edge.
//!
//! A card you can press goes through the press core (docs/04 §10.3, *Cards*): hover lifts it to
//! `shadow-2` with a `border-strong` edge; pressed lays `bg-pressed` over it and drops it back
//! to `shadow-1`; keyboard focus draws `ring-focus` inside; disabled greys its content and
//! leaves its shadow. A card with no action (one holding its own buttons, as the invite card
//! does) is a plain level-1 block, a group named after it.
//!
//! Its optional header is a `heading` title, a line in `small` `text-muted`, and a
//! `line-divider` rule in `border-subtle` under them. A pressable card's title is part of its
//! name, so only a card with no action makes it a heading.
//!
//! Panels and wells are in [`surface`]; the toned panel (a callout) is K19's.

mod preview;
mod surface;

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};

pub(crate) use surface::raised;
pub use surface::{Surface, SurfaceKind, panel, well};

use crate::press::{Layers, Paint, Press, Shadow};
use crate::theme::Elevation;
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A card. Build it with [`card`]; its children are its parts, `space-3` apart.
#[derive(IntoElement)]
pub struct Card {
    id: ElementId,
    label: SharedString,
    header: Option<SharedString>,
    header_detail: Option<SharedString>,
    level: usize,
    choice: Option<bool>,
    pressable: bool,
    press: Press,
    children: Vec<AnyElement>,
}

/// A card named `label` for screen readers (its title, or what it is: "Integration: GitHub"),
/// with element `id`. It takes an action with [`Card::on_click`] and a Tab stop with
/// [`Card::focusable`]; without either it is a plain block.
#[must_use]
pub fn card(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Card {
    Card {
        id: id.into(),
        label: label.into(),
        header: None,
        header_detail: None,
        level: 3,
        choice: None,
        pressable: false,
        press: Press::default(),
        children: Vec::new(),
    }
}

impl Card {
    /// A Tab stop through `focus`, showing the ring while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.pressable = true;
        self
    }

    /// A header: `title` in `heading`, over a rule.
    #[must_use]
    pub fn header(mut self, title: impl Into<SharedString>) -> Self {
        self.header = Some(title.into());
        self
    }

    /// A line under the header's title, in `small` `text-muted`.
    #[must_use]
    pub fn header_detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.header_detail = Some(detail.into());
        self
    }

    /// The header title's heading level in a card with no action (3 by default).
    #[must_use]
    pub const fn level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }

    /// A choice card: a radio option, `chosen` or not. Its group (K13) holds the roving focus.
    #[must_use]
    pub fn choice(mut self, chosen: bool) -> Self {
        self.choice = Some(chosen);
        self.press = self.press.toggle_state(ToggleState::from(chosen));
        self
    }
}

impl Disableable for Card {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Card {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self.pressable = true;
        self
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// A card's layers (docs/04 §9.8, §10.3): level 1 at rest, chosen in `accent-subtle` with an
/// `accent-solid` edge; hover lifts to level 2 with a `border-strong` edge (a chosen card keeps
/// its edge); pressed lays `bg-pressed` over it at level 1; disabled greys the content and the
/// edge and keeps the shadow.
fn layers(theme: &Theme, chosen: bool) -> Layers {
    let c = &theme.colors;
    let sheet = Shadow::Elevation(Elevation::Sheet);
    let edge = theme.edge(Elevation::Sheet).unwrap_or(c.border_edge);
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(edge)
            .content(c.text_primary)
            .shadow(sheet),
        value: if chosen {
            Paint::CLEAR.fill(c.accent_subtle).edge(c.accent_solid)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR
            .edge(if chosen {
                c.accent_solid
            } else {
                c.border_strong
            })
            .shadow(Shadow::Elevation(Elevation::Lifted)),
        pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(sheet),
        disabled: Paint::CLEAR.edge(c.border_subtle).content(c.text_disabled),
    }
}

impl Card {
    /// The header: the title (a heading in a card with no action), its line, the rule. Their
    /// colours are left to the card while disabled, so they grey with it.
    fn header_element(&mut self, theme: &Theme, disabled: bool) -> Option<AnyElement> {
        let title = self.header.take()?;
        let c = &theme.colors;
        let title_el = div()
            .type_style(&theme.text.heading)
            .when(!disabled, |el| el.text_color(c.text_primary))
            .child(title.clone());
        let title_el = if self.pressable {
            title_el.into_any_element()
        } else {
            title_el
                .id("heading")
                .role(Role::Heading)
                .aria_level(self.level)
                .aria_label(title)
                .into_any_element()
        };
        let detail = self.header_detail.take().map(|detail| {
            div()
                .id("header-detail")
                .role(Role::Label)
                .aria_label(detail.clone())
                .type_style(&theme.text.small)
                .when(!disabled, |el| el.text_color(c.text_muted))
                .child(detail)
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s0_5)
                .pb(theme.space.s3)
                .border_b(theme.line.divider)
                .border_color(c.border_subtle)
                .child(title_el)
                .children(detail)
                .into_any_element(),
        )
    }
}

impl RenderOnce for Card {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let disabled = self.press.is_disabled();
        let header = self.header_element(&theme, disabled && self.pressable);
        let el = div()
            .id(self.id)
            .flex()
            .flex_col()
            .min_w_0()
            .gap(theme.space.s3)
            .p(theme.space.s3)
            .rounded(theme.radius.md)
            .border(theme.line.edge)
            .children(header)
            .children(self.children);
        if !self.pressable {
            return surface::raised(el, Elevation::Sheet, &theme)
                .text_color(theme.colors.text_primary)
                .role(Role::Group)
                .aria_label(self.label)
                .into_any_element();
        }
        let chosen = self.choice == Some(true);
        let role = if self.choice.is_some() {
            Role::RadioButton
        } else {
            Role::Button
        };
        let el = el.role(role).aria_label(self.label);
        self.press
            .wire(el, &layers(&theme, chosen), window, cx)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn a_card_lifts_on_hover_and_drops_back_when_pressed() {
        for variant in Variant::ALL {
            let theme = Theme::new(Identity::Matsuri, variant, Density::Comfortable, 1.0);
            let c = &theme.colors;
            let looks = layers(&theme, false).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.bg_raised));
            assert_eq!(looks.rest.edge, theme.edge(Elevation::Sheet));
            assert_eq!(looks.rest.shadow, Shadow::Elevation(Elevation::Sheet));
            let hover = looks.hover.expect("hover");
            assert_eq!(
                hover.fill,
                Some(c.bg_raised),
                "hover lays no layer on a card"
            );
            assert_eq!(hover.edge, Some(c.border_strong));
            assert_eq!(hover.shadow, Shadow::Elevation(Elevation::Lifted));
            let pressed = looks.pressed.expect("pressed");
            assert_ne!(
                pressed.fill,
                Some(c.bg_raised),
                "pressed lays bg-pressed over it"
            );
            assert_eq!(pressed.shadow, Shadow::Elevation(Elevation::Sheet));
            assert_eq!(pressed.edge, Some(c.border_strong));
        }
    }

    #[test]
    fn a_chosen_card_keeps_its_accent_edge_and_disabled_keeps_the_shadow() {
        let theme = Theme::new(Identity::Washi, Variant::Light, Density::Compact, 1.0);
        let c = &theme.colors;
        let chosen = layers(&theme, true).resolve(Status::Ready, &theme);
        assert_eq!(chosen.rest.fill, Some(c.accent_subtle));
        assert_eq!(chosen.rest.edge, Some(c.accent_solid));
        assert_eq!(chosen.hover.and_then(|l| l.edge), Some(c.accent_solid));
        let disabled = layers(&theme, false).resolve(Status::Disabled, &theme);
        assert_eq!(disabled.rest.content, Some(c.text_disabled));
        assert_eq!(disabled.rest.shadow, Shadow::Elevation(Elevation::Sheet));
        assert!(disabled.hover.is_none() && disabled.focus.is_none());
    }
}
