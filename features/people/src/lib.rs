//! People, live (S11; docs/04 §9.5 Account strip and Right panel, §9.7 Avatar and Presence,
//! §9.9 Presence picker and Profile popover, §9.10 the custom status editor; plan V4.4):
//!
//! - **The account strip** ([`AccountStrip`]): your avatar with the presence others see
//!   (offline while the app isn't connected), your name over your status. The avatar opens the
//!   **presence picker**: Online, Away, Do not disturb (for how long), Appear offline; Set a
//!   status…, Do not disturb schedule…, Settings, Sign out.
//! - **The custom status editor** ([`status`]): an emoji button, the text, "Clear after", the
//!   suggestions; Save, Clear status, Cancel.
//! - **The profile popover** ([`card`]), from a name or an avatar, and **the full profile**
//!   ([`FullProfile`]) in the right panel.
//! - **The member list** ([`MembersPanel`]) in the right panel: grouped by role, online first,
//!   a page at a time, found by name, live.
//!
//! The shell makes one [`PeopleHost`] (it holds the popover and the status editor, and says
//! what the shell should do through [`PeopleEvent`]) and hands it to the strip and the panels.
//! Presence is watched by each part for itself (`IdentityIntent::WatchPresenceFor`), so the
//! parts come and go independently.
//!
//! **Keys.** The picker and the popover are the kit's menu and popover (arrows, Esc, Tab past
//! the ends). The member list: Tab reaches the find field, then the list (one stop: ↑ ↓ Page Up
//! Page Down Home End; Enter opens the person's profile); ↓ in the field moves to the list.
//!
//! "Message" (S8's direct messages) and the do not disturb schedule (S10's dialog) answer
//! through [`Offers`]. Not built here yet (F-S11 in docs/CLIENT-WORK.md): Settings (S17);
//! sending your presence choice again when a connection opens; opening a profile from the
//! keyboard on a message.

mod card;
mod clock;
mod full;
mod host;
mod member_rows;
mod members;
mod members_keys;
pub mod status;
mod strip;
mod words;

pub use card::ProfileCard;
pub use clock::{Clock, ZoneOffset, set_clock};
pub use full::{FullProfile, FullProfileEvent};
pub use host::{Offers, PeopleEvent, PeopleHost};
pub use members::{MembersEvent, MembersPanel};
pub use strip::AccountStrip;

use gpui::actions;
use kizuna_client_core::backend::PresenceState;
use kizuna_ui_kit::avatar::Presence;

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The account strip.
    pub const STRIP_VIEW: &str = "account-strip";
    /// Your avatar at the foot of the rail, while the sidebar (and its strip) is hidden.
    pub const RAIL_ACCOUNT_VIEW: &str = "rail-account";
    /// The profile popover's content.
    pub const CARD_VIEW: &str = "profile-card";
    /// The full profile in the right panel.
    pub const PROFILE_VIEW: &str = "profile";
    /// The member list.
    pub const MEMBERS_VIEW: &str = "members";
    /// The status editor's form.
    pub const STATUS_VIEW: &str = "status-editor";
}

/// The member list's key context (its own ↑ ↓ Page Up Page Down Home End Enter).
pub const MEMBER_LIST: &str = "MemberList";

actions!(
    people,
    [
        /// The member list's current row: open its person's profile.
        OpenMember,
        /// Show or hide the open workspace's member list in the right panel (the channel
        /// header's Members button; the shell answers it).
        ToggleMembers,
    ]
);

/// The kit's presence for the contract's.
#[must_use]
pub const fn presence(state: PresenceState) -> Presence {
    match state {
        PresenceState::Online => Presence::Online,
        PresenceState::Idle => Presence::Idle,
        PresenceState::Dnd => Presence::DoNotDisturb,
        PresenceState::Offline | PresenceState::Unspecified => Presence::Offline,
    }
}

/// The member list's shortcuts: Enter opens the current member's profile (the arrows are the
/// kit's `SelectNext` and the rest, bound by the kit).
#[must_use]
pub fn shortcuts() -> Vec<kizuna_ui_kit::Shortcut> {
    vec![kizuna_ui_kit::Shortcut::new::<OpenMember>(
        "people.open-member",
        "Open the member's profile",
        "Members",
        "enter",
        Some(MEMBER_LIST),
    )]
}

/// Registers the member list's shortcuts with the app's and binds them (in the registry, so
/// the app applying its shortcuts again keeps them). Call once at startup, after the kit's
/// `init`.
pub fn init(cx: &mut gpui::App) {
    kizuna_ui_kit::shortcuts::register(cx, shortcuts());
    kizuna_ui_kit::shortcuts::apply(cx);
}
