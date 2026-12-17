//! The app menu, in macOS's menu bar: the open-source licences, the appearance switch until
//! Settings exists (S17), Sign Out until the account menu exists (S11; the sidebar's account
//! strip has a Sign out button on every platform, and the main pane's shows where no screen is
//! built), and Quit. Rebuilt whenever a checked item changes
//! ([`refresh`]).
//!
//! **Not in docs/04 yet:** "Sign Out", docs/04's "Sign out" (the presence picker's row) in
//! macOS's title case for menu items.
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
        /// Sign out (the main window handles it, when someone is signed in).
        SignOut,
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
        MenuItem::action("Sign Out", SignOut),
        MenuItem::separator(),
        MenuItem::action("Quit Kizuna", Quit),
    ]);
    cx.set_menus(vec![app]);
}
