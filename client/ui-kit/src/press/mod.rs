//! The press core: the one way the kit makes a surface pressable (docs/04 §10). Every
//! interactive component keeps a [`Press`] and wires its states through it, so all of them
//! answer the pointer and the keyboard alike; a screen never spells a state.
//!
//! # The state order
//!
//! A component describes its look as [`Layers`], built in `render` from `cx.theme()`. The core
//! paints them in one order (§10.1), and `tests/state_order.rs` pins it, so a change that
//! reorders them fails:
//!
//! | # | Layer | Paints | Rule |
//! |---|---|---|---|
//! | 1 | The style | the component's own fill, edge, shadow and content | instance styles first |
//! | 2 | The value state | selected, on, chosen, error, a tint | replaces what it sets |
//! | 3 | The state layer | hover, or pressed (which replaces hover) | its fill is laid over 1–2 |
//! | 4 | The content | text and icons, in the colour the layers above set | |
//! | 5 | The focus ring | `ring-focus`, inset, with keyboard focus only | over every shadow |
//! | 6 | Disabled | its own colours over 1, 2 and 4 | **last**: removes 3 and 5 |
//!
//! Hover and press are instant (§7.1 rows 39–41): no fade, no movement, no frame requests.
//!
//! # How it maps onto GPUI
//!
//! The resting look is the element's base style; hover, pressed and focus are GPUI's `hover`,
//! `active` and `focus_visible` refinements, each a complete look computed from layers 1–2.
//! GPUI applies them in its own order (focus-visible, then hover, then active, `div.rs`
//! `compute_style_internal`), which is safe because in GPUI 0.3.16 they never show together
//! except hover with pressed: a key press turns hover off (`Hitbox::is_hovered` in keyboard
//! modality) and a mouse move or press turns focus-visible off (`last_input_modality`).
//! `tests/press.rs` pins that. Pressed sets every field hover sets, so it replaces hover
//! whole.
//!
//! The focus refinement is attached only to the element whose handle has focus when it
//! renders: every focus change redraws the whole window (`Window::focus` refreshes), so no
//! other element can need it, and the ring's shadow list is built once, not per row.

mod paint;

use gpui::{
    App, ClickEvent, CursorStyle, Div, FocusHandle, InteractiveElement, Refineable, Stateful,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, transparent_black,
};

pub use paint::{Layers, Look, Looks, Paint, Shadow, over};

use crate::Theme;
use crate::traits::{Clickable, Disableable, Selectable, ToggleState, Toggleable};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type OnHover = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// What every interactive component holds besides its look: its focus, its states and its
/// handlers. Components implement the shared traits by handing the value on to it.
#[derive(Default)]
pub struct Press {
    focus: Option<FocusHandle>,
    disabled: bool,
    busy: bool,
    selected: Option<bool>,
    toggle: Option<ToggleState>,
    on_click: Option<OnClick>,
    on_hover: Option<OnHover>,
}

impl Press {
    /// Takes keyboard focus through `focus` (a Tab stop, or a roving list's handle) and shows
    /// the focus ring while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Its action is on its way (§10.2, *Loading*): announced as busy, presses ignored at
    /// once, focus kept.
    #[must_use]
    pub const fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Hears the pointer come onto it (`true`) or leave. GPUI takes one hover listener per
    /// element, so the core forwards this one.
    #[must_use]
    pub fn on_hover(mut self, listener: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(listener));
        self
    }

    #[must_use]
    pub const fn is_disabled(&self) -> bool {
        self.disabled
    }

    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.busy
    }

    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected.unwrap_or(false)
    }

    /// The toggle's value (off for a component that isn't one).
    #[must_use]
    pub fn toggled(&self) -> ToggleState {
        self.toggle.unwrap_or_default()
    }

    /// Applies the states to `el` in the documented order. Call once, from `render`, with
    /// `layers` built there from `theme` (`cx.theme()`).
    pub fn wire(
        self,
        el: Stateful<Div>,
        layers: &Layers,
        window: &Window,
        theme: &Theme,
    ) -> Stateful<Div> {
        let looks = layers.resolve(self.disabled, theme);
        let Self {
            focus,
            disabled,
            busy,
            selected,
            toggle,
            on_click,
            on_hover,
        } = self;
        let mut el = el;
        el.style().refine(&rest_style(&looks.rest, theme));
        if let Some(selected) = selected {
            el = el.aria_selected(selected);
        }
        if let Some(toggle) = toggle {
            el = el.aria_toggled(toggle.accessible());
        }
        if disabled || busy {
            el = el.a11y_synthetic_children(move |b| {
                let node = b.parent_node();
                if disabled {
                    node.set_disabled();
                }
                if busy {
                    node.set_busy();
                }
            });
        }
        if disabled {
            // Not focusable, so Tab skips it; screen readers still list it as unavailable.
            return el.cursor(CursorStyle::OperationNotAllowed);
        }
        if let (Some(focus), Some(look)) = (&focus, &looks.focus) {
            el = el.focus_ring(focus, look, window, theme);
        }
        if let Some(look) = looks.hover {
            el = el.hover(|s| state_style(s, &look, theme));
        }
        if let Some(look) = looks.pressed {
            el = el.active(|s| state_style(s, &look, theme));
        }
        el = el.cursor_pointer();
        if let Some(listener) = on_hover {
            el = el.on_hover(move |on, window, cx| listener(on, window, cx));
        }
        if let Some(handler) = on_click.filter(|_| !busy) {
            el = el.on_click(move |event, window, cx| handler(event, window, cx));
        }
        el
    }
}

