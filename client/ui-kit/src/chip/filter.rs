//! The filter chip, the picker chip and the removable chip (docs/04 §9.7 "Chips").

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::OnToggle;
use super::style::{self, Kind};
use crate::avatar::{AvatarSize, Person, avatar};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Looks, Popup, Press, follow, picture};
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A filter chip, a picker chip or a removable chip. Build it with [`filter_chip`],
/// [`picker_chip`] or [`removable_chip`].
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
    /// What a picker chip is set to, and what it is while it isn't.
    value: Option<SharedString>,
    unset: Option<SharedString>,
    /// Its name in full, when its words are short for it.
    heard: Option<SharedString>,
    /// As wide off as on.
    keeps_width: bool,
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
        value: None,
        unset: None,
        heard: None,
        keeps_width: false,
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

/// A filter named `label` ("From") whose value is picked from what it opens ([`Chip::popup`], a
/// menu, a list or a dialog under it), with element `id`: `chevron` at its end; with a value
/// ([`Chip::value`]) it is on and says it ("From: Mei Chen"). Pressing it opens
/// ([`Clickable::on_click`]); it isn't a toggle.
#[must_use]
pub fn picker_chip(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Chip {
    chip(id.into(), label.into(), Kind::Picker)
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

    /// What a picker chip is set to ("Mei Chen"), if it is: it is on, and says it after its
    /// label, truncated past `layout-popover-min-width`.
    #[must_use]
    pub fn value(mut self, value: Option<impl Into<SharedString>>) -> Self {
        self.value = value.map(Into::into);
        self
    }

    /// What a picker chip is while nothing is picked ("Anyone"): heard after its label, not
    /// drawn.
    #[must_use]
    pub fn unset(mut self, words: impl Into<SharedString>) -> Self {
        self.unset = Some(words.into());
        self
    }

    /// A filter chip whose words are short for something ("Mon") is heard as `name` ("Monday").
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.heard = Some(name.into());
        self
    }

    /// A filter chip without an icon keeps the room its check takes while it is off (its words
    /// centred), so a row of toggles (a week's days) doesn't shift as they turn on and off.
    #[must_use]
    pub const fn keeps_width(mut self) -> Self {
        self.keeps_width = true;
        self
    }

    /// What a picker chip opens, and whether it is open now: heard as such.
    #[must_use]
    pub fn popup(mut self, popup: Popup, expanded: bool) -> Self {
        self.press = self.press.popup(popup).expanded(expanded);
        self
    }

    /// Whether it is on: a filter chip pressed, a picker chip set.
    fn is_on(&self) -> bool {
        match self.kind {
            Kind::Filter => self.press.toggled() == ToggleState::On,
            Kind::Picker => self.value.is_some(),
            Kind::Removable => false,
        }
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// The words it shows: the emoji, then the label; a picker chip's value after it.
    fn text(&self) -> SharedString {
        match (&self.emoji, &self.value) {
            (Some(emoji), _) => format!("{emoji} {}", self.label).into(),
            (None, Some(value)) => format!("{}: {value}", self.label).into(),
            (None, None) => self.label.clone(),
        }
    }

    /// Its accessible name: the words, or "Remove …" for a removable chip.
    fn name(&self) -> SharedString {
        if let Some(name) = &self.heard {
            return name.clone();
        }
        match self.kind {
            Kind::Filter => self.text(),
            Kind::Picker => match (&self.value, &self.unset) {
                (None, Some(unset)) => format!("{}: {unset}", self.label).into(),
                _ => self.text(),
            },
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
        let on = self.is_on();
        let layers = style::chip(self.kind, on, &theme);
        let name = self.name();
        let height = theme.size.chip;
        // Half the check's room at each side while it is off.
        let spare = if self.keeps_width && !on && self.icon.is_none() {
            (IconSize::Xs.of(&theme) + theme.space.s1_5) / 2.
        } else {
            Pixels::ZERO
        };
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1_5)
            .h(height)
            .px(theme.space.s3 + spare)
            .rounded(theme.corner.pill.radius(height))
            .border(theme.line.edge)
            .type_style(&theme.text.small)
            .whitespace_nowrap()
            .max_w_full();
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
            .child(
                div()
                    .min_w_0()
                    .when(self.kind == Kind::Picker, |el| {
                        el.max_w(theme.layout.popover_min_width).truncate()
                    })
                    // A long name gives way: the × stays in reach.
                    .when(self.kind == Kind::Removable, gpui::Styled::truncate)
                    .child(self.text()),
            )
            .when(self.kind == Kind::Picker, |el| {
                el.child(icon(Icon::Chevron, IconSize::Xs, &looks, inherited, &theme))
            })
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
        let monday = filter_chip("d", "Mon").accessible_name("Monday");
        assert_eq!(monday.name().as_ref(), "Monday");
        assert_eq!(monday.text().as_ref(), "Mon");
        let mei = Person::new("acc-mei", "Mei Chen");
        assert_eq!(
            removable_chip("r", "Mei Chen").face(&mei).name().as_ref(),
            "Remove Mei Chen"
        );
    }

    #[test]
    fn a_picker_chip_says_its_value_and_is_heard_with_what_it_is_without_one() {
        let from = || picker_chip("f", "From").unset("Anyone");
        assert_eq!(from().text().as_ref(), "From");
        assert_eq!(from().name().as_ref(), "From: Anyone");
        assert!(!from().is_on());
        let set = from().value(Some("Mei Chen"));
        assert_eq!(set.text().as_ref(), "From: Mei Chen");
        assert_eq!(set.name().as_ref(), "From: Mei Chen");
        assert!(set.is_on());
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
