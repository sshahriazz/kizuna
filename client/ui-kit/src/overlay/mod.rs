//! The overlay stack (docs/04 §9.9 "Shared behaviour", §11.2 *Overlays*): one system for
//! everything drawn over the window (menus, popovers, tooltips, dialogs, sheets and toasts).
//! The visual overlays are K15 and K16; this is what they sit on. Ported from v1's
//! `overlay.rs`, with v1's `Exit` rebuilt on K4's [`Presence`](crate::motion::Presence).
//!
//! - **Stacking** ([`next_z`], [`priority`]): menus, popovers, dialogs and sheets stack in the
//!   order they opened (a menu opened from a dialog sits over it); toasts sit over all of those
//!   and tooltips over everything.
//! - **Placement** ([`attach`], [`Side`], [`TriggerBounds`]): next to the control that opened
//!   it, `space-1` off, flipping to the other side when there is no room, and
//!   `overlay-window-margin` inside the window.
//! - **The layer** ([`Layer`]): an overlay that takes focus covers the window: nothing behind
//!   it is hovered, clicked or scrolled (a list inside the panel still scrolls); a click
//!   outside its panel closes it (not an alert); modal kinds dim the window with the scrim,
//!   trap Tab and F6 and are announced as modal ([`Layer::role`]). A non-modal one closes as Tab
//!   or F6 leave it, and F6 goes on to the next pane. Esc closes it.
//! - **Entering and leaving** ([`Shown`], [`Stage`]): an overlay fades in (and moves its
//!   catalogue distance, §7.3 rows 6–12) and fades out where it is. A closing overlay is closed
//!   at once: focus is already back, the window beside it takes the pointer and the wheel again
//!   (the fading panel takes no press, but the wheel scrolls what is under it), and Tab never
//!   lands in it. Closed mid-entrance, it fades from its end; opened again while it fades, a
//!   fresh one enters. Under reduce motion it keeps the fade, at `duration-reduced`,
//!   and drops only the movement (v1 jumped straight to gone). Frames are asked for only while
//!   it moves, and only by the overlay's own small view.
//! - **Focus** ([`Slot`]): focus moves into the overlay when it opens. When it closes with focus
//!   inside (or nowhere), focus goes back to its trigger, or to the owner's fallback if the
//!   trigger is gone or not drawn: never to nowhere. If an action moved focus elsewhere first,
//!   it stays there. Esc closes the topmost overlay only (the one holding focus).
//! - **The scrim** ([`scrim`]) for a pane over the main pane, and inside modal layers.
//!
//! On it (K16, docs/04 §9.9): the [`Popover`], [`tooltip`]s ([`Tooltip`], and [`truncated`]
//! for a label cut short), the [`Dialog`] and alert dialog, the [`QuickSwitcher`]'s panel
//! (S15), the [`Sheet`], and the
//! [`Toaster`]'s toasts; and [`Aim`], with which a menu keeps a submenu open while the pointer
//! heads into it.

mod aim;
mod dialog;
mod fixture;
mod layer;
mod place;
mod popover;
mod sheet;
mod shown;
mod slot;
mod stack;
pub(crate) mod surface;
mod switcher;
mod toast;
mod tooltip;

pub use aim::{Aim, in_triangle};
pub use dialog::{Dialog, DialogAction, DialogSize, Outcome, dialog_action};
pub use fixture::OverlayFixture;
pub use layer::{Layer, OnDismiss, Place, dismisser, lock_scroll, scrim};
pub use place::{Side, TriggerBounds, attach};
pub use popover::{Content, Popover};
pub use sheet::Sheet;
pub use shown::{Shown, Stage, tab_stop_unless};
pub use slot::{Overlay, Slot, dismiss_all};
pub use stack::{TOASTS, TOOLTIPS, next_z, priority};
pub use switcher::{HINTS, QuickSwitcher};
pub use toast::{Toast, ToastId, ToastTone, Toaster, toast};
pub use tooltip::{
    Hovering, Tip, Tooltip, tip, tooltip, tooltip_hovering, truncated, truncated_in,
};

use crate::theme::Elevation;

/// What an overlay is: its elevation, whether it is modal, whether it takes focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The name (and shortcut) of a control, on hover or keyboard focus.
    Tooltip,
    /// A list of actions (context menu, dropdown menu, block menu).
    Menu,
    /// Small, non-modal content next to its trigger (link dialog, pickers).
    Popover,
    /// A modal question or task in the middle of the window (and the quick switcher).
    Dialog,
    /// A modal panel from the window's side (bottom on compact windows).
    Sheet,
    /// A short message in the bottom-right corner.
    Toast,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Tooltip,
        Self::Menu,
        Self::Popover,
        Self::Dialog,
        Self::Sheet,
        Self::Toast,
    ];

    /// Its level of depth (docs/04 §4.1): modals are level 4, the rest level 3.
    #[must_use]
    pub const fn elevation(self) -> Elevation {
        match self {
            Self::Dialog | Self::Sheet => Elevation::Modal,
            _ => Elevation::Overlay,
        }
    }

    /// Dims the window behind it and keeps Tab and F6 inside.
    #[must_use]
    pub const fn is_modal(self) -> bool {
        matches!(self, Self::Dialog | Self::Sheet)
    }

    /// Moves focus into itself when it opens, and covers the window with its layer.
    #[must_use]
    pub const fn takes_focus(self) -> bool {
        !matches!(self, Self::Tooltip | Self::Toast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modals_are_level_four_and_tooltips_and_toasts_never_take_focus() {
        for kind in Kind::ALL {
            assert_eq!(kind.is_modal(), kind.elevation() == Elevation::Modal);
            assert!(!kind.is_modal() || kind.takes_focus(), "{kind:?}");
        }
        assert!(Kind::Dialog.is_modal() && Kind::Sheet.is_modal());
        assert!(!Kind::Popover.is_modal() && !Kind::Menu.is_modal());
        assert!(!Kind::Toast.takes_focus() && !Kind::Tooltip.takes_focus());
        assert_eq!(Kind::Popover.elevation(), Elevation::Overlay);
    }
}
