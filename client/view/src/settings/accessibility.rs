//! Settings → Accessibility (slice 3.6; docs/04 §8.8.4, §11.1; the sample's page): the switches
//! the person's preferences keep and every device follows.
//!
//! - **Reduce motion** follows the OS setting (the owner's decision): with the OS asking for
//!   it, it is on and can't be turned off here; otherwise it is the person's own choice, kept
//!   in their preferences (not set: off) and applied on this device (the host says which it
//!   shows: the synced one once loaded, else this device's).
//! - **Announce new messages**: on unless turned off.
//! - **Underline links** and **Always show focus rings**: off unless turned on, kept in the
//!   person's preferences and applied on this device as reduce motion is (the host says what
//!   it applies: the synced value once loaded, else this device's).

use kizuna_client_core::backend::{Preferences, PreferencesPatch};
use kizuna_client_engine::{Engine, Topic};

use super::words;
use crate::ViewModel;

/// What the accessibility page reads beyond the engine: the OS's own setting, and the
/// person's reduce motion, underline links and focus rings as this device applies them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccessibilityArgs {
    pub os_reduce_motion: bool,
    pub reduce_motion: bool,
    pub underline_links: bool,
    pub focus_rings: bool,
}

/// The accessibility page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessibilityModel {
    /// Reduce motion is on (the OS's or the person's).
    pub reduce_motion: bool,
    /// The OS asks for it: the switch is on and can't change here.
    pub reduce_motion_locked: bool,
    /// The line under it.
    pub reduce_motion_about: &'static str,
    pub announce: bool,
    /// Every link is underlined, not only links in running text.
    pub underline_links: bool,
    /// Focus rings show after a click too.
    pub focus_rings: bool,
}

impl ViewModel for AccessibilityModel {
    type Args = AccessibilityArgs;

    fn topics(_: &Engine, _: &Self::Args) -> Vec<Topic> {
        vec![Topic::Preferences]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let prefs = engine.settings().preferences();
        Self {
            reduce_motion: args.reduce_motion || args.os_reduce_motion,
            reduce_motion_locked: args.os_reduce_motion,
            reduce_motion_about: if args.os_reduce_motion {
                words::REDUCE_MOTION_OS
            } else {
                words::REDUCE_MOTION_ABOUT
            },
            announce: announce(prefs),
            underline_links: args.underline_links,
            focus_rings: args.focus_rings,
        }
    }
}

/// The person's own reduce motion (not set: off).
#[must_use]
pub fn reduce_motion(prefs: &Preferences) -> bool {
    prefs.reduce_motion.unwrap_or(false)
}

/// Whether new messages are announced (not set: yes).
#[must_use]
pub fn announce(prefs: &Preferences) -> bool {
    prefs.announce_new_messages.unwrap_or(true)
}

/// The change that turns reduce motion `on`.
#[must_use]
pub fn set_reduce_motion(on: bool) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.reduce_motion = Some(on);
    patch
}

/// The change that turns announcing new messages `on`.
#[must_use]
pub fn set_announce(on: bool) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.announce_new_messages = Some(on);
    patch
}

/// Whether every link is underlined (not set: no, only links in running text).
#[must_use]
pub fn underline_links(prefs: &Preferences) -> bool {
    prefs.underline_links.unwrap_or(false)
}

/// Whether focus rings show after a click too (not set: no, the keyboard's only).
#[must_use]
pub fn focus_rings(prefs: &Preferences) -> bool {
    prefs.focus_rings.unwrap_or(false)
}

/// The change that turns underlining every link `on`.
#[must_use]
pub fn set_underline_links(on: bool) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.underline_links = Some(on);
    patch
}

/// The change that turns always showing focus rings `on`.
#[must_use]
pub fn set_focus_rings(on: bool) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.focus_rings = Some(on);
    patch
}
