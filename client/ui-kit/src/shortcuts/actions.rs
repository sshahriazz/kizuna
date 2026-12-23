//! The kit's own actions and their default keys (docs/04 §11.2): moving around, lists,
//! overlays and the text size. Screens and features register theirs beside these.

use gpui::actions;

use super::Shortcut;
use crate::focus::{ANY_ROVING, ROVING, ROVING_GRID, ROVING_ROW};
use crate::media::FILE_CARD;

actions!(
    ui_kit,
    [
        /// Move keyboard focus to the next Tab stop.
        FocusNext,
        /// Move keyboard focus to the previous Tab stop.
        FocusPrev,
        /// Move focus to the next pane of the window (F6).
        NextRegion,
        /// Move focus to the previous pane of the window (Shift-F6).
        PrevRegion,
        /// Next item in a list, menu or radio group.
        SelectNext,
        /// Previous item in a list, menu or radio group.
        SelectPrev,
        /// The item under this one, a row down in a grid.
        SelectBelow,
        /// The item over this one, a row up in a grid.
        SelectAbove,
        /// First item in a list.
        SelectFirst,
        /// Last item in a list.
        SelectLast,
        /// A screenful up in a long list.
        SelectPageUp,
        /// A screenful down in a long list.
        SelectPageDown,
        /// Close the topmost overlay, or go back (Esc).
        Dismiss,
        /// Open the keyboard shortcut sheet (⌘/).
        ShowShortcuts,
        /// Bigger text (up to 130 %).
        TextBigger,
        /// Smaller text (down to 90 %).
        TextSmaller,
        /// Text size back to the system's.
        TextReset,
        /// Open the context menu of the focused control (Shift-F10, the Menu key).
        OpenContextMenu,
        /// Preview the focused file in the system's previewer (Space on a file card or a
        /// message's image; Quick Look on macOS).
        PreviewFile
    ]
);

/// The ⌘/ sheet's shortcut id: the first of the kit's.
pub const SHOW_SHORTCUTS: &str = "kit.shortcuts";

/// Esc's shortcut id ([`Dismiss`]): a dialog's or sheet's × shows its keys.
pub const DISMISS: &str = "kit.dismiss";

/// The kit's shortcuts, in the order the ⌘/ sheet lists them.
#[must_use]
pub fn kit_shortcuts() -> Vec<Shortcut> {
    const GENERAL: &str = "General";
    const MOVING: &str = "Moving around";
    const LISTS: &str = "Lists, menus and options";
    const ACCESS: &str = "Accessibility";
    const FILES: &str = "Files";
    // macOS keyboards have no Menu key.
    let menu_key = if cfg!(target_os = "macos") {
        ""
    } else {
        "menu"
    };
    let mut all = vec![
        Shortcut::new::<ShowShortcuts>(
            SHOW_SHORTCUTS,
            "Show keyboard shortcuts",
            GENERAL,
            "secondary-/",
            None,
        ),
        Shortcut::new::<Dismiss>(DISMISS, "Close or go back", GENERAL, "escape", None),
        Shortcut::new::<OpenContextMenu>(
            "kit.context-menu",
            "Open the context menu",
            LISTS,
            "shift-f10",
            None,
        ),
        Shortcut::new::<OpenContextMenu>(
            "kit.context-menu-key",
            "Open the context menu (Menu key)",
            LISTS,
            menu_key,
            None,
        ),
        Shortcut::new::<FocusNext>("kit.focus-next", "Next control", MOVING, "tab", None),
        Shortcut::new::<FocusPrev>(
            "kit.focus-prev",
            "Previous control",
            MOVING,
            "shift-tab",
            None,
        ),
        Shortcut::new::<NextRegion>("kit.region-next", "Next pane", MOVING, "f6", None),
        Shortcut::new::<PrevRegion>("kit.region-prev", "Previous pane", MOVING, "shift-f6", None),
        Shortcut::new::<SelectNext>("kit.list-next", "Next item", LISTS, "down", Some(ROVING)),
        Shortcut::new::<SelectPrev>("kit.list-prev", "Previous item", LISTS, "up", Some(ROVING)),
        Shortcut::new::<SelectNext>(
            "kit.row-next",
            "Next option",
            LISTS,
            "right",
            Some(ROVING_ROW),
        ),
        Shortcut::new::<SelectPrev>(
            "kit.row-prev",
            "Previous option",
            LISTS,
            "left",
            Some(ROVING_ROW),
        ),
        Shortcut::new::<SelectBelow>(
            "kit.grid-below",
            "Item below",
            LISTS,
            "down",
            Some(ROVING_GRID),
        ),
        Shortcut::new::<SelectAbove>(
            "kit.grid-above",
            "Item above",
            LISTS,
            "up",
            Some(ROVING_GRID),
        ),
        Shortcut::new::<SelectFirst>(
            "kit.list-first",
            "First item",
            LISTS,
            "home",
            Some(ANY_ROVING),
        ),
        Shortcut::new::<SelectLast>("kit.list-last", "Last item", LISTS, "end", Some(ANY_ROVING)),
        Shortcut::new::<SelectPageUp>(
            "kit.list-page-up",
            "A screenful up",
            LISTS,
            "pageup",
            Some(ROVING),
        ),
        Shortcut::new::<SelectPageDown>(
            "kit.list-page-down",
            "A screenful down",
            LISTS,
            "pagedown",
            Some(ROVING),
        ),
        Shortcut::new::<TextBigger>(
            "kit.text-bigger",
            "Bigger text",
            ACCESS,
            "secondary-=",
            None,
        ),
        Shortcut::new::<TextSmaller>(
            "kit.text-smaller",
            "Smaller text",
            ACCESS,
            "secondary--",
            None,
        ),
        Shortcut::new::<TextReset>(
            "kit.text-reset",
            "Text size as the system's",
            ACCESS,
            "secondary-0",
            None,
        ),
    ];
    // Only macOS has a system previewer the app opens (Quick Look): elsewhere no shortcut.
    if cfg!(target_os = "macos") {
        all.push(Shortcut::new::<PreviewFile>(
            "kit.preview",
            "Preview the file",
            FILES,
            "space",
            Some(FILE_CARD),
        ));
    }
    all
}
