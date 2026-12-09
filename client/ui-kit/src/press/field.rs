//! The press core for a focusable that isn't pressed: a text field (docs/04 §10.3, *Text
//! fields*). It shares the state order with every control (its look, an error as its value
//! state, the ring with keyboard focus, disabled last) but shows no hover and no pressed
//! state, takes no clicks, and keeps the I-beam. Space and Enter are typed, never held: a
//! field never shows pressed, and typing them redraws nothing beyond the field.

use std::sync::Arc;

use gpui::{
    A11ySubtreeBuilder, App, CursorStyle, Div, InteractiveElement, Refineable, Stateful,
    StatefulInteractiveElement, Styled, Window,
};

use super::wire::{FocusRing, mark, rest_style};
use super::{Layers, Press, Status};
use crate::ActiveTheme as _;

impl Press {
    /// Applies a field's states to `el`: `layers` (built in `render` from `cx.theme()`; its
    /// hover and pressed layers are not drawn), the focus ring while focus came from the
    /// keyboard, the disabled mark and look, and the field's accessibility children
    /// ([`Press::a11y_children`]). `None` for a field drawn inside a frame that shows its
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
        if disabled || a11y_children.is_some() {
            el = el.a11y_synthetic_children(move |b: &mut A11ySubtreeBuilder| {
                mark(b.parent_node(), disabled, false);
                if let Some(children) = a11y_children {
                    children(b);
                }
            });
        }
        if disabled {
            // Out of the Tab order; one disabled while it has focus keeps its place, so Tab
            // goes on from there.
            if let Some(focus) = focus.filter(|f| f.is_focused(window)) {
                el = el.track_focus(&focus);
            }
            return el.cursor(CursorStyle::OperationNotAllowed);
        }
        if let Some(focus) = &focus {
            el = match looks.as_ref().and_then(|looks| looks.focus.as_ref()) {
                Some(look) => el.focus_ring(focus, look, &theme),
                None => el.track_focus(focus),
            };
        }
        el.cursor(CursorStyle::IBeam)
    }
}
