//! The reaction chip and the add chip (docs/04 §9.6 "Reactions bar and reaction chip",
//! §8.8.5 "Reactions"). Given the caller's [`ReactionMotion`] ([`ReactionChip::motion`]) a chip
//! fades in and out, turns its colour, cross-fades its count, and its emoji pops, bursts and
//! plays (§7.3 rows 51–56 and 61, K20); without it, it is drawn as it is. A chip's tooltip
//! names who reacted ([`ReactionChip::tooltip`]); the add chip's is its name, and why while it
//! is disabled. The pointer resting on a chip both loops its emoji and opens its tooltip,
//! through the element's one hover listener ([`tooltip_hovering`]). The caller learns when
//! the tooltip is wanted (the pointer comes onto the chip, or keyboard focus reaches it) through
//! [`ReactionChip::on_tip_wanted`], to fetch who reacted the first time (§8.8.5).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::OnToggle;
use super::{reaction_face as face, style};
use crate::ActiveTheme as _;
use crate::emoji::ReactionMotion;
use crate::icon::{Icon, IconSize, glyph};
use crate::list_item::CountFrame;
use crate::motion::icon::Pose;
use crate::overlay::{Hovering, tip, tooltip_hovering};
use crate::press::{self, Held, Looks, Popup, Press, follow, picture};
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};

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
    tip: Option<SharedString>,
    focus: Option<FocusHandle>,
    press: Press,
    on_toggle: Option<OnToggle>,
    held: Option<Held>,
    motion: Option<ReactionMotion>,
    wanted: Option<TipWanted>,
}

/// What a chip calls when its tooltip is wanted ([`ReactionChip::on_tip_wanted`]).
pub type TipWanted = Rc<dyn Fn(&mut Window, &mut App)>;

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
        tip: None,
        focus: None,
        press: Press::default().toggle_state(ToggleState::Off),
        on_toggle: None,
        held: None,
        motion: None,
        wanted: None,
    }
}

