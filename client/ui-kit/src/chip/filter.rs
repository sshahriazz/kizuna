//! The filter chip and the removable chip (docs/04 §9.7 "Chips").

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::OnToggle;
use super::style::{self, Kind};
use crate::avatar::{AvatarSize, Person, avatar};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Looks, Press, follow, picture};
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A filter chip or a removable chip. Build it with [`filter_chip`] or [`removable_chip`].
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    icon: Option<Icon>,
    face: Option<Person>,
    emoji: Option<SharedString>,
    press: Press,
    on_toggle: Option<OnToggle>,
    /// Why it is disabled (a server part not built yet).
    reason: Option<SharedString>,
    held: Option<Held>,
}

fn chip(id: ElementId, label: SharedString, kind: Kind) -> Chip {
    Chip {
        id,
        label,
        kind,
        icon: None,
        face: None,
        emoji: None,
        press: Press::default(),
        on_toggle: None,
        reason: None,
        held: None,
    }
}

/// A filter chip saying `label` ("Has file", "From Mei"), with element `id`: a toggle button.
/// Give it its value with [`Toggleable::toggle_state`] and what a press does with
/// [`Chip::on_toggle`].
#[must_use]
pub fn filter_chip(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Chip {
    // A toggle from the start: heard as not pressed until it's on.
    chip(id.into(), label.into(), Kind::Filter).toggle_state(ToggleState::Off)
}

/// A chosen person or role (`label`) as a chip that removes it when pressed, with element `id`;
/// heard as "Remove Mei Chen". Give the person's face with [`Chip::face`] and the removal
/// with [`Clickable::on_click`].
#[must_use]
pub fn removable_chip(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Chip {
    chip(id.into(), label.into(), Kind::Removable)
}

impl Chip {
    /// An icon (`filter`, `paperclip`, `calendar`, `at`, `reply`, `add-reaction`) at
    /// `size-icon-sm`, `space-1-5` before the text. On a filter chip that is on, the check takes
    /// its place (one leading glyph, so the chip keeps its width when it toggles).
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// `who`'s face at `size-avatar-20` first (a chosen person), decorative: the label names
    /// them.
    #[must_use]
    pub fn face(mut self, who: &Person) -> Self {
        self.face = Some(who.clone());
        self
    }

    /// A forum tag's emoji first in the text, `space-1` before the name, drawn as text.
    #[must_use]
    pub fn emoji(mut self, emoji: impl Into<SharedString>) -> Self {
        self.emoji = Some(emoji.into());
        self
    }

    /// A Tab stop through `focus`, ringed inside while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    /// What pressing a filter chip does: called with its next value.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(ToggleState, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// The words it shows: the emoji, then the label.
    fn text(&self) -> SharedString {
        match &self.emoji {
            Some(emoji) => format!("{emoji} {}", self.label).into(),
            None => self.label.clone(),
        }
    }

    /// Its accessible name: the words, or "Remove …" for a removable chip.
    fn name(&self) -> SharedString {
        match self.kind {
            Kind::Filter => self.text(),
            Kind::Removable => format!("Remove {}", self.label).into(),
        }
    }
}

impl Chip {
    /// Why it is disabled ("Finding the messages that mention you is coming soon."), when a
    /// missing server part is the reason (docs/04 §10.3): while disabled, its tooltip says it
    /// and screen readers hear it as its description.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

impl Disableable for Chip {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Chip {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Toggleable for Chip {
    /// A filter chip's value (a removable chip has none).
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        if self.kind == Kind::Filter {
            self.press = self.press.toggle_state(state);
        }
        self
    }
}

/// An icon at `size`, following the chip's content colour through its states.
fn icon(icon: Icon, size: IconSize, looks: &Looks, inherited: Hsla, theme: &Theme) -> AnyElement {
    let svg = glyph(icon, false, size.of(theme), inherited, Pose::REST, theme);
    follow(svg, looks, inherited).into_any_element()
}

/// The one glyph before the text, at its size: `check` at `size-icon-xs` when the chip is on,
/// else its icon at `size-icon-sm`, if it has one.
const fn lead(on: bool, chosen: Option<Icon>) -> Option<(Icon, IconSize)> {
    match (on, chosen) {
        (true, _) => Some((Icon::Check, IconSize::Xs)),
        (false, Some(chosen)) => Some((chosen, IconSize::Sm)),
        (false, None) => None,
    }
}

/// [`lead`]'s glyph, following the chip's content colour. On a chip with an icon the check sits
/// in the icon's `size-icon-sm` box, so the chip's width holds and nothing shifts when it
/// toggles.
fn leading(
    on: bool,
    chosen: Option<Icon>,
    looks: &Looks,
    inherited: Hsla,
    theme: &Theme,
) -> Option<AnyElement> {
    let (mark, size) = lead(on, chosen)?;
    let el = icon(mark, size, looks, inherited, theme);
    if on && chosen.is_some() {
        let side = IconSize::Sm.of(theme);
        let slot = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side);
        Some(slot.child(el).into_any_element())
    } else {
        Some(el)
    }
}

impl RenderOnce for Chip {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let on = self.kind == Kind::Filter && self.press.toggled() == ToggleState::On;
        let layers = style::chip(self.kind, on, &theme);
        let name = self.name();
        let height = theme.size.chip;
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1_5)
            .h(height)
            .px(theme.space.s3)
            .rounded(theme.corner.pill.radius(height))
            .border(theme.line.edge)
            .type_style(&theme.text.small)
            .whitespace_nowrap();
        let (el, looks) = match self.held {
            Some(held) => {
                let off = self.press.is_disabled();
                let (el, look) = picture(el, &name, &layers, held, off, &theme);
                let still = Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, still)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                (el.role(Role::Button).aria_label(name), looks)
            }
        };
        let inherited = looks.rest.content.unwrap_or(theme.colors.text_secondary);
        let face = self.face.take().map(|who| {
            avatar("face", &who)
                .avatar_size(AvatarSize::S20)
                .decorative()
                .into_any_element()
        });
        let lead = leading(on, self.icon, &looks, inherited, &theme);
        let el = el
            .children(lead)
            .children(face)
            .child(self.text())
            .when(self.kind == Kind::Removable, |el| {
                el.child(icon(Icon::X, IconSize::Xs, &looks, inherited, &theme))
            });
        if self.held.is_some() {
            return el.into_any_element();
        }
        let press = match self.on_toggle.take() {
            Some(toggle) => {
                let value = self.press.toggled();
                self.press
                    .on_click(move |_, window, cx| toggle(value.next(), window, cx))
            }
            None => self.press,
        };
        let reason = self.reason.take().filter(|_| press.is_disabled());
        let el = match &reason {
            Some(reason) => el.aria_description(reason.clone()),
            None => el,
        };
        let el = press.wire(el, &layers, window, cx);
        match reason {
            Some(reason) => {
                let says = tip(self.label.clone()).reason(reason);
                tooltip(el, &self.id, None, says, window, cx).into_any_element()
            }
            None => el.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_is_named_by_its_words_or_what_pressing_it_does() {
        assert_eq!(filter_chip("f", "Has file").name().as_ref(), "Has file");
        assert_eq!(
            filter_chip("f", "Bug").emoji("🐛").name().as_ref(),
            "🐛 Bug"
        );
        let mei = Person::new("acc-mei", "Mei Chen");
        assert_eq!(
            removable_chip("r", "Mei Chen").face(&mei).name().as_ref(),
            "Remove Mei Chen"
        );
    }

    #[test]
    fn the_check_takes_the_icons_place() {
        let clip = Some(Icon::Paperclip);
        assert_eq!(lead(false, clip), Some((Icon::Paperclip, IconSize::Sm)));
        assert_eq!(
            lead(true, clip),
            Some((Icon::Check, IconSize::Xs)),
            "one leading glyph"
        );
        assert_eq!(lead(true, None), Some((Icon::Check, IconSize::Xs)));
        assert_eq!(lead(false, None), None);
    }

    #[test]
    fn only_a_filter_chip_holds_a_value() {
        let on = filter_chip("f", "Has file").toggle_state(true);
        assert_eq!(on.press.toggled(), ToggleState::On);
        assert_eq!(
            filter_chip("f", "Has file").press.toggled(),
            ToggleState::Off,
            "a toggle from the start"
        );
        let removable = removable_chip("r", "Admins").toggle_state(true);
        assert_eq!(removable.press.toggled(), ToggleState::Off);
    }
}
