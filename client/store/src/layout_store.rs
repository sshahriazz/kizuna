//! The person's layout (slice 3.6): sidebar and panel widths, what is
//! collapsed, and personal sidebar sections, synced to every device they
//! use (the catalog's `LayoutState`).
//!
//! - It comes with the preferences (`identity.fetch_preferences` answers
//!   both) on every signed-in connection not resumed.
//! - A change made here shows at once ([`Layout::update`], by the
//!   contract's rules) and goes to the server; its answer (the layout now)
//!   is kept. A refused change goes back to what the server last said
//!   once nothing else of this device's is on its way.
//! - A change made on another device arrives whole
//!   (`identity.layout_updated`); the server's version decides which is
//!   newer.
//! - Signing out or in forgets it (the defaults show).

use std::collections::BTreeSet;

use kizuna_client_core::backend::{
    BackendError, CommandId, IdentityReply, LayoutPatch, LayoutState, Push, Reply,
};

/// The person's layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// What shows: the server's, with this device's changes on their way.
    shown: LayoutState,
    /// As the server last said.
    server: LayoutState,
    loaded: bool,
    /// This device's changes on their way.
    updating: BTreeSet<CommandId>,
}

impl Layout {
    /// The layout that shows now (the defaults until loaded).
    #[must_use]
    pub fn layout(&self) -> &LayoutState {
        &self.shown
    }

    /// The server has said at least once since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Changes of this device's on their way.
    #[must_use]
    pub fn updating(&self) -> bool {
        !self.updating.is_empty()
    }

    /// Applies `patch` here at once: `Ok(true)` if what shows changed (send
    /// it, then [`Layout::asked_update`]), `Ok(false)` if it was so already.
    ///
    /// # Errors
    /// The patch breaks a rule (the server's words); nothing changed.
    pub fn update(&mut self, patch: &LayoutPatch) -> Result<bool, &'static str> {
        let mut next = self.shown.clone();
        let changed = next.apply(patch)?;
        self.shown = next;
        Ok(changed)
    }

    /// Change `id` went.
    pub fn asked_update(&mut self, id: CommandId) {
        self.updating.insert(id);
    }

    /// Forgets it (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything shown
    /// changed (what shows, loaded, or a change on its way).
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        match result {
            // The preferences' fetch: the synced set, the layout with them.
            Ok(Reply::Identity(IdentityReply::Synced { layout, .. })) => {
                self.loaded = true;
                self.heard(layout);
            }
            _ if self.updating.remove(&id) => {
                if let Ok(Reply::Identity(IdentityReply::Layout(now))) = result {
                    self.heard(now);
                }
                // Refused: nothing changed at the server.
                self.settle();
            }
            _ => return false,
        }
        *self != before
    }

    /// Something the server pushed; true if what shows changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::LayoutUpdated(now) = push else {
            return false;
        };
        let before = self.shown.clone();
        self.heard(now);
        self.shown != before
    }

    /// The server said `now`: kept unless older than what it said before.
    fn heard(&mut self, now: &LayoutState) {
        if !self.server.newer_than(now) {
            self.server = now.clone();
        }
        self.settle();
    }

    /// Nothing of this device's on its way: the server's shows.
    fn settle(&mut self) {
        if self.updating.is_empty() {
            self.shown = self.server.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::layout::{BAD_WIDTH, SIDEBAR_MIN};
    use kizuna_client_core::backend::{ApiError, ErrorCode, Preferences};

    use super::*;

    fn width(sidebar: u32) -> LayoutPatch {
        let mut patch = LayoutPatch::default();
        patch.0.set = Some(at(sidebar, 0).0);
        patch
    }

    fn at(sidebar: u32, version: i64) -> LayoutState {
        let mut l = LayoutState::default();
        l.0.sidebar_width = Some(sidebar);
        l.0.version = version;
        l
    }

    fn synced(layout: LayoutState) -> Result<Reply, BackendError> {
        Ok(Reply::Identity(IdentityReply::Synced {
            preferences: Preferences::default(),
            layout,
        }))
    }

    #[test]
    fn it_comes_with_the_preferences_and_changes_show_at_once() {
        let mut l = Layout::default();
        assert!(!l.loaded());
        assert!(l.replied(1, &synced(at(240, 3))));
        assert!(l.loaded());
        assert_eq!(l.layout().sidebar_width, Some(240));

        assert_eq!(l.update(&width(300)), Ok(true));
        assert_eq!(l.update(&width(300)), Ok(false), "so already");
        assert_eq!(l.update(&width(SIDEBAR_MIN - 1)), Err(BAD_WIDTH));
        assert_eq!(l.layout().sidebar_width, Some(300), "nothing changed");
        l.asked_update(2);
        assert!(l.updating());
        // Another device's older change doesn't undo this one.
        assert!(!l.pushed(&Push::LayoutUpdated(at(250, 2))));
        assert!(l.replied(2, &Ok(Reply::Identity(IdentityReply::Layout(at(300, 4))))));
        assert!(!l.updating());
        assert_eq!(l.layout().version, 4);
        // A newer one does.
        assert!(l.pushed(&Push::LayoutUpdated(at(260, 5))));
        assert_eq!(l.layout().sidebar_width, Some(260));
    }

    #[test]
    fn a_refused_change_goes_back_to_the_server_s() {
        let mut l = Layout::default();
        l.replied(1, &synced(at(240, 3)));
        l.update(&width(300)).unwrap();
        l.asked_update(2);
        l.update(&width(320)).unwrap();
        l.asked_update(3);
        let refused: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Invalid, BAD_WIDTH).into());
        // One still on its way: what shows stays.
        assert!(l.replied(2, &refused), "one fewer on its way");
        assert_eq!(l.layout().sidebar_width, Some(320));
        assert!(l.replied(3, &refused));
        assert_eq!(l.layout().sidebar_width, Some(240));
        assert!(!l.replied(9, &Ok(Reply::Pong)), "not the layout's");
        l.clear();
        assert!(!l.loaded() && l.layout().sidebar_width.is_none());
    }
}
