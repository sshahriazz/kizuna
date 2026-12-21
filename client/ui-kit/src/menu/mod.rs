//! Menus, list boxes and selects (docs/04 §9.9 "Menu", §9.2 "Select", §10.3, §11.2), built on
//! the overlay stack ([`crate::overlay`]).
//!
//! - **Menu** ([`Menu`], WAI-ARIA menu): a context menu, a dropdown or a submenu, opened into a
//!   [`Slot`](crate::overlay::Slot) next to its trigger ([`below`], [`after`], [`at_pointer`]).
//!   Its rows ([`MenuItem`]) are one Tab stop with roving focus: ↑ ↓ move and wrap, Home and End
//!   jump, typing a letter finds an item (`delay-type-ahead`), Enter or Space chooses. The
//!   highlighted row is `bg-hover`, with the ring inside it for keyboard focus. A disabled item
//!   stays reachable by the arrows, so it can be read, and does nothing (§10.3). → or Enter
//!   opens a submenu beside its row (it fades without moving), ← or Esc closes it again and
//!   focus goes back to its row. Choosing an item closes every menu at once (the result is the
//!   feedback) and then runs it; Esc or a press outside fades the menu out (§7.3 row 10). Focus
//!   goes back to the trigger. Tab or Shift-Tab, in a menu, a submenu or a select's list,
//!   closes every menu and moves focus on from the trigger (WAI-ARIA). A menu button says so
//!   with [`Button::popup`](crate::button::Button::popup).
//! - **List box** ([`ListBox`], WAI-ARIA listbox): the same rows, with focus staying on the
//!   list itself: its current row is `bg-hover` (never `bg-selected`) and is the list's active
//!   descendant, so screen readers hear it as focused; the chosen option has `check` and is
//!   heard as selected. ↑ ↓ Home End and type-ahead move the current row; Enter, Space or a
//!   click chooses it.
//! - **Select** ([`Select`], WAI-ARIA select-only combobox): a trigger drawn as a secondary
//!   button with its value and `chevron`, named "Label: value"; Enter, Space, ↑ ↓ (at the
//!   chosen option), Home, End or a typed letter open its options as a list box in a menu under
//!   it, at least as wide as it.
//!
//! **Focus moves into the open list.** WAI-ARIA's select-only combobox keeps focus on the
//! trigger and points at the current option. GPUI 0.3.16 announces an active descendant only
//! under the focused node in its accessibility tree, and an overlay is drawn deferred, outside
//! its trigger's subtree, so focus goes to the list box (its container) as it goes into a menu,
//! and back to the trigger when it closes.

mod entry;
mod items;
mod list_box;
/// The menu surface and its lines, which the editor's `/` and `@` lists draw on too (K8b).
pub(crate) mod panel;
mod preview;
mod preview_lists;
pub(crate) mod row;
mod select;
mod view;

use gpui::{App, Bounds, Pixels, Point, actions, size};

pub use entry::{ListOption, MenuEntry, MenuItem, OnChoose, heading, item, option, separator};
pub use list_box::{ListBox, ListBoxState, OnPick, list_box};
pub use select::{Select, select};
pub use view::Menu;

use crate::overlay::{Place, Side};
use crate::shortcuts::Shortcut;

actions!(
    menu,
    [
        /// Open the submenu of the highlighted menu item (→).
        OpenSubmenu,
        /// Close the submenu and go back to its row (←).
        CloseSubmenu
    ]
);

/// Key context of an open menu (← → for submenus), beside the roving list's ↑ ↓.
pub const MENU: &str = "Menu";

/// The id of the menus' first shortcut, to tell whether they are registered.
const OPEN_SUBMENU: &str = "menu.open-submenu";

/// The menus' own shortcuts; the kit's `init` registers them.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const LISTS: &str = "Lists, menus and options";
    vec![
        Shortcut::new::<OpenSubmenu>(OPEN_SUBMENU, "Open a submenu", LISTS, "right", Some(MENU)),
        Shortcut::new::<CloseSubmenu>(
            "menu.close-submenu",
            "Close a submenu",
            LISTS,
            "left",
            Some(MENU),
        ),
    ]
}

/// Registers the menus' shortcuts, unless they are registered already. The kit's `init` calls
/// it.
pub(crate) fn init(cx: &mut App) {
    let registered = cx
        .try_global::<crate::shortcuts::ShortcutRegistry>()
        .is_some_and(|r| r.get(OPEN_SUBMENU).is_some());
    if !registered {
        crate::shortcuts::register(cx, shortcuts());
        crate::shortcuts::apply(cx);
    }
}

/// A dropdown's place: under its trigger (`bounds`, from a
/// [`TriggerBounds`](crate::overlay::TriggerBounds)), left edges aligned, above it when there
/// is no room below.
#[must_use]
pub const fn below(trigger: Bounds<Pixels>) -> Place {
    Place::Attached {
        trigger,
        side: Side::Below,
    }
}

/// A submenu's place: beside its row, top edges aligned, on the other side when there is no
/// room.
#[must_use]
pub const fn after(row: Bounds<Pixels>) -> Place {
    Place::Attached {
        trigger: row,
        side: Side::After,
    }
}

/// A context menu's place: under the pointer where it was pressed. A menu placed here is a
/// context menu ([`Menu::context`]): it may stand as tall as the window allows.
#[must_use]
pub fn at_pointer(position: Point<Pixels>) -> Place {
    below(Bounds::new(position, size(Pixels::ZERO, Pixels::ZERO)))
}

/// Whether `place` is a point ([`at_pointer`]) rather than a control.
fn is_at_point(place: Place) -> bool {
    matches!(place, Place::Attached { trigger, .. } if trigger.size.width == Pixels::ZERO && trigger.size.height == Pixels::ZERO)
}
