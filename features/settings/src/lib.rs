//! Settings, live (work-list S17; docs/04 §0 *Preferences*, §9.4 *Side navigation (settings)*
//! and *Setting row*, §11.1, §11.2; CLIENT-WORK V4.10, catalog 3.3, 3.5–3.7, 14.1 and 14.2),
//! built from the settings view models (`kizuna_client_view::settings`) and drawn from the kit.
//!
//! - [`SettingsScreen`]: Settings in place of the sidebar and the main pane (⌘,, the presence
//!   picker's Settings, the app menu). The side navigation: Back (Esc) first, then the pages
//!   under their groups (↑ ↓ Home End between them, one Tab stop). Each page is its own view
//!   in the main pane's region, so F6 moves between the navigation and the page:
//!   - **Profile:** your picture (made square and small here, then uploaded), display name,
//!     username (fixed, with Copy), pronouns, title and time zone; Save keeps what changed.
//!   - **Sessions and devices:** where you're signed in, this device first; Revoke one, or sign
//!     out everywhere else, each after a question. Sessions end after 90 days without use and
//!     a year at most (the owner's limits, said on the page).
//!   - **Security activity:** the last 90 days of sign-ins, failed sign-ins, method changes,
//!     new devices, ended sessions and data requests, filtered by kind, with the device and
//!     the city; "This wasn't me" says what to do.
//!   - **Privacy:** export my data (asked for, prepared, downloaded into a file you choose,
//!     with a bar and "X of Y" as it goes),
//!     consents (coming soon), delete my account (typed confirmation, 30 days to undo; refused
//!     while you own workspaces others are in, naming them and what to do first).
//!   - **Notifications:** S10's settings (with the email digest), handed in by the host.
//!   - **Appearance:** the identity picker (each identity's live sample in its choice card),
//!     mode, contrast, density and text size; applied at once and synced (⌘0 too).
//!   - **Accessibility:** reduce motion (following the OS), announce new messages; animate
//!     emoji and always-shown focus rings coming soon; links always underlined.
//!   - **Keybindings:** every shortcut in the kit's registry, found by a filter; Change records
//!     the next keys (one, or a sequence of two), Reset puts one back; each change is heard;
//!     synced.
//!   - **About Kizuna:** the version, the open-source licences, and DB-IP's attribution.
//! - [`appearance`]: the preferences this device keeps and the account syncs (moved from the
//!   app's menu switch).
//!
//! Not built here yet (F-S17 in docs/CLIENT-WORKLIST.md).

pub mod appearance;
mod clock;
mod nav;
mod pages;
mod screen;

use gpui::{App, actions};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts;

pub use clock::{Clock, set_clock};
pub use kizuna_client_view::settings::Page;
pub use pages::{OffsetIn, Zones};
pub use screen::{Hosts, NotificationsPage, SettingsEvent, SettingsScreen};

actions!(
    settings,
    [
        /// Open Settings (⌘,).
        OpenSettings
    ]
);

/// Settings' shortcut id ([`OpenSettings`]).
pub const OPEN_SETTINGS: &str = "settings.open";

/// Settings' shortcuts, in the kit's registry (so the shortcut sheet and rebinding know them).
/// docs/04 §11's core set: ⌘, settings.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<OpenSettings>(
        OPEN_SETTINGS,
        "Settings",
        "Moving around",
        "secondary-,",
        None,
    )]
}

/// Registers and binds Settings' shortcuts, and sends ⌘+ and ⌘− to the person's preferences
/// (after the kit's init: the last global handler of an action wins). The host handles
/// [`OpenSettings`] (it knows where Settings goes).
pub fn init(cx: &mut App) {
    shortcuts::register(cx, shortcuts());
    shortcuts::apply(cx);
    appearance::sync::follow_text_size(cx);
}

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The screen: the navigation and the page side by side.
    pub const SCREEN_VIEW: &str = "settings";
    /// The side navigation.
    pub const NAV_VIEW: &str = "settings-nav";
    /// Sessions and devices.
    pub const SESSIONS_VIEW: &str = "settings-sessions";
    /// Security activity.
    pub const SECURITY_VIEW: &str = "settings-security";
    /// Privacy.
    pub const PRIVACY_VIEW: &str = "settings-privacy";
    /// Appearance.
    pub const APPEARANCE_VIEW: &str = "settings-appearance";
    /// Accessibility.
    pub const ACCESSIBILITY_VIEW: &str = "settings-accessibility";
    /// Keybindings.
    pub const KEYBINDINGS_VIEW: &str = "settings-keybindings";
    /// Profile.
    pub const PROFILE_VIEW: &str = "settings-profile";
    /// Notifications and About (no topic of their own).
    pub const PLAIN_VIEW: &str = "settings-page";
}
