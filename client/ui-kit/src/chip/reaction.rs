//! The reaction chip and the add chip (docs/04 §9.6 "Reactions bar and reaction chip",
//! §8.8.5 "Reactions"). Static for now: the pop, the burst and the count's cross-fade are
//! K20's (owner, 2026-12-10).

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::OnToggle;
use super::style;
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Held, Looks, Press, follow, picture};
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The add chip's name.
const ADD: &str = "Add reaction";

/// What a reaction chip shows.
enum Face {
    /// An emoji (or any string another client reacted with), its name, and how many reacted.
    Reaction {
        emoji: SharedString,
        name: SharedString,
        count: u32,
    },
    /// The add chip: `add-reaction`, opening the picker.
    Add,
}

/// A reaction chip or the add chip. Build it with [`reaction_chip`] or [`add_reaction_chip`].
#[derive(IntoElement)]
pub struct ReactionChip {
    id: ElementId,
    face: Face,
    description: Option<SharedString>,
    press: Press,
    on_toggle: Option<OnToggle>,
    held: Option<Held>,
}

/// `count` people's reaction with `emoji`, called `name` (its CLDR name, "party popper"; for
/// an emoji the build doesn't know, the characters themselves), with element `id`: a toggle
/// button, pressed when one of them is you ([`Toggleable::toggle_state`]). Heard as "party
/// popper, 1,204, you reacted".
#[must_use]
pub fn reaction_chip(
    id: impl Into<ElementId>,
    emoji: impl Into<SharedString>,
    name: impl Into<SharedString>,
    count: u32,
) -> ReactionChip {
    ReactionChip {
        id: id.into(),
        face: Face::Reaction {
            emoji: emoji.into(),
            name: name.into(),
            count,
        },
        description: None,
        press: Press::default().toggle_state(ToggleState::Off),
        on_toggle: None,
        held: None,
    }
}

/// The add chip, last in a message's reactions bar, with element `id`: opens the emoji picker
/// ([`Clickable::on_click`]). At 20 different reactions it is disabled, stays reachable
/// ([`ReactionChip::reachable_when_disabled`]) and says why in its description.
#[must_use]
pub fn add_reaction_chip(id: impl Into<ElementId>) -> ReactionChip {
    ReactionChip {
        id: id.into(),
        face: Face::Add,
        description: None,
        press: Press::default(),
        on_toggle: None,
        held: None,
    }
}

/// A count as a chip shows it (§8.8.5): exact up to 999, then thousands with one decimal under
/// 10k ("1k", "1.2k", never rounded up), then whole thousands ("12k").
#[must_use]
pub fn reaction_count(count: u32) -> SharedString {
    match count {
        0..=999 => count.to_string().into(),
        1_000..=9_999 => {
            let (thousands, tenths) = (count / 1_000, count % 1_000 / 100);
            if tenths == 0 {
                format!("{thousands}k").into()
            } else {
                format!("{thousands}.{tenths}k").into()
            }
        }
        _ => format!("{}k", count / 1_000).into(),
    }
}

/// A count as screen readers hear it: exact, in groups of three ("1,204"), as the kit groups
/// every count it gives in full.
#[must_use]
pub fn spoken_count(count: u32) -> String {
    crate::text::grouped(count as usize)
}

