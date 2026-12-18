//! Settings → Accessibility (slice 3.6; docs/04 §8.8.4, §11.1; the sample's page): the switches
//! the person's preferences keep and every device follows.
//!
//! - **Reduce motion** follows the OS setting (the owner's decision): with the OS asking for
//!   it, it is on and can't be turned off here; otherwise it is the person's own choice, kept
//!   in their preferences (not set: off) and applied on this device (the host says which it
//!   shows: the synced one once loaded, else this device's).
//! - **Announce new messages**: on unless turned off.

use kizuna_client_core::backend::{Preferences, PreferencesPatch};
use kizuna_client_engine::{Engine, Topic};

use super::words;
use crate::ViewModel;

/// What the accessibility page reads beyond the engine: the OS's own setting, and the
/// person's reduce motion as this device applies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessibilityArgs {
    pub os_reduce_motion: bool,
    pub reduce_motion: bool,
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
