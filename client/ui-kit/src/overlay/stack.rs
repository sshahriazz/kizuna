//! Stacking (docs/04 §11.2): overlays that stack by opening order, under toasts, under
//! tooltips. Ported from v1 as it was.

use gpui::{App, Global};

use super::Kind;

/// Paint priority of the first overlay that stacks by opening order.
const STACKED: usize = 1_000;
/// Toasts: over every menu, popover, dialog and sheet.
pub const TOASTS: usize = 1 << 40;
/// Tooltips: over everything.
pub const TOOLTIPS: usize = TOASTS + 1;

/// How many overlays have opened (app-wide): each new one stacks higher. Only order matters,
/// so one counter serves every window.
#[derive(Default)]
struct Stacking(usize);

impl Global for Stacking {}

/// A stacking position above every overlay opened before.
pub fn next_z(cx: &mut App) -> usize {
    let stacking = cx.default_global::<Stacking>();
    stacking.0 = stacking.0.wrapping_add(1) % (TOASTS - STACKED);
    stacking.0
}

/// The paint priority of an overlay of `kind` at stacking position `z` (from [`next_z`];
/// ignored for toasts and tooltips).
#[must_use]
pub const fn priority(kind: Kind, z: usize) -> usize {
    match kind {
        Kind::Toast => TOASTS,
        Kind::Tooltip => TOOLTIPS,
        _ => STACKED + z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_overlays_stack_higher_and_toasts_and_tooltips_stay_on_top() {
        let menu = priority(Kind::Menu, 7);
        let dialog = priority(Kind::Dialog, 3);
        let menu_from_dialog = priority(Kind::Menu, 4);
        assert!(
            menu_from_dialog > dialog,
            "a menu opened from a dialog is over it"
        );
        assert!(priority(Kind::Toast, 0) > menu);
        assert!(priority(Kind::Tooltip, 0) > priority(Kind::Toast, 0));
        assert!(priority(Kind::Sheet, TOASTS - STACKED - 1) < TOASTS);
    }

    #[gpui::test]
    fn each_overlay_opened_stacks_above_the_last(cx: &mut gpui::TestAppContext) {
        let (first, second) = cx.update(|cx| (next_z(cx), next_z(cx)));
        assert!(second > first);
    }
}
