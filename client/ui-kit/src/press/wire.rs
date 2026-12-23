//! Putting a [`Looks`] and a [`Press`]'s handlers onto a GPUI element.

use gpui::{
    A11ySubtreeBuilder, App, CursorStyle, Div, FocusHandle, InteractiveElement, ParentElement as _,
    Refineable, Stateful, StatefulInteractiveElement, StyleRefinement, Styled, UnderlineStyle,
    Window, accesskit, transparent_black,
};

use super::{A11yChildren, Layers, Look, Press, Shadow, held};
use crate::scroll::in_sight;
use crate::{ActiveTheme as _, Theme};

impl Press {
    /// Applies the states to `el` in the documented order (see [`crate::press`]). Call once,
    /// from `render`, with `layers` built there from `cx.theme()`; the core reads the theme
    /// itself for the ring and the shadows. `el` brings its layout and its own edge width,
    /// never its own fill or shadow: those are the layers'.
    pub fn wire(
        self,
        el: Stateful<Div>,
        layers: &Layers,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let status = self.status(window, cx);
        let Self {
            focus,
            disabled,
            busy,
            focusable_when_disabled,
            on_part,
            shows_focus,
            popup,
            expanded,
            selected,
            toggle,
            on_click,
            on_hover,
            a11y_children,
        } = self;
        let theme = std::sync::Arc::clone(cx.theme());
        let mut looks = layers.resolve(status, &theme);
        if shows_focus && !disabled {
            looks.rest = looks.rest.focused(&theme);
        }
        if !on_part
            && focus.as_ref().is_some_and(|f| f.is_focused(window))
            && crate::focus::rings_always(cx)
        {
            // Rings always shown: under the pointer too, which focus-visible never is (a
            // focus change redraws the window, so this follows it).
            looks.ringed(&theme);
        }
        let mut el = el;
        debug_assert!(
            el.style().background.is_none() && el.style().box_shadow.is_none(),
            "a pressable's fill and shadow come from its layers, not from the element"
        );
        el.style().refine(&rest_style(&looks.rest, &theme));
        if let Some(selected) = selected {
            el = el.aria_selected(selected);
        }
        if let Some(toggle) = toggle {
            el = el.aria_toggled(toggle.accessible());
        }
        let a11y_children = match popup {
            Some(popup) => {
                el = el.aria_expanded(expanded);
                Some(with_popup(popup, a11y_children))
            }
            None => a11y_children,
        };
        el = a11y_slot(el, disabled, busy, a11y_children);
        if disabled {
            return wire_disabled(el, focus, focusable_when_disabled, window);
        }
        if let (Some(focus), Some(look)) = (&focus, &looks.focus) {
            el = if on_part {
                // The part draws the ring (`press::part`); the control only holds focus.
                el.track_focus(focus)
            } else {
                el.focus_ring(focus, look, &theme, cx)
            };
            el = el.children(in_sight::mark(focus, window));
            if !busy {
                let down = focus.clone();
                el = el
                    .on_key_down(move |event, window, cx| held::key_down(&down, event, window, cx))
                    .on_key_up(|_, window, cx| held::key_up(window, cx));
            }
        }
        if let Some(look) = looks.hover {
            el = el
                .group(super::GROUP)
                .hover(|s| state_style(s, &look, &theme));
        }
        if let Some(look) = looks.pressed {
            el = el.active(|s| state_style(s, &look, &theme));
        }
        if let Some(listener) = on_hover {
            el = el.on_hover(move |on, window, cx| listener(on, window, cx));
        }
        if busy {
            // Busy: nothing to press, and nothing forbidden either.
            return el.cursor(CursorStyle::Arrow);
        }
        el = el.cursor_pointer();
        if let Some(handler) = on_click {
            el = el.on_click(move |event, window, cx| handler(event, window, cx));
        }
        el
    }
}

/// The accessibility slot: the disabled and busy marks, then the component's own children
/// ([`Press::a11y_children`]). Every pressable and every field goes through it.
pub(super) fn a11y_slot(
    el: Stateful<Div>,
    disabled: bool,
    busy: bool,
    children: Option<A11yChildren>,
) -> Stateful<Div> {
    if !(disabled || busy || children.is_some()) {
        return el;
    }
    el.a11y_synthetic_children(move |b: &mut A11ySubtreeBuilder| {
        mark(b.parent_node(), disabled, busy);
        if let Some(children) = children {
            children(b);
        }
    })
}

/// The accessibility children of a control that opens `popup`: its own node says which kind
/// (`aria-haspopup`), then the component's children, if any.
fn with_popup(popup: super::Popup, children: Option<A11yChildren>) -> A11yChildren {
    Box::new(move |b: &mut A11ySubtreeBuilder| {
        popup.mark(b.parent_node());
        if let Some(children) = children {
            children(b);
        }
    })
}

