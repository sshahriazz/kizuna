//! Settings (S17; docs/04 §0 *Preferences*, §9.4 *Side navigation (settings)* and *Setting
//! row*, §11.1; the sample's settings pages): which pages there are and their order
//! ([`Page`]), the person's sessions ([`SessionsModel`]), their security activity
//! ([`SecurityModel`]), their profile ([`ProfileModel`]) and the time zones it offers
//! ([`zones`]), their data requests and whether their account can be deleted
//! ([`PrivacyModel`]), the accessibility switches the server keeps ([`AccessibilityModel`]),
//! and the words ([`words`]).
//!
//! Appearance and keybindings are the host's to read (the kit holds the theme and the shortcut
//! registry); [`appearance`] gives their options and words.

pub mod accessibility;
pub mod appearance;
pub mod privacy;
pub mod profile;
pub mod security;
pub mod sessions;
pub mod words;
pub mod zones;

pub use accessibility::{AccessibilityArgs, AccessibilityModel};
pub use privacy::{Erasure, Export, PrivacyArgs, PrivacyModel};
pub use profile::ProfileModel;
pub use security::{SecurityArgs, SecurityModel, SecurityRow};
pub use sessions::{SessionRow, SessionsArgs, SessionsModel};

/// What a list page shows while it isn't a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loading {
    /// The first answer is on its way.
    Loading,
    /// It failed: the words, and Try again.
    Failed,
    /// The rows (maybe none).
    Ready,
}

/// A settings page, in the side navigation's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Profile,
    Sessions,
    Security,
    Privacy,
    Notifications,
    Appearance,
    Accessibility,
    Keybindings,
    About,
}

/// The side navigation's groups, each with its pages, in order.
pub const GROUPS: [(&str, &[Page]); 3] = [
    (
        words::GROUP_ACCOUNT,
        &[Page::Profile, Page::Sessions, Page::Security, Page::Privacy],
    ),
    (
        words::GROUP_PREFERENCES,
        &[
            Page::Notifications,
            Page::Appearance,
            Page::Accessibility,
            Page::Keybindings,
        ],
    ),
    (words::GROUP_APP, &[Page::About]),
];

impl Page {
    /// Every page, in order.
    pub const ALL: [Self; 9] = [
        Self::Profile,
        Self::Sessions,
        Self::Security,
        Self::Privacy,
        Self::Notifications,
        Self::Appearance,
        Self::Accessibility,
        Self::Keybindings,
        Self::About,
    ];

    /// Its title: the nav row's label and the page's heading.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Profile => words::PROFILE,
            Self::Sessions => words::SESSIONS,
            Self::Security => words::SECURITY,
            Self::Privacy => words::PRIVACY,
            Self::Notifications => words::NOTIFICATIONS,
            Self::Appearance => words::APPEARANCE,
            Self::Accessibility => words::ACCESSIBILITY,
            Self::Keybindings => words::KEYBINDINGS,
            Self::About => words::ABOUT,
        }
    }

    /// The line under its heading.
    #[must_use]
    pub const fn intro(self) -> &'static str {
        match self {
            Self::Profile => words::PROFILE_INTRO,
            Self::Sessions => words::SESSIONS_INTRO,
            Self::Security => words::SECURITY_INTRO,
            Self::Privacy => words::PRIVACY_INTRO,
            Self::Notifications => words::NOTIFICATIONS_INTRO,
            Self::Appearance => words::APPEARANCE_INTRO,
            Self::Accessibility => words::ACCESSIBILITY_INTRO,
            Self::Keybindings => words::KEYBINDINGS_INTRO,
            Self::About => words::ABOUT_INTRO,
        }
    }

    /// Its id, for element ids and tests ("sessions").
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Sessions => "sessions",
            Self::Security => "security",
            Self::Privacy => "privacy",
            Self::Notifications => "notifications",
            Self::Appearance => "appearance",
            Self::Accessibility => "accessibility",
            Self::Keybindings => "keybindings",
            Self::About => "about",
        }
    }

    /// Where it is in [`Page::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|p| *p == self)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
