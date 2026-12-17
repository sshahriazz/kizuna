//! The section header (docs/04 §9.4 "Section header"): a collapsible category of the sidebar.
//!
//! A `size-row-section` row with `space-section` above it and `space-0-5` below: `chevron` at
//! `size-icon-xs` (turned by `icon-turn` while collapsed), `space-1`, then the label in
//! `caption` at its category weight, `text-muted`; under the pointer the label and chevron turn
//! `text-secondary`. Its hit area is the minimum target tall, centred on the row, so it reaches
//! into the space above and below. An optional `plus` at the end ("Create a channel in
//! Product") shows on hover and focus.
//!
//! It is a button with an expanded state (or a tree item, with a level, inside the sidebar's
//! tree). The caller keeps whether it is collapsed (saved and synced) and flips it on press;
//! with a chevron [`IconMoment`] the caller also calls its `set_collapsed`, so the turn plays
//! (§7.3 row 45, §8.6), in that leaf view only.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::RowRole;
use crate::button::{IconButton, IconButtonSize};
use crate::icon::{Icon, IconColor, IconMoment, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{truncated, truncated_in};
use crate::press::{GROUP, Held, Layers, Looks, Paint, Press, follow, picture};
use crate::traits::{Clickable, Disableable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A section header. Build it with [`section_header`].
#[derive(IntoElement)]
pub struct SectionHeader {
    id: ElementId,
    label: SharedString,
    collapsed: bool,
    chevron: Option<Entity<IconMoment>>,
    add: Option<IconButton>,
    role: RowRole,
    level: Option<usize>,
    reason: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
    held: Option<Held>,
}

/// A section header labelled `label`, with element `id`, expanded.
#[must_use]
pub fn section_header(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SectionHeader {
    SectionHeader {
        id: id.into(),
        label: label.into(),
        collapsed: false,
        chevron: None,
        add: None,
        role: RowRole::Button,
        level: None,
        reason: None,
        focus: None,
        press: Press::default(),
        held: None,
    }
}

impl SectionHeader {
    /// Collapsed: the chevron turned, heard as collapsed.
    #[must_use]
    pub const fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Its chevron in `moment`'s view (made with `Icon::Chevron` at `size-icon-xs`), so the turn
    /// plays when the caller calls `set_collapsed`. Without one the chevron is drawn still.
    #[must_use]
    pub fn chevron(mut self, moment: Entity<IconMoment>) -> Self {
        self.chevron = Some(moment);
        self
    }

    /// An add button at the end (`plus`, named for what it adds: "Create a channel in
    /// Product"), shown while the header is hovered or has focus. Pointer only: the keyboard
    /// reaches the same through the header's menu.
    #[must_use]
    pub fn add_button(mut self, button: IconButton) -> Self {
        self.add = Some(button.box_size(IconButtonSize::Row));
        self
    }

    /// A tree item at `level` (the sidebar's tree), instead of a button.
    #[must_use]
    pub const fn tree_item(mut self, level: usize) -> Self {
        self.role = RowRole::TreeItem;
        self.level = Some(level);
        self
    }

    /// Takes keyboard focus through `focus` (a Tab stop, or a roving list's handle).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// Why it is disabled (a section whose server part isn't built: "Direct messages are
    /// coming soon."): while disabled, screen readers hear it as its description (§10.3). The
    /// caller shows the words where the section's rows would be.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// Its label.
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }
}

/// A header's layers: `text-muted`, `text-secondary` under the pointer and pressed; no fill.
fn layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR.content(c.text_muted),
        hover: Paint::CLEAR.content(c.text_secondary),
        pressed: Paint::CLEAR.content(c.text_secondary),
        disabled: Paint::CLEAR.content(c.text_disabled),
        ..Layers::default()
    }
}