/// A disabled control or field: out of the Tab order and deaf to the pointer; screen readers
/// still list it. One disabled while it has focus keeps its place, so Tab goes on from
/// there; `keep_focusable` keeps it reachable anyway (a menu item, by the arrow keys).
pub(super) fn wire_disabled(
    el: Stateful<Div>,
    focus: Option<FocusHandle>,
    keep_focusable: bool,
    window: &Window,
) -> Stateful<Div> {
    let mut el = el;
    if let Some(focus) = focus.filter(|f| keep_focusable || f.is_focused(window)) {
        el = el.track_focus(&focus);
    }
    el.cursor(CursorStyle::OperationNotAllowed)
}

/// Tells screen readers a control is unavailable or busy.
fn mark(node: &mut accesskit::Node, disabled: bool, busy: bool) {
    if disabled {
        node.set_disabled();
    }
    if busy {
        node.set_busy();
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
    /// Tracks `focus`, and shows `look` (a [`Look::focused`]) while its focus shows
    /// ([`crate::focus::rings_shown`]: keyboard focus, or any focus while rings are always
    /// shown). The refinement is attached whether or not it has focus now, so focus given
    /// during a draw (which doesn't redraw) still shows its ring.
    #[must_use]
    fn focus_ring(self, focus: &FocusHandle, look: &Look, theme: &Theme, cx: &App) -> Self {
        crate::focus::on_focus_shown(self.track_focus(focus), |s| state_style(s, look, theme), cx)
    }
}

impl<E: InteractiveElement + Styled> FocusRing for E {}

/// The resting look as a base style: only what it sets, so the component's own layout and
/// any inherited text colour stay.
pub(super) fn rest_style(look: &Look, theme: &Theme) -> StyleRefinement {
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
    if look.underline {
        s.text_style().underline = Some(underline(theme));
    }
    if look.shadow != Shadow::None || look.ring {
        s = s.shadow(look.shadows(theme));
    }
    s
}

/// A state's look as a refinement that replaces the rest whole: the fill, shadow and
/// underline are set even when clear, so nothing of another state shows through.
pub(super) fn state_style(s: StyleRefinement, look: &Look, theme: &Theme) -> StyleRefinement {
    let mut s = s
        .bg(look.fill.unwrap_or_else(transparent_black))
        .shadow(look.shadows(theme));
    if let Some(edge) = look.edge {
        s = s.border_color(edge);
    }
    if let Some(content) = look.content {
        s = s.text_color(content);
    }
    s.text_style().underline = Some(if look.underline {
        underline(theme)
    } else {
        UnderlineStyle::default()
    });
    s
}

/// A link's underline: `line-text`, in the text's colour.
fn underline(theme: &Theme) -> UnderlineStyle {
    UnderlineStyle {
        thickness: theme.line.text,
        color: None,
        wavy: false,
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Fill, Pixels, Role, hsla};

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
        assert_eq!(s.text.underline, None);
    }

    #[test]
    fn a_state_replaces_the_fill_shadow_and_underline_even_when_clear() {
        let theme = theme();
        let s = state_style(StyleRefinement::default(), &Look::default(), &theme);
        assert_eq!(s.background, Some(Fill::from(transparent_black())));
        assert_eq!(s.box_shadow.as_deref(), Some(&[][..]));
        let none = s.text.underline.map(|u| u.thickness);
        assert_eq!(
            none,
            Some(Pixels::ZERO),
            "no underline left from another state"
        );
        let link = Look {
            underline: true,
            ..Look::default()
        };
        let hovered = state_style(StyleRefinement::default(), &link, &theme);
        let thickness = hovered.text.underline.map(|u| u.thickness);
        assert_eq!(
            thickness,
            Some(theme.line.text),
            "a link's hover underlines"
        );
        assert_eq!(
            rest_style(&link, &theme).text.underline,
            Some(underline(&theme))
        );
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

    #[test]
    fn screen_readers_hear_disabled_and_busy() {
        let mut node = accesskit::Node::new(Role::Button);
        mark(&mut node, false, false);
        assert!(!node.is_disabled() && !node.is_busy());
        mark(&mut node, true, false);
        assert!(node.is_disabled() && !node.is_busy());
        let mut node = accesskit::Node::new(Role::Button);
        mark(&mut node, false, true);
        assert!(node.is_busy() && !node.is_disabled());
    }

    #[test]
    fn a_control_that_opens_a_popup_says_which_kind() {
        use gpui::accesskit::{HasPopup, Node, Role};

        use super::super::Popup;

        for (popup, heard) in [
            (Popup::Menu, HasPopup::Menu),
            (Popup::ListBox, HasPopup::Listbox),
            (Popup::Dialog, HasPopup::Dialog),
        ] {
            let mut node = Node::new(Role::Button);
            assert_eq!(node.has_popup(), None);
            popup.mark(&mut node);
            assert_eq!(node.has_popup(), Some(heard), "{popup:?}");
        }
    }
}
