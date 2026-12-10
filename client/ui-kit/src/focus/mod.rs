//! Keyboard focus (docs/04 §11.2): the pieces every view uses so the whole app works without a
//! pointer.
//!
//! - [`window_keys`]: Tab and Shift-Tab on a window's root view.
//! - [`on_open`]: a window gives its root view or first control focus as it opens (GPUI sends
//!   keys only to the root while nothing has focus).
//! - [`RovingList`] and [`roving`]: a list, menu, rail, tab strip or radio group is **one** Tab
//!   stop; arrows, Home and End move inside it, and typing jumps to a matching item
//!   ([`TypeAhead`], on the executor's clock so tests can move it).
//! - [`Regions`] and [`region_keys`]: F6 and Shift-F6 cycle the panes of a window and come back
//!   to where focus was in each. A pane that is collapsed (the sidebar in a compact window) is
//!   still reachable: F6 lands in it and asks the view to show it (§5.1).
//! - [`FocusReturn`]: an overlay remembers what had focus and gives it back when it closes.
//! - [`modal_keys`] ([`trap_next`], [`trap_prev`]): Tab, Shift-Tab and F6 stay inside a modal.
//!   Only modals trap focus; everywhere else Tab, F6 or Esc always leave ([`leave_keys`]: a
//!   non-modal overlay closes as Tab or F6 leave it).
//! - [`name`] and [`focused_name`]: what each focusable control is called, for tests (debug
//!   builds only).
//!
//! Focus state is per window (it lives in the window's views); only the shortcut registry and
//! the theme are app-wide.

mod modal;
mod names;
mod open;
mod regions;
mod roving;
mod type_ahead;

use gpui::InteractiveElement;

pub use modal::{FocusReturn, OnLeave, leave_keys, modal_keys, trap_next, trap_prev};
pub use names::{focused_name, name, name_unless_named, name_with};
pub use open::on_open;
pub use regions::{Landed, OnReveal, Regions, region_keys};
pub use roving::{Axis, OnMove, Roving, RovingList, Step, keyed, keyed_keys, roving, typed_letter};
pub use type_ahead::TypeAhead;

use crate::shortcuts::actions::{FocusNext, FocusPrev};

/// Key context of a vertical roving list (↑ ↓ Home End Page Up Page Down).
pub const ROVING: &str = "Roving";
/// Key context of a horizontal roving list (← → Home End).
pub const ROVING_ROW: &str = "RovingRow";
/// Key context of a list moved by both ↑ ↓ and ← → (radio groups, WAI-ARIA).
const ROVING_BOTH: &str = "Roving RovingRow";
/// The binding predicate matching both directions (Home and End).
pub(crate) const ANY_ROVING: &str = "Roving || RovingRow";

/// Tab and Shift-Tab for a window: put it on the window's root view. A modal inside overrides
/// it with [`modal_keys`].
#[must_use]
pub fn window_keys<E: InteractiveElement>(element: E) -> E {
    element
        .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
}
