//! The keyboard focus ring for something that takes focus but isn't a control: a line a page
//! moves focus to once the one acted on is gone (a held message), a group that stands for a
//! row. Controls get theirs from the press core; this is the same `ring-focus` (§11.1), drawn
//! inside the element as inset shadows, only while it has keyboard focus.

use gpui::{FocusHandle, InteractiveElement, StyleRefinement, Styled};

use crate::Theme;

/// Shows the keyboard focus ring on a focusable that isn't a control.
pub trait KeyboardRing: InteractiveElement + Styled + Sized {
    /// Tracks `focus`, and draws `ring-focus` while it has keyboard focus (not after a click).
    /// The refinement is attached whether or not it has focus now, so focus given during a
    /// draw still shows its ring.
    #[must_use]
    fn keyboard_ring(self, focus: &FocusHandle, theme: &Theme) -> Self {
        let ring = theme.shadow.ring_focus.clone();
        self.track_focus(focus)
            .focus_visible(move |s| ring_style(s, ring))
    }
}

impl<E: InteractiveElement + Styled> KeyboardRing for E {}

/// The style while it has keyboard focus: `ring-focus`'s inset layers, nothing else.
fn ring_style(s: StyleRefinement, ring: Vec<gpui::BoxShadow>) -> StyleRefinement {
    s.shadow(ring)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn keyboard_focus_draws_ring_focus_and_nothing_else() {
        for variant in Variant::ALL {
            let theme = Theme::new(Identity::Matsuri, variant, Density::Comfortable, 1.0);
            let ring = theme.shadow.ring_focus.clone();
            assert!(!ring.is_empty(), "{variant:?} has a ring");
            let style = ring_style(StyleRefinement::default(), ring.clone());
            assert_eq!(style.box_shadow, Some(ring));
            assert!(style.background.is_none(), "the line keeps its own fill");
        }
    }
}