impl ReactionChip {
    /// Who reacted, as a sentence ("Aiko, Mateo and you reacted with party popper"), heard
    /// after the name; the add chip's says why it is disabled ("A message can have up to 20
    /// different reactions.").
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A Tab stop through `focus` (the reactions bar's roving handle).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    /// Stays reachable by the bar's arrow keys while disabled (the add chip at 20), so it can
    /// be read, but does nothing.
    #[must_use]
    pub fn reachable_when_disabled(mut self) -> Self {
        self.press = self.press.focusable_when_disabled(true);
        self
    }

    /// What pressing a reaction chip does: called with its next value (on adds you, off
    /// removes your reaction).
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

    /// Yours: you are among those who reacted.
    fn yours(&self) -> bool {
        matches!(self.face, Face::Reaction { .. }) && self.press.toggled() == ToggleState::On
    }

    /// Its accessible name: the emoji's name, the exact count, and whether you reacted.
    fn name(&self) -> SharedString {
        match &self.face {
            Face::Reaction { name, count, .. } => {
                let you = if self.yours() { ", you reacted" } else { "" };
                format!("{name}, {}{you}", spoken_count(*count)).into()
            }
            Face::Add => SharedString::new_static(ADD),
        }
    }
}

impl Disableable for ReactionChip {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for ReactionChip {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Toggleable for ReactionChip {
    /// Whether the reaction is yours (the add chip has no value).
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        if matches!(self.face, Face::Reaction { .. }) {
            self.press = self.press.toggle_state(state);
        }
        self
    }
}

impl RenderOnce for ReactionChip {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let add = matches!(self.face, Face::Add);
        let layers = style::reaction(self.yours(), add, &theme);
        let name = self.name();
        let height = theme.size.reaction;
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1)
            .h(height)
            .px(theme.space.s2)
            .rounded(theme.corner.pill.radius(height))
            .border(theme.line.edge)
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
                let el = el
                    .role(Role::Button)
                    .aria_label(name)
                    .when_some(self.description.take(), |el, d| el.aria_description(d));
                (el, looks)
            }
        };
        let inherited = looks.rest.content.unwrap_or(theme.colors.text_secondary);
        let content: Vec<AnyElement> = match &self.face {
            Face::Reaction { emoji, count, .. } => {
                // A fixed box, so the pop (K20) moves nothing around it; the emoji as text.
                let side = theme.size.emoji_reaction;
                let emoji = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(side)
                    .type_style(&theme.text.body.sized(side))
                    .child(emoji.clone());
                let count = div()
                    .type_style(&theme.text.caption_reaction)
                    .child(reaction_count(*count));
                vec![emoji.into_any_element(), count.into_any_element()]
            }
            Face::Add => {
                let size = IconSize::Md.of(&theme);
                let svg = glyph(
                    Icon::AddReaction,
                    false,
                    size,
                    inherited,
                    Pose::REST,
                    &theme,
                );
                vec![follow(svg, &looks, inherited).into_any_element()]
            }
        };
        let el = el.children(content);
        if self.held.is_some() {
            return el.into_any_element();
        }
        let press = match self.on_toggle.take() {
            Some(toggle) if !add => {
                let value = self.press.toggled();
                self.press
                    .on_click(move |_, window, cx| toggle(value.next(), window, cx))
            }
            _ => self.press,
        };
        press.wire(el, &layers, window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_exact_to_999_then_thousands() {
        let shown = |n| reaction_count(n).to_string();
        assert_eq!(shown(0), "0");
        assert_eq!(shown(999), "999");
        assert_eq!(shown(1_000), "1k");
        assert_eq!(shown(1_204), "1.2k");
        assert_eq!(shown(1_999), "1.9k", "never rounded up");
        assert_eq!(shown(9_999), "9.9k");
        assert_eq!(shown(10_000), "10k");
        assert_eq!(shown(12_345), "12k");
    }

    #[test]
    fn spoken_counts_are_exact() {
        assert_eq!(spoken_count(7), "7");
        assert_eq!(spoken_count(999), "999");
        assert_eq!(spoken_count(1_204), "1,204");
        assert_eq!(spoken_count(12_345), "12,345");
        assert_eq!(spoken_count(1_234_567), "1,234,567");
    }

    #[test]
    fn a_chip_is_named_by_its_emoji_its_count_and_you() {
        let chip = reaction_chip("r", "🎉", "party popper", 1_204);
        assert_eq!(chip.name().as_ref(), "party popper, 1,204");
        let yours = reaction_chip("r", "🎉", "party popper", 1_204).toggle_state(true);
        assert_eq!(yours.name().as_ref(), "party popper, 1,204, you reacted");
        let add = add_reaction_chip("a").toggle_state(true);
        assert_eq!(add.name().as_ref(), "Add reaction");
        assert!(!add.yours(), "the add chip is never yours");
    }
}
