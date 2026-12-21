//! When the focus ring shows (docs/04 §10.2 *Focus-visible*, §11.1), the one rule every ring in
//! the kit follows, and the ring for something that takes focus but isn't a control.
//!
//! - **The rule** ([`rings_shown`]): a focused element shows `ring-focus` while focus came from
//!   the keyboard (GPUI's focus-visible), or always, after a click too, when the person turned
//!   on **Always show focus rings** (Settings → Accessibility, synced; [`rings_always`]).
//!   Elements styled by refinement take it through [`on_focus_shown`]; those drawn by hand (a
//!   list's ringed row, a calendar day, a switch's track) ask [`rings_shown`] as they draw.
//! - [`KeyboardRing`]: a line a page moves focus to once the one acted on is gone (a held
//!   message), a group that stands for a row. Controls get theirs from the press core; this is
//!   the same `ring-focus`, drawn inside the element as inset shadows.

use gpui::{App, FocusHandle, InteractiveElement, StyleRefinement, Styled, Window};

use crate::ActiveTheme as _;

/// Whether the person asked to see focus rings after a click too (Settings → Accessibility).
#[must_use]
pub fn rings_always(cx: &App) -> bool {
    crate::a11y::prefs(cx).focus_rings
}

/// Whether a focused element shows its ring now: focus came from the keyboard, or rings are
/// always shown. Every ring the kit draws by hand asks this.
#[must_use]
pub fn rings_shown(window: &Window, cx: &App) -> bool {
    window.last_input_was_keyboard() || rings_always(cx)
}

/// `el` with `style` applied while it has focus that shows its ring: GPUI's focus-visible
/// refinement (keyboard focus only), or its focus refinement while rings are always shown. The
/// refinement is attached whether or not it has focus now, so focus given during a draw still
/// shows its ring.
#[must_use]
pub fn on_focus_shown<E: InteractiveElement>(
    el: E,
    style: impl FnOnce(StyleRefinement) -> StyleRefinement,
    cx: &App,
) -> E {
    if rings_always(cx) {
        el.focus(style)
    } else {
        el.focus_visible(style)
    }
}

/// Shows the focus ring on a focusable that isn't a control.
pub trait KeyboardRing: InteractiveElement + Styled + Sized {
    /// Tracks `focus`, and draws `ring-focus` while its focus shows ([`rings_shown`]): with
    /// keyboard focus, or after a click too while rings are always shown.
    #[must_use]
    fn keyboard_ring(self, focus: &FocusHandle, cx: &App) -> Self {
        let ring = cx.theme().shadow.ring_focus.clone();
        on_focus_shown(self.track_focus(focus), move |s| ring_style(s, ring), cx)
    }
}

impl<E: InteractiveElement + Styled> KeyboardRing for E {}

/// The style while its focus shows: `ring-focus`'s inset layers, nothing else.
fn ring_style(s: StyleRefinement, ring: Vec<gpui::BoxShadow>) -> StyleRefinement {
    s.shadow(ring)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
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

    #[gpui::test]
    fn rings_follow_the_keyboard_unless_always_shown(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(crate::theme::Preferences::default(), cx));
        let window = cx.add_empty_window();
        let shown = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| (window.last_input_was_keyboard(), rings_shown(window, cx)))
        };
        assert_eq!(shown(window), (false, false), "a new window: the pointer's");
        window.update(|_, cx| crate::a11y::set_focus_rings(true, cx));
        assert_eq!(
            shown(window),
            (false, true),
            "always: shown after the pointer too"
        );
        window.simulate_keystrokes("a");
        assert_eq!(shown(window), (true, true));
        window.update(|_, cx| crate::a11y::set_focus_rings(false, cx));
        assert_eq!(shown(window), (true, true), "the keyboard's, as ever");
    }
}
