//! The press core for a focusable that isn't pressed: a text field (docs/04 §10.3, *Text
//! fields*). It shares the state order with every control (its look, an error as its value
//! state, the ring with keyboard focus, disabled last) but shows no hover and no pressed
//! state, takes no clicks, and keeps the I-beam. Space and Enter are typed, never held: a
//! field never shows pressed, and typing them redraws nothing beyond the field.

use std::sync::Arc;

use gpui::{
    App, CursorStyle, Div, InteractiveElement, ParentElement as _, Refineable, Stateful, Styled,
    Window,
};

use super::wire::{FocusRing, a11y_slot, rest_style, wire_disabled};
use super::{Layers, Press, Status};
use crate::ActiveTheme as _;
use crate::scroll::in_sight::mark;

impl Press {
    /// Applies a field's states to `el`: `layers` (built in `render` from `cx.theme()`; its
    /// hover and pressed layers are not drawn), the focus ring while its focus shows (from the
    /// keyboard, or always: [`crate::focus::rings_shown`]), the disabled mark and look, and
    /// the field's accessibility children ([`Press::a11y_children`]). `None` for a field drawn inside a frame that shows its
    /// look and focus (the composer's card): it tracks focus and draws nothing of its own.
    /// Busy, selected, toggled and the click and hover handlers don't apply to a field.
    pub fn wire_field(
        self,
        el: Stateful<Div>,
        layers: Option<&Layers>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let Self {
            focus,
            disabled,
            a11y_children,
            ..
        } = self;
        let theme = Arc::clone(cx.theme());
        let status = if disabled {
            Status::Disabled
        } else {
            Status::Ready
        };
        let looks = layers.map(|layers| layers.resolve(status, &theme));
        let mut el = el;
        if let Some(looks) = &looks {
            debug_assert!(
                el.style().background.is_none() && el.style().box_shadow.is_none(),
                "a field's fill and shadow come from its layers, not from the element"
            );
            el.style().refine(&rest_style(&looks.rest, &theme));
        }
        el = a11y_slot(el, disabled, false, a11y_children);
        if disabled {
            return wire_disabled(el, focus, false, window);
        }
        if let Some(focus) = &focus {
            el = match looks.as_ref().and_then(|looks| looks.focus.as_ref()) {
                Some(look) => el.focus_ring(focus, look, &theme, cx),
                None => el.track_focus(focus),
            };
            el = el.children(mark(focus, window));
        }
        el.cursor(CursorStyle::IBeam)
    }
}
