//! Kizuna's GPUI UI kit, v2 (docs/04): the theme generated from the design tokens for the three
//! identities (Matsuri, Washi, Sumi) × four themes × two densities, the bundled fonts, the type
//! ramp, window size classes, icons and tones; motion ([`motion`]); the press core and the traits
//! every component shares ([`press`], [`traits`], [`prelude`]); the component [`registry`] that
//! drives the Gallery (`client/ui-gallery`); keyboard focus and F6 regions ([`focus`]), the
//! accessibility settings and tree ([`a11y`]) and the shortcut registry with the kit's actions
//! ([`shortcuts`]); the text editor behind every field and the composer ([`text_editor`]), the
//! composer's frame, bars, upload tiles and tool row ([`composer`]) and the clipboard the
//! editor reads and writes ([`clipboard`]); and the overlay stack that menus, popovers,
//! dialogs, sheets, toasts and tooltips sit on ([`overlay`]), with the ⌘/ shortcut sheet
//! ([`shortcut_sheet`]); text roles, headings, cards, panels, dividers, page bodies and scroll
//! areas ([`text`], [`heading`], [`card`], [`layout`], [`scroll`]); buttons, icon buttons, links,
//! toolbars and the action bar ([`button`], [`link`], [`toolbar`]); checkboxes, radio groups,
//! switches, segmented controls and tabs ([`choice`]); text fields, form fields, hints, the rules
//! checklist, setting rows and field triggers ([`form`]); calendars, date pickers and time fields
//! ([`calendar`]); menus, list boxes and selects ([`menu`]); rows, section headers, unread marks
//! and the jump pill ([`list_item`]); expandable rows ([`expandable`]); data tables and the
//! permission matrix ([`table`]); avatars, presence, avatar stacks and buttons and the rail's
//! tiles ([`avatar`]), tags, status words, icon tiles and monograms ([`badge`]), and filter,
//! removable and reaction chips ([`chip`]); the people picker ([`people_picker`]); pictures, decoded and scaled down off the main thread
//! and freed from the atlas when they leave view ([`media`]); emoji, their art, playback and
//! the picker ([`emoji`]); the Kizuna mark ([`mark`]). Screens read tokens only, through
//! `cx.theme()`; nothing outside [`tokens`] knows which identity is active.

pub mod a11y;
pub mod avatar;
pub mod badge;
pub mod button;
pub mod calendar;
pub mod card;
pub mod chart;
pub mod chip;
pub mod choice;
pub mod clipboard;
pub mod composer;
pub mod contrast;
pub mod emoji;
pub mod expandable;
pub mod focus;
pub mod fonts;
pub mod form;
pub mod heading;
pub mod icon;
pub mod layout;
pub mod link;
pub mod list_item;
pub mod mark;
pub mod media;
pub mod menu;
pub mod message;
pub mod motion;
pub mod overlay;
pub mod people_picker;
pub mod prelude;
pub mod press;
pub mod registry;
pub mod responsive;
pub mod scroll;
pub mod shell;
pub mod shortcut_sheet;
pub mod shortcuts;
pub mod status;
pub mod table;
pub mod text;
pub mod text_editor;
pub mod theme;
pub mod tokens;
pub mod toolbar;
pub mod traits;
pub mod typography;
mod vendored;
pub mod virtual_list;

pub use shortcuts::Shortcut;
pub use shortcuts::actions::{
    Dismiss, FocusNext, FocusPrev, NextRegion, OpenContextMenu, PrevRegion, SelectAbove,
    SelectBelow, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
    ShowShortcuts, TextBigger, TextReset, TextSmaller,
};
pub use text_editor::{TextEditor, TextEditorEvent};
pub use theme::{ActiveTheme, Theme};
pub use typography::TypographyExt;

/// Sets the kit up: the theme for `preferences` and the shown identity's fonts, the
/// accessibility settings (text size, reduce motion, increase contrast) and the kit's
/// shortcuts. Call once at startup, before the first window; then the app's
/// [`a11y::use_os_settings`], and its own shortcuts ([`shortcuts::register`],
/// [`shortcuts::apply`]).
pub fn init(preferences: theme::Preferences, cx: &mut gpui::App) {
    theme::init(preferences, cx);
    a11y::init(cx);
    shortcuts::init(cx);
    text_editor::init(cx);
    shell::init(cx);
    menu::init(cx);
    emoji::init(cx);
}
