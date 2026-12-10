//! The person's layout (slice 3.6; the catalog's `LayoutState`): pane
//! widths, what is collapsed and the personal sidebar sections (5.5),
//! synced to every device they use. Window position and size stay on the
//! device.
//!
//! As with the preferences, the contract's messages are kept whole
//! ([`LayoutState`], [`LayoutPatch`]): their fields and the rule a change
//! follows ([`LayoutState::apply`], the contract's `apply_layout`, the
//! same on the server) are the contract's.

use std::ops::Deref;

use kizuna_contract_identity::preferences as wire;

pub use wire::{BAD_CATEGORY, BAD_WIDTH, PANEL_MAX, PANEL_MIN, SIDEBAR_MAX, SIDEBAR_MIN};

/// The person's layout (the catalog's `LayoutState`) as the server last
/// said it, or as this device just changed it. A field not set is the
/// app's default; `version` is bumped by the server on every change (0:
/// never changed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutState(pub wire::LayoutState);

// No floating-point field (integers, booleans, bytes and strings), so
// equality is reflexive.
impl Eq for LayoutState {}

impl Deref for LayoutState {
    type Target = wire::LayoutState;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl LayoutState {
    /// Applies `patch` by the contract's rules: `Ok(true)` if something
    /// changed (the server bumps the version; this doesn't).
    ///
    /// # Errors
    /// Why the patch breaks a rule (the server's words); nothing changed.
    pub fn apply(&mut self, patch: &LayoutPatch) -> Result<bool, &'static str> {
        wire::apply_layout(&mut self.0, &patch.0)
    }

    /// Changed by the server more recently than `other` (by version).
    #[must_use]
    pub fn newer_than(&self, other: &Self) -> bool {
        self.version > other.version
    }
}

/// A change to the layout (`identity.update_layout`): the fields set in
/// `set` change, categories are collapsed and expanded by id (so two
/// devices don't undo each other), and sections change one step at a time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutPatch(pub wire::UpdateLayout);

// As `LayoutState`: no floating-point field.
impl Eq for LayoutPatch {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_applies_by_the_contract_s_rules() {
        let mut layout = LayoutState::default();
        let mut wider = LayoutPatch::default();
        wider.0.set = Some(wire::LayoutState {
            sidebar_width: Some(SIDEBAR_MIN + 10),
            ..wire::LayoutState::default()
        });
        assert_eq!(layout.apply(&wider), Ok(true));
        assert_eq!(layout.sidebar_width, Some(SIDEBAR_MIN + 10));
        assert_eq!(layout.apply(&wider), Ok(false), "already so");
        let mut too_wide = LayoutPatch::default();
        too_wide.0.set = Some(wire::LayoutState {
            sidebar_width: Some(SIDEBAR_MAX + 1),
            ..wire::LayoutState::default()
        });
        assert_eq!(layout.apply(&too_wide), Err(BAD_WIDTH));
        assert_eq!(layout.sidebar_width, Some(SIDEBAR_MIN + 10), "unchanged");
        let mut newer = layout.clone();
        newer.0.version = 2;
        assert!(newer.newer_than(&layout) && !layout.newer_than(&newer));
    }
}