impl Disableable for Press {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Clickable for Press {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl Selectable for Press {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
}

impl Toggleable for Press {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.toggle = Some(state.into());
        self
    }
}

/// The keyboard focus ring (`ring-focus`, §11.1) for any focusable element: the press core
/// uses it, and so do focusables that aren't pressed (text fields, roving lists).
///
/// The ring is drawn inside the element, as inset shadows over its own (a `line-focus` ring
/// over a `line-halo` halo), so a neighbour painted later can't cover it and a parent's
/// clipping can't cut it. Children paint above it: a control whose child reaches its edge
/// keeps `space-1` of padding.
pub trait FocusRing: InteractiveElement + Styled + Sized {
    /// Tracks `focus`, and shows `look` (a [`Look::focused`]) while it has keyboard focus.
    #[must_use]
    fn focus_ring(self, focus: &FocusHandle, look: &Look, window: &Window, theme: &Theme) -> Self {
        let el = self.track_focus(focus);
        if focus.is_focused(window) {
            el.focus_visible(|s| state_style(s, look, theme))
        } else {
            el
        }
    }
}

impl<E: InteractiveElement + Styled> FocusRing for E {}

/// The resting look as a base style: only what it sets, so the component's own layout and
/// any inherited text colour stay.
fn rest_style(look: &Look, theme: &Theme) -> StyleRefinement {
    let mut s = StyleRefinement::default();
    if let Some(fill) = look.fill {
        s = s.bg(fill);
    }
    if let Some(edge) = look.edge {
        s = s.border_color(edge);
    }
    if let Some(content) = look.content {
        s = s.text_color(content);
    }
    if look.shadow != Shadow::None || look.ring {
        s = s.shadow(look.shadows(theme));
    }
    s
}

/// A state's look as a refinement that replaces the rest whole: the fill and shadow are set
/// even when clear, so nothing of another state shows through.
fn state_style(s: StyleRefinement, look: &Look, theme: &Theme) -> StyleRefinement {
    let mut s = s
        .bg(look.fill.unwrap_or_else(transparent_black))
        .shadow(look.shadows(theme));
    if let Some(edge) = look.edge {
        s = s.border_color(edge);
    }
    if let Some(content) = look.content {
        s = s.text_color(content);
    }
    s
}

#[cfg(test)]
mod tests {
    use gpui::{Fill, hsla};

    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    fn theme() -> Theme {
        Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0)
    }

    #[test]
    fn the_rest_style_sets_only_what_the_look_sets() {
        let theme = theme();
        let bare = rest_style(&Look::default(), &theme);
        assert_eq!(
            bare,
            StyleRefinement::default(),
            "nothing to set, nothing set"
        );
        let fill = hsla(0.1, 0.5, 0.5, 1.0);
        let look = Look {
            fill: Some(fill),
            shadow: Shadow::Button,
            ..Look::default()
        };
        let s = rest_style(&look, &theme);
        assert_eq!(s.background, Some(Fill::from(fill)));
        assert_eq!(
            s.box_shadow.as_deref(),
            Some(theme.shadow.button.as_slice())
        );
        assert_eq!(s.border_color, None);
    }

    #[test]
    fn a_state_replaces_the_fill_and_shadow_even_when_clear() {
        let theme = theme();
        let s = state_style(StyleRefinement::default(), &Look::default(), &theme);
        assert_eq!(s.background, Some(Fill::from(transparent_black())));
        assert_eq!(s.box_shadow.as_deref(), Some(&[][..]));
    }

    #[test]
    fn the_ring_lies_over_the_shadow() {
        let theme = theme();
        let look = Look {
            shadow: Shadow::Button,
            ..Look::default()
        }
        .focused(&theme);
        let all = look.shadows(&theme);
        let (below, ring) = all.split_at(theme.shadow.button.len());
        assert_eq!(below, theme.shadow.button.as_slice());
        assert_eq!(
            ring,
            theme.shadow.ring_focus.as_slice(),
            "the ring comes last"
        );
        assert!(
            !ring.is_empty() && ring.iter().all(|s| s.inset),
            "drawn inside"
        );
    }
}