/// Its chevron's colour tokens at rest and under the pointer (its layers' content).
fn ink(disabled: bool, held: Option<Held>) -> (IconColor, Option<IconColor>) {
    match held {
        _ if disabled => (IconColor::Disabled, None),
        Some(Held::Hover | Held::Pressed) => (IconColor::Secondary, None),
        Some(Held::Focus) => (IconColor::Muted, None),
        None => (IconColor::Muted, Some(IconColor::Secondary)),
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (s, size) = (&theme.space, &theme.size);
        let layers = layers(&theme);
        let disabled = self.press.is_disabled();
        // The hit area is the minimum target tall, centred on the row: it reaches into the
        // space above and below without moving anything.
        let reach = (size.min_target - size.row_section).max(gpui::Pixels::ZERO) / 2.0;
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .min_h(size.row_section + reach * 2.0)
            .my(-reach)
            .px(s.row_x)
            .gap(s.s1)
            .rounded(theme.radius.row)
            .type_style(&theme.text.caption_category);
        let (el, looks) = match self.held {
            Some(held) => {
                let (el, look) = picture(el, &self.label, &layers, held, disabled, &theme);
                let looks = Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, looks)
            }
            None => {
                let el = el
                    .role(self.role.role())
                    .aria_label(self.label.clone())
                    .aria_expanded(!self.collapsed)
                    .when_some(self.level, |d, level| d.aria_level(level))
                    .when_some(self.reason.clone().filter(|_| disabled), |d, reason| {
                        d.aria_description(reason)
                    });
                (el, layers.resolve(self.press.status(window, cx), &theme))
            }
        };
        let (rest, hover) = ink(disabled, self.held);
        let chevron = match &self.chevron {
            Some(moment) => {
                moment.update(cx, |m, cx| {
                    m.set_color(rest, cx);
                    m.set_hover(hover, cx);
                });
                moment.clone().into_any_element()
            }
            None => {
                let pose = if self.collapsed {
                    Pose {
                        degrees: theme.motion.icon.turn,
                        ..Pose::REST
                    }
                } else {
                    Pose::REST
                };
                let inherited = rest.of(&theme);
                let size = IconSize::Xs.of(&theme);
                let svg = glyph(Icon::Chevron, false, size, inherited, pose, &theme);
                follow(svg, &looks, inherited).into_any_element()
            }
        };
        let focused = self
            .focus
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx));
        let add = self
            .add
            .filter(|_| self.held.is_none() && !disabled)
            .map(|button| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .when(!focused, |d| {
                        d.invisible().group_hover(GROUP, |s| s.visible())
                    })
                    // A press on the button never toggles the header.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button)
            });
        // Cut short, its full text in a tooltip (on hover, and with keyboard focus).
        let label_id = ElementId::NamedChild(Arc::new(self.id.clone()), "label".into());
        let label = div()
            .id(label_id.clone())
            .flex_1()
            .min_w_0()
            .truncate()
            .child(self.label.clone());
        let label = match &self.focus {
            _ if self.held.is_some() => label,
            Some(focus) => truncated_in(label, &label_id, self.label.clone(), focus, window, cx),
            None => truncated(label, &label_id, self.label.clone(), window, cx),
        };
        let el = el.child(chevron).child(label).children(add);
        let row = div().pt(s.section).pb(s.s0_5).w_full().min_w_0();
        if self.held.is_some() {
            return row.child(el);
        }
        row.child(
            self.press
                .focusable_when_disabled(self.role.in_composite())
                .wire(el, &layers, window, cx),
        )
    }
}

impl Disableable for SectionHeader {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for SectionHeader {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn the_chevrons_colours_are_the_headers_content_and_it_never_fills() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                let looks = layers(&theme).resolve(Status::Ready, &theme);
                let (rest, hover) = ink(false, None);
                assert_eq!(looks.rest.content, Some(rest.of(&theme)));
                let over = looks.hover.and_then(|l| l.content);
                assert_eq!(over, hover.map(|h| h.of(&theme)));
                assert_eq!(looks.rest.fill, None);
                assert_eq!(looks.hover.and_then(|l| l.fill), None);
                assert_eq!(looks.pressed.and_then(|l| l.fill), None);
            }
        }
    }

    #[test]
    fn the_hit_area_is_a_whole_target_on_every_density() {
        for density in Density::ALL {
            let theme = Theme::new(Identity::Matsuri, Variant::Light, density, 1.0);
            let s = &theme.size;
            let reach = (s.min_target - s.row_section).max(gpui::Pixels::ZERO) / 2.0;
            assert!(s.row_section + reach * 2.0 >= s.min_target, "{density:?}");
        }
    }
}
