//! Kizuna's own UI kit (ADR 024), built directly on GPUI.
//!
//! Slice 1.1: design tokens ([`tokens`]), themes that follow the OS ([`theme`]),
//! bundled fonts and the type ramp ([`typography`]), motion ([`motion`]), window
//! size classes ([`responsive`]), the WCAG contrast checker ([`contrast`]) and the
//! [`gallery`] that renders all of it. Views use these, never raw values.
//!
//! Slice 1.3: accessibility ([`a11y`]): OS settings (reduce motion, increase
//! contrast, reduce transparency), text size 90–130 %, and the AccessKit tree
//! as data for the Gallery inspector and the CI snapshots.
//!
//! Slice 1.2: keyboard and focus ([`focus`]: roving lists, type-ahead, F6 regions,
//! focus return, modal traps), the rebindable [`shortcuts`] registry and the ⌘/
//! [`shortcut_sheet`].
//!
//! Slice 1.6: [`overlay`] (one system for menus, popovers, tooltips,
//! dialogs, sheets and toasts: stacking, placement, focus in and back out)
//! and [`button`].
//!
//! Slice 1.8: [`virtual_list`] (100 000-row lists that lay out only what is
//! on screen, keep their place when history is prepended, and tell screen
//! readers each row's position in the whole set).
//!
//! Slice 1.9: [`shell`] (the app shell's pane layout for every window size,
//! and splitters that resize panes by pointer and keyboard).
//!
//! Slice 1.10: [`screen`] (the seven states every screen shows, drawn the
//! same way everywhere, and what the app needs to list and check screens)
//! and [`form`] (labelled fields, hints, rules that tick as people type).
//!
//! Slice 1.4: [`text_editor`] (text fields and the Notion-style rich-text
//! editor, on `kizuna-rich-text`) and the [`clipboard`] it reads and writes.

pub mod a11y;
pub mod avatar;
pub mod badge;
pub mod button;
pub mod card;
pub mod chip;
pub mod choice;
pub mod clipboard;
pub mod contrast;
pub mod focus;
pub mod fonts;
pub mod form;
#[cfg(feature = "dev-tools")]
pub mod gallery;
pub mod heading;
pub mod icon;
#[cfg(feature = "dev-tools")]
pub mod inspector;
pub mod layout;
pub mod link;
pub mod list_item;
pub mod media;
pub mod menu;
pub mod motion;
pub mod overlay;
mod press;
pub mod responsive;
pub mod screen;
pub mod scroll;
pub mod segmented;
pub mod shell;
pub mod shortcut_sheet;
pub mod shortcuts;
pub mod status;
pub mod text;
pub mod text_editor;
pub mod theme;
pub mod tile;
pub mod tokens;
pub mod toolbar;
pub mod typography;
pub mod virtual_list;

pub use responsive::SizeClass;
pub use shortcuts::Shortcut;
pub use text_editor::{TextEditor, TextEditorEvent};
pub use theme::{ActiveTheme, Theme, ThemePreference};
pub use tokens::{Elevation, Variant};
pub use typography::TypographyExt;

use gpui::{App, Hsla, InteractiveElement, Styled as _, actions};

use focus::{ROVING, ROVING_ROW};

actions!(
    ui_kit,
    [
        /// Move keyboard focus to the next tab stop.
        FocusNext,
        /// Move keyboard focus to the previous tab stop.
        FocusPrev,
        /// Move focus to the next pane of the window (F6).
        NextRegion,
        /// Move focus to the previous pane of the window (Shift-F6).
        PrevRegion,
        /// Next item in a list, menu or radio group.
        SelectNext,
        /// Previous item in a list, menu or radio group.
        SelectPrev,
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
        /// Show or hide the accessibility inspector.
        ToggleInspector,
        /// Open the context menu of the focused control (Shift-F10, Menu key).
        OpenContextMenu
    ]
);

/// Context predicate matching both roving list directions.
const ANY_ROVING: &str = "Roving || RovingRow";

/// The kit's shortcuts: moving around, lists, overlays.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const GENERAL: &str = "General";
    const MOVING: &str = "Moving around";
    const LISTS: &str = "Lists, menus and options";
    const ACCESS: &str = "Accessibility";
    #[allow(unused_mut)]
    let mut list = vec![
        Shortcut::new::<ShowShortcuts>(
            "kit.shortcuts",
            "Show keyboard shortcuts",
            GENERAL,
            "secondary-/",
            None,
        ),
        Shortcut::new::<Dismiss>("kit.dismiss", "Close or go back", GENERAL, "escape", None),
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
            if cfg!(target_os = "macos") {
                ""
            } else {
                "menu"
            },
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
    #[cfg(feature = "dev-tools")]
    list.push(Shortcut::new::<ToggleInspector>(
        "kit.inspector",
        "Accessibility inspector",
        ACCESS,
        "secondary-alt-i",
        None,
    ));
    list
}

/// The `ring-focus` ring when an element has keyboard focus (§11.1).
///
/// The ring is drawn *inside* the element (inset shadows: a 2-px ring over a
/// 2-px halo), above its fill. So a neighbour painted later can't cover it,
/// a parent's `overflow_hidden` or scroll area can't clip it, and it needs
/// no padding around the element. The halo keeps it visible on an accent
/// fill. A bordered element's border takes the ring colour too, so the
/// border doesn't eat into the ring.
///
/// [`focus_glow`](Self::focus_glow) also gives a transparent control the
/// hover fill; elements with their own fill pass it to
/// [`focus_glow_on`](Self::focus_glow_on) so focus never hides "selected".
/// Translucent fills (the state layers) are laid over `bg-app` first.
///
/// Children paint above the ring: a control whose child covers its edge
/// (an image to the rim) keeps `space-1` of padding.
pub trait FocusGlow: InteractiveElement + Sized {
    #[must_use]
    fn focus_glow(self, theme: &Theme) -> Self {
        self.focus_glow_on(theme, theme.colors.bg_hover)
    }

    #[must_use]
    fn focus_glow_on(self, theme: &Theme, fill: Hsla) -> Self {
        let ring = theme.shadow(Elevation::FocusRing);
        let border = theme.colors.focus_ring;
        let fill = theme.colors.bg_app.blend(fill);
        self.focus_visible(move |s| s.shadow(ring.clone()).bg(fill).border_color(border))
    }
}

impl<E: InteractiveElement> FocusGlow for E {}

/// Sets the kit up: fonts, theme (following the OS), the kit's shortcuts.
///
/// Apps add their own with [`shortcuts::register`] and then call
/// [`shortcuts::apply`] once.
pub fn init(cx: &mut App) {
    theme::init(cx);
    cx.on_action(|_: &TextBigger, cx: &mut App| a11y::step_text_scale(1, cx));
    cx.on_action(|_: &TextSmaller, cx: &mut App| a11y::step_text_scale(-1, cx));
    cx.on_action(|_: &TextReset, cx: &mut App| a11y::set_text_scale(None, cx));
    shortcuts::register(cx, shortcuts());
    shortcuts::register(cx, menu::shortcuts());
    shortcuts::register(cx, shell::shortcuts());
    shortcuts::register(cx, text_editor::shortcuts());
    shortcuts::apply(cx);
}