/// The add chip, last in a message's reactions bar, with element `id`: opens the emoji picker
/// ([`Clickable::on_click`]), heard collapsed or, while it is open, expanded
/// ([`ReactionChip::expanded`]). At 20 different reactions it is disabled, stays reachable
/// ([`ReactionChip::reachable_when_disabled`]) and says why in its description.
#[must_use]
pub fn add_reaction_chip(id: impl Into<ElementId>) -> ReactionChip {
    ReactionChip {
        id: id.into(),
        face: Face::Add,
        description: None,
        tip: None,
        focus: None,
        press: Press::default().popup(Popup::Dialog),
        on_toggle: None,
        held: None,
        motion: None,
        wanted: None,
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

    /// Its tooltip: who reacted, as §8.8.5 writes it ("Aiko, Mateo and you reacted with
    /// :party-popper:"). The add chip's is always its name, with its description as the reason
    /// while it is disabled.
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(text.into());
        self
    }

    /// `wanted` runs when its tooltip is wanted: the pointer comes onto it, or it holds keyboard
    /// focus as it draws (deferred; it may run more than once, so the caller asks only once).
    #[must_use]
    pub fn on_tip_wanted(mut self, wanted: TipWanted) -> Self {
        self.wanted = Some(wanted);
        self
    }

    /// A Tab stop through `focus` (the reactions bar's roving handle). Keyboard focus reaching
    /// a chip with motion plays its emoji once.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self.press = self.press.focusable(focus);
        self
    }

    /// Moves with `motion`, the caller's, kept with the message's reaction (so a row scrolled
    /// back doesn't replay): call [`ReactionMotion::you_added`] or
    /// [`ReactionMotion::others_added`] when it happens. The pointer resting on the chip loops
    /// its emoji. The add chip has no motion of its own.
    #[must_use]
    pub fn motion(mut self, motion: &ReactionMotion) -> Self {
        if matches!(self.face, Face::Reaction { .. }) {
            self.motion = Some(motion.clone());
        }
        self
    }

    /// The add chip's picker is open: heard expanded.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        if matches!(self.face, Face::Add) {
            self.press = self.press.expanded(expanded);
        }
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
        let yours = self.yours();
        let motion = self.motion.take().filter(|_| self.held.is_none());
        let frame = match (&motion, &self.face) {
            (Some(motion), Face::Reaction { count, .. }) => {
                Some(motion.sample(*count, yours, window, cx))
            }
            _ => None,
        };
        if frame.is_some_and(|f| !f.shown) {
            // Faded out at 0: out of the layout, so the chips after it close the gap at once
            // (row 56), with no gap left for it.
            return div().hidden().into_any_element();
        }
        // Its colour turning to yours, or back (rows 51 and 56).
        let layers = match frame {
            Some(f) => style::turning(
                &style::reaction(!yours, add, &theme),
                &style::reaction(yours, add, &theme),
                f.turned,
            ),
            None => style::reaction(yours, add, &theme),
        };
        // Fading out at 0: a picture on its way, out of the tree and taking no input.
        let leaving = frame.is_some_and(|f| !f.interactive);
        let name = self.name();
        let description = self.description.take();
        let height = theme.size.reaction;
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s1)
            .relative()
            .h(height)
            .px(theme.space.s2)
            .rounded(theme.corner.pill.radius(height))
            .border(theme.line.edge)
            .whitespace_nowrap()
            .when_some(frame.filter(|f| f.opacity < 1.0), |el, f| {
                el.opacity(f.opacity)
            });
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
            None if leaving => {
                let looks = layers.resolve(press::Status::Ready, &theme);
                (press::still(el, &looks.rest, &theme), looks)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                let el = el
                    .role(Role::Button)
                    .aria_label(name)
                    .when_some(description.clone(), |el, d| el.aria_description(d));
                (el, looks)
            }
        };
        let inherited = looks.rest.content.unwrap_or(theme.colors.text_secondary);
        let content: Vec<AnyElement> = match &self.face {
            Face::Reaction { emoji, count, .. } => {
                let moving = motion.as_ref().zip(frame);
                let count = frame.map_or_else(|| CountFrame::still(*count), |f| f.count);
                vec![
                    face::emoji(&self.id, emoji, moving, window, cx),
                    face::count(count, &theme),
                ]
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
        if self.held.is_some() || leaving {
            return el.into_any_element();
        }
        // Keyboard focus reaching it plays once; the pointer resting on it loops (row 61).
        let playback = motion.as_ref().map(|motion| {
            let now = cx.background_executor().now();
            let playback = motion.playback().clone();
            // The keyboard's focus only, whatever the rings do (a click plays nothing more).
            let keyboard = self.focus.as_ref().is_some_and(|f| f.is_focused(window))
                && window.last_input_was_keyboard();
            playback.focus(keyboard, now);
            playback
        });
        let wanted = self.wanted.take();
        if let Some(wanted) = wanted.clone()
            && self.focus.as_ref().is_some_and(|f| f.is_focused(window))
        {
            window.defer(cx, move |window, cx| wanted(window, cx));
        }
        let hovering = (playback.is_some() || wanted.is_some()).then(|| {
            Box::new(move |on: bool, window: &mut Window, cx: &mut App| {
                if on && let Some(wanted) = &wanted {
                    wanted(window, cx);
                }
                let now = cx.background_executor().now();
                if let Some(view) = playback.as_ref().and_then(|p| p.hover(on, now)) {
                    cx.notify(view);
                }
            }) as Hovering
        });
        let says = match &self.face {
            Face::Add if self.press.is_disabled() => {
                Some(description.map_or_else(|| tip(ADD), |why| tip(ADD).reason(why)))
            }
            Face::Add => Some(tip(ADD)),
            Face::Reaction { .. } => self.tip.take().map(tip),
        };
        let mut press = match self.on_toggle.take() {
            Some(toggle) if !add => {
                let value = self.press.toggled();
                self.press
                    .on_click(move |_, window, cx| toggle(value.next(), window, cx))
            }
            _ => self.press,
        };
        match (says, hovering) {
            (Some(says), hovering) => {
                let hovering =
                    hovering.unwrap_or_else(|| Box::new(|_: bool, _: &mut Window, _: &mut App| {}));
                let el = press.wire(el, &layers, window, cx);
                let focus = self.focus.as_ref();
                tooltip_hovering(el, &self.id, focus, says, hovering, window, cx).into_any_element()
            }
            (None, hovering) => {
                if let Some(hovering) = hovering {
                    press = press.on_hover(move |on, window, cx| hovering(*on, window, cx));
                }
                press.wire(el, &layers, window, cx).into_any_element()
            }
        }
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
