//! Onboarding after the browser sign-in, live (work-list S19; docs/04 §9.10, §9.11; CLIENT-WORK
//! V4.12; catalog slices 3.1, 3.2 and 4.2). The logic is `kizuna_client_view::onboarding`'s
//! (plain Rust, tested without a window); this crate draws it from the kit and drives it with
//! the session. Each screen is an onboarding page (a `display` headline, one or two sentences,
//! the primary action full width); the app shows one at a time, fading between them.
//!
//! - [`UsernameScreen`]: Choose your username, once, right after a new account's first sign-in
//!   (the field starts at the server's proposal, the rules checklist ticks as people type, the
//!   server has the last word); then it is fixed.
//! - [`JoinScreen`]: Join by invite: a link or code, looked up before joining (the workspace,
//!   who invited you, how many members, until when), then Accept invite. Signed out, accepting
//!   asks for an account first ([`JoinEvent::Account`]: the app runs the browser sign-in and
//!   comes back to join).
//! - [`FirstRunScreen`]: Get started: choice cards for Create a workspace (S12's create form,
//!   which the app hands in: no feature depends on another), Join with an invite (the join
//!   screen) and Discover communities (Browse communities: the app opens S18's Discover, G73).
//!   On the onboarding page, Not now leads to the main view (G133), which shows the same page
//!   in its pane as Get started whenever the person has no workspace (G80).
//! - [`RulesStepView`]: the newcomer's rules step, in the composer's place while a screened
//!   workspace still waits for the person to agree to its rules (G26).
//! - An invite link opened from outside ([`JoinScreen::open_link`], D10, G78) fills the join
//!   screen's field and looks the invite up (or says it is another server's).
//!
//! The server picker and the sign-in itself are V2.1's, in the app. What is left: F-S19 in
//! docs/CLIENT-WORK.md.

mod clock;
mod first_run;
mod join;
mod join_view;
mod rules;
mod username;

pub use clock::{Clock, set_clock};
pub use first_run::{FirstRunEvent, FirstRunScreen};
pub use join::{JoinEvent, JoinScreen, Way};
pub use rules::{RulesEvent, RulesStepView};
pub use username::{UsernameEvent, UsernameScreen};

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// Choose your username.
    pub const USERNAME_VIEW: &str = "onboarding-username";
    /// Join by invite.
    pub const JOIN_VIEW: &str = "onboarding-join";
    /// Get started (the first run's cards).
    pub const FIRST_RUN_VIEW: &str = "onboarding-first-run";
    /// The newcomer's rules step, in the composer's place (G26).
    pub const RULES_VIEW: &str = "onboarding-rules";
}
