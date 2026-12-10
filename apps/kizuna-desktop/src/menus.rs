//! The app menu, in macOS's menu bar: the open-source licences, the appearance switch until
//! Settings exists (S17), and Quit. Rebuilt whenever a checked item changes ([`refresh`]).
//!
//! GPUI 0.3.16 draws no menu on Windows or Linux (`set_menus` only keeps the items there, for
//! an app that draws its own), so these items can't be reached there yet; Quit's shortcut
//! still works. F-S1 records it for V4.6.

use gpui::{App, Menu, MenuItem, actions};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts;

use crate::appearance;

actions!(
    kizuna,
    [
        /// Quit Kizuna.
        Quit,
        /// Show the open-source licences.
        OpenLicences,
    ]
);

/// The menu's own shortcuts, in the kit's registry (so the shortcut sheet and rebinding know
/// them).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<Quit>(
        "app.quit",
        "Quit Kizuna",
        "General",
        "secondary-q",
        None,
    )]
}

/// Binds the menu's actions and shows it.
pub fn install(cx: &mut App) {
    shortcuts::register(cx, shortcuts());
    shortcuts::apply(cx);
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
    cx.on_action(|_: &OpenLicences, cx: &mut App| crate::licences::open(cx));
    refresh(cx);
}

/// Shows the menu as things are now (the appearance's checks).
pub fn refresh(cx: &mut App) {
    let app = Menu::new("Kizuna").items([
        MenuItem::action(crate::licences::TITLE, OpenLicences),
        MenuItem::separator(),
        appearance::menu(cx),
        MenuItem::separator(),
        MenuItem::action("Quit Kizuna", Quit),
    ]);
    cx.set_menus(vec![app]);
}
