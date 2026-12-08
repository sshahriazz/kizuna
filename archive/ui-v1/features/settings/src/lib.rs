//! User settings (slice 1.10, §6.3 "Settings: user"): a full-window page
//! over the shell ([`SettingsPage`]), opened with ⌘, (the shell binds it).
//!
//! The page has a heading with **Close settings**, a navigation list on the
//! left and the chosen page on the right:
//!
//! - **Profile** ([`profile`]): name, pronouns, title, time zone, picture.
//! - **Sessions and devices** ([`sessions`]): where you're signed in;
//!   revoke one, or all but this device.
//! - **Notifications** ([`notifications`]): desktop alerts, sounds, what
//!   to be told about, per-channel overrides, the email digest.
//! - **Appearance** ([`appearance`]): theme, density, text size.
//! - **Accessibility** ([`accessibility`]): motion, focus rings, links,
//!   contrast, announcements.
//! - **Keybindings** ([`keybindings`]): every shortcut in the registry,
//!   rebindable.
//! - **Privacy** ([`privacy`]): export your data, consents, delete your
//!   account.
//! - **Security activity** ([`security`]): what happened to your account.
//!
//! **Keys.** The navigation is one tab stop: ↑ ↓ Home End move and show
//! the page as they go; Enter (or Space) goes into the page. Tab moves on
//! through the page's controls; Shift-Tab back to the navigation and Close.
//! Esc closes the settings (unless something inside, such as a menu or a
//! dialog, uses it first).
//!
//! Settings the UI kit applies itself (theme, text size, reduce motion,
//! contrast, shortcuts) change at once through the kit; the others are kept
//! here ([`choices`]) for the app to follow.

pub mod accessibility;
pub mod appearance;
mod common;
pub mod keybindings;
pub mod mock;
pub mod notifications;
mod page;
pub mod privacy;
pub mod profile;
pub mod security;
pub mod sessions;

pub use page::{SettingsEvent, SettingsPage};

use gpui::{App, Global};
use kizuna_ui_kit::screen::{Place, ScreenInfo};

const AREA: &str = "Settings: user";

/// This crate's parts of the inventory (§6.3 "Settings: user"), in the
/// order of the page's navigation.
pub const SCREENS: [ScreenInfo; 8] = [
    ScreenInfo {
        id: "settings.profile",
        name: "Profile",
        area: AREA,
        place: Place::Page,
        covers: &["Profile"],
        path: "⌘, → Profile",
    },
    ScreenInfo {
        id: "settings.sessions",
        name: "Sessions and devices",
        area: AREA,
        place: Place::Page,
        covers: &["Sessions and devices", "Sessions and devices › revoke"],
        path: "⌘, → Sessions and devices",
    },
    ScreenInfo {
        id: "settings.notifications",
        name: "Notifications",
        area: AREA,
        place: Place::Page,
        covers: &["Notifications"],
        path: "⌘, → Notifications",
    },
    ScreenInfo {
        id: "settings.appearance",
        name: "Appearance",
        area: AREA,
        place: Place::Page,
        covers: &[
            "Appearance",
            "Appearance › theme",
            "Appearance › density",
            "Appearance › font size",
        ],
        path: "⌘, → Appearance",
    },
    ScreenInfo {
        id: "settings.accessibility",
        name: "Accessibility",
        area: AREA,
        place: Place::Page,
        covers: &["Accessibility"],
        path: "⌘, → Accessibility",
    },
    ScreenInfo {
        id: "settings.keybindings",
        name: "Keybindings",
        area: AREA,
        place: Place::Page,
        covers: &["Keybindings"],
        path: "⌘, → Keybindings",
    },
    ScreenInfo {
        id: "settings.privacy",
        name: "Privacy",
        area: AREA,
        place: Place::Page,
        covers: &[
            "Privacy",
            "Privacy › export my data",
            "Privacy › delete my account",
            "Privacy › consents",
        ],
        path: "⌘, → Privacy",
    },
    ScreenInfo {
        id: "settings.security",
        name: "Security activity",
        area: AREA,
        place: Place::Page,
        covers: &["Security activity"],
        path: "⌘, → Security activity",
    },
];

/// How much fits on screen (§6 of the design language).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub const ALL: [Self; 2] = [Self::Comfortable, Self::Compact];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
        }
    }
}

/// The choices the UI kit has no switch for yet: the app reads them here.
/// (Theme, text size, reduce motion and contrast go to the kit directly.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    pub density: Density,
    /// Show the focus ring on pointer focus too, not only from the keyboard.
    pub focus_rings: bool,
    pub underline_links: bool,
    /// Screen readers read new messages in the open conversation aloud.
    pub announce_messages: bool,
    /// Reduce motion on top of the OS setting.
    pub reduce_motion: bool,
    /// Increase contrast on top of the OS setting.
    pub increase_contrast: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            density: Density::Comfortable,
            focus_rings: false,
            underline_links: false,
            announce_messages: true,
            reduce_motion: false,
            increase_contrast: false,
        }
    }
}

impl Global for Choices {}

/// The choices in effect.
#[must_use]
pub fn choices(cx: &App) -> Choices {
    cx.try_global::<Choices>().copied().unwrap_or_default()
}

/// Changes the choices and redraws every window.
pub fn set_choices(f: impl FnOnce(&mut Choices), cx: &mut App) {
    let mut c = choices(cx);
    f(&mut c);
    cx.set_global(c);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests;
