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

/// The person's preferences (the catalog's `Preferences`) as the server
/// last said them (or as this device just changed them, on their way).
/// A field not set is the app's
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
/// named in `reset_keybindings` go back to their defaults, and with
/// `reset_text_size` the text size goes back to the default (⌘0: the OS
/// size where it has one for apps).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreferencesPatch {
    pub set: Preferences,
    pub reset_keybindings: Vec<String>,
    pub reset_text_size: bool,
}

impl PreferencesPatch {
    /// The contract's request message.
    #[must_use]
    pub fn to_wire(&self) -> wire::UpdatePreferences {
        wire::UpdatePreferences {
            set: Some(self.set.0.clone()),
            reset_keybindings: self.reset_keybindings.clone(),
            reset_text_size: self.reset_text_size,
        }
    }

    /// This change, then `newer`, as one change: what applying both in
    /// turn does (`newer`'s fields over these; its shortcuts over these,
    /// and those it resets dropped from these). A change goes with every
    /// earlier one not confirmed yet, so one superseded while it waits to
    /// go again is never lost (C17).
    #[must_use]
    pub fn then(&self, newer: &Self) -> Self {
        let mut set = self.set.0.clone();
        let mut keybindings = std::mem::take(&mut set.keybindings);
        // `newer`'s fields, by the contract's own rules; its shortcuts
        // below, so nothing here can be too many.
        let mut fields = newer.set.0.clone();
        fields.keybindings.clear();
        let fields = wire::UpdatePreferences {
            set: Some(fields),
            reset_keybindings: Vec::new(),
            reset_text_size: newer.reset_text_size,
        };
        if wire::apply_preferences(&mut set, &fields).is_err() {
            // Never: `newer` was checked when it was made. It alone.
            return newer.clone();
        }
        for id in &newer.reset_keybindings {
            keybindings.remove(id);
        }
        keybindings.extend(newer.set.keybindings.clone());
        set.keybindings = keybindings;
        let mut reset_keybindings = self.reset_keybindings.clone();
        for id in &newer.reset_keybindings {
            if !reset_keybindings.contains(id) {
                reset_keybindings.push(id.clone());
            }
        }
        // A size set after a reset stands alone; a reset after a size
        // takes the size away (`apply_preferences` cleared it above).
        let reset_text_size =
            (self.reset_text_size || newer.reset_text_size) && set.text_size_percent.is_none();
        Self {
            set: Preferences(set),
            reset_keybindings,
            reset_text_size,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(edit: impl FnOnce(&mut PreferencesPatch)) -> PreferencesPatch {
        let mut p = PreferencesPatch::default();
        edit(&mut p);
        p
    }

    /// Applies `older` then `newer` in turn, and `older.then(newer)` at
    /// once, from the same start: the same.
    fn same_as_in_turn(older: &PreferencesPatch, newer: &PreferencesPatch) -> Preferences {
        let mut start = Preferences::default();
        start
            .0
            .keybindings
            .insert("app.search".into(), "secondary-k".into());
        let mut in_turn = start.clone();
        in_turn.apply(older).unwrap();
        in_turn.apply(newer).unwrap();
        let mut at_once = start;
        at_once.apply(&older.then(newer)).unwrap();
        assert_eq!(at_once, in_turn);
        at_once
    }

    #[test]
    fn a_change_then_another_keeps_both_and_the_newer_wins() {
        let compact = patch(|p| p.set.0.density = Some(Density::Compact.into()));
        let size = patch(|p| p.set.0.text_size_percent = Some(120));
        let both = same_as_in_turn(&compact, &size);
        assert_eq!(
            (both.density(), both.text_size_percent),
            (Density::Compact, Some(120))
        );
        let comfortable = patch(|p| p.set.0.density = Some(Density::Comfortable.into()));
        assert_eq!(
            same_as_in_turn(&compact, &comfortable).density(),
            Density::Comfortable
        );
    }

    #[test]
    fn the_text_size_set_then_reset_and_reset_then_set() {
        let size = patch(|p| p.set.0.text_size_percent = Some(120));
        let reset = patch(|p| p.reset_text_size = true);
        assert_eq!(same_as_in_turn(&size, &reset).text_size_percent, None);
        assert!(size.then(&reset).reset_text_size);
        assert_eq!(same_as_in_turn(&reset, &size).text_size_percent, Some(120));
        assert!(!reset.then(&size).reset_text_size, "not with a size set");
    }

    #[test]
    fn shortcuts_set_then_reset_and_reset_then_set() {
        let set = patch(|p| {
            p.set
                .0
                .keybindings
                .insert("app.search".into(), "secondary-j".into());
        });
        let reset = patch(|p| p.reset_keybindings.push("app.search".into()));
        let gone = same_as_in_turn(&set, &reset);
        assert!(!gone.keybindings.contains_key("app.search"));
        let back = same_as_in_turn(&reset, &set);
        assert_eq!(
            back.keybindings.get("app.search").map(String::as_str),
            Some("secondary-j")
        );
    }
}
