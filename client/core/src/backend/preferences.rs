//! The person's preferences (slice 3.6; catalog entity `Preferences`):
//! appearance, accessibility and rebound shortcuts, one set per person,
//! synced to every device they use.
//!
//! The contract's message is kept whole ([`Preferences`] wraps it): its
//! fields, their rules ([`Preferences::apply`], the contract's
//! `apply_preferences`, the same on the server) and its defaults are the
//! contract's, never a copy that could drift.

use std::ops::Deref;

use kizuna_contract_identity::preferences as wire;

pub use wire::{
    BAD_CONTRAST, BAD_DENSITY, BAD_IDENTITY, BAD_MODE, BAD_SHORTCUT, BAD_TEXT_SIZE, Contrast,
    DEFAULT_IDENTITY, Density, Identity, Mode, TEXT_SIZE_MAX, TEXT_SIZE_MIN, TOO_MANY_SHORTCUTS,
};

/// The person's preferences as the server last said them (or as this
/// device just changed them, on their way). A field not set is the app's
/// default (an OS setting, where the app follows one); `version` is
/// bumped by the server on every change (0: never changed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preferences(pub wire::Preferences);

// The message has no floating-point field (enums, integers, booleans and a
// string map), so its equality is reflexive. A float added to the contract
// would make this wrong for NaN only.
impl Eq for Preferences {}

impl Deref for Preferences {
    type Target = wire::Preferences;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<wire::Preferences> for Preferences {
    fn from(message: wire::Preferences) -> Self {
        Self(message)
    }
}

/// A change to the preferences (`identity.update_preferences`): the fields
/// set in `set` change (each keybinding given is set), and the shortcuts
/// named in `reset_keybindings` go back to their defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreferencesPatch {
    pub set: Preferences,
    pub reset_keybindings: Vec<String>,
}

impl PreferencesPatch {
    /// The contract's request message.
    #[must_use]
    pub fn to_wire(&self) -> wire::UpdatePreferences {
        wire::UpdatePreferences {
            set: Some(self.set.0.clone()),
            reset_keybindings: self.reset_keybindings.clone(),
        }
    }
}

impl Preferences {
    /// Applies `patch` by the contract's rules: `Ok(true)` if something
    /// changed (the server bumps the version; this doesn't), `Ok(false)` if
    /// it was already so.
    ///
    /// # Errors
    /// Why the patch breaks a rule (the server's words); nothing changed.
    pub fn apply(&mut self, patch: &PreferencesPatch) -> Result<bool, &'static str> {
        wire::apply_preferences(&mut self.0, &patch.to_wire())
    }

    /// Changed by the server more recently than `other` (by version).
    #[must_use]
    pub fn newer_than(&self, other: &Self) -> bool {
        self.version > other.version
    }
}
