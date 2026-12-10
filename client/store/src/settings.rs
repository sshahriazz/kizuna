//! The person's preferences (slice 3.6): appearance, accessibility and
//! rebound shortcuts, synced to every device they use.
//!
//! - Fetched (`identity.fetch_preferences`) on every signed-in connection
//!   not resumed (its answer carries the layout too: the layout store's).
//! - A change made here shows at once ([`Settings::update`], by the
//!   contract's rules) and goes to the server; its answer (all of them,
//!   now) is kept. A refused change goes back to what the server last
//!   said. Each change goes with the earlier ones not confirmed yet
//!   ([`Settings::to_send`]), so one that fails and is superseded while
//!   it waits to go again is never lost (C17).
//! - A change made on another device arrives whole
//!   (`identity.preferences_updated`); the server's version decides which
//!   is newer.
//! - Signing out or in forgets them (the defaults show).

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, CommandId, IdentityReply, Preferences, PreferencesPatch, Push, Reply,
};

/// The person's preferences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// What shows: the server's, with this device's changes on their way.
    shown: Preferences,
    /// As the server last said.
    server: Preferences,
    loaded: bool,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed.
    error: Option<String>,
    /// This device's changes on their way, each as it went (with the
    /// earlier ones not confirmed then).
    updating: BTreeMap<CommandId, PreferencesPatch>,
    /// The last change asked (each replaces what it sets: only the latest
    /// may go again).
    latest: Option<CommandId>,
}

impl Settings {
    /// The preferences that show now (the defaults until loaded).
    #[must_use]
    pub fn preferences(&self) -> &Preferences {
        &self.shown
    }

    /// The server has answered at least once since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Asked, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Changes of this device's on their way.
    #[must_use]
    pub fn updating(&self) -> bool {
        !self.updating.is_empty()
    }

    /// Fetch `id` went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId) -> bool {
        self.fetching.replace(id).is_none()
    }

    /// Applies `patch` here at once: `Ok(true)` if what shows changed
    /// (send it, then [`Settings::asked_update`]), `Ok(false)` if it was so
    /// already.
    ///
    /// # Errors
    /// The patch breaks a rule (the server's words); nothing changed.
    pub fn update(&mut self, patch: &PreferencesPatch) -> Result<bool, &'static str> {
        self.shown.apply(patch)
    }

    /// The changes on their way not confirmed yet: what
    /// [`Settings::to_send`] folds in now.
    #[must_use]
    pub fn unconfirmed(&self) -> Vec<CommandId> {
        self.updating.keys().copied().collect()
    }

    /// What goes for `patch` (after [`Settings::update`]): it, after
    /// every change on its way not confirmed yet, as one change.
    #[must_use]
    pub fn to_send(&self, patch: &PreferencesPatch) -> PreferencesPatch {
        let mut earlier = self.updating.values();
        let Some(first) = earlier.next() else {
            return patch.clone();
        };
        earlier
            .fold(first.clone(), |sum, next| sum.then(next))
            .then(patch)
    }

    /// Change `id` went as `sent` ([`Settings::to_send`]).
    pub fn asked_update(&mut self, id: CommandId, sent: PreferencesPatch) {
        self.updating.insert(id, sent);
        self.latest = Some(id);
    }

    /// Change `id` is on its way and no change was asked after it: sent
    /// again, it undoes nothing newer.
    #[must_use]
    pub fn is_latest_update(&self, id: CommandId) -> bool {
        self.latest == Some(id) && self.updating.contains_key(&id)
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything shown
    /// changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        if self.fetching == Some(id) {
            self.fetching = None;
            match result {
                Ok(Reply::Identity(IdentityReply::Synced { preferences: p, .. })) => {
                    self.heard(p);
                    self.loaded = true;
                    self.error = None;
                }
                Ok(_) => self.error = Some(BackendError::NotUnderstood.message().to_owned()),
                Err(e) => self.error = Some(e.message().to_owned()),
            }
        } else if self.updating.remove(&id).is_some() {
            if let Ok(Reply::Identity(IdentityReply::Preferences(p))) = result {
                // It carried the changes before it: confirmed too.
                self.updating.retain(|earlier, _| *earlier > id);
                self.heard(p);
            }
            // Refused: nothing changed at the server; once nothing else
            // is on its way, what it last said shows again.
            self.settle();
        } else {
            return false;
        }
        *self != before
    }

    /// Something the server pushed; true if what shows changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::PreferencesUpdated(p) = push else {
            return false;
        };
        let before = self.shown.clone();
        self.heard(p);
        self.shown != before
    }

    /// The server said `p`: kept unless older than what it said before.
    fn heard(&mut self, p: &Preferences) {
        if !self.server.newer_than(p) {
            self.server = p.clone();
        }
        self.settle();
    }

    /// Nothing of this device's on its way: the server's show.
    fn settle(&mut self) {
        if self.updating.is_empty() {
            self.shown = self.server.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::preferences::{BAD_TEXT_SIZE, Density};
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;

    fn prefs(density: Density, version: i64) -> Preferences {
        let mut p = Preferences::default();
        p.0.density = Some(density.into());
        p.0.version = version;
        p
    }

    fn answer(p: &Preferences) -> Result<Reply, BackendError> {
        Ok(Reply::Identity(IdentityReply::Preferences(p.clone())))
    }

    /// The fetch's answer: the synced set.
    fn synced(p: &Preferences) -> Result<Reply, BackendError> {
        Ok(Reply::Identity(IdentityReply::Synced {
            preferences: p.clone(),
            layout: kizuna_client_core::backend::LayoutState::default(),
        }))
    }

    fn compact() -> PreferencesPatch {
        let mut patch = PreferencesPatch::default();
        patch.set.0.density = Some(Density::Compact.into());
        patch
    }

    #[test]
    fn a_change_shows_at_once_and_the_answer_is_kept() {
        let mut s = Settings::default();
        assert!(s.asked(1));
        assert!(s.replied(1, &synced(&prefs(Density::Comfortable, 3))));
        assert!(s.loaded());
        assert_eq!(s.update(&compact()), Ok(true));
        assert_eq!(s.preferences().density(), Density::Compact);
        assert_eq!(s.update(&compact()), Ok(false), "already so");
        assert_eq!(s.to_send(&compact()), compact(), "nothing before it");
        s.asked_update(2, compact());
        assert!(s.updating());
        // The server's answer: the same, with its version.
        assert!(s.replied(2, &answer(&prefs(Density::Compact, 4))));
        assert_eq!(s.preferences(), &prefs(Density::Compact, 4));
        assert!(!s.updating());
    }

    #[test]
    fn a_refused_change_goes_back_and_a_broken_rule_never_goes() {
        let mut s = Settings::default();
        s.asked(1);
        s.replied(1, &synced(&prefs(Density::Comfortable, 3)));
        s.update(&compact()).unwrap();
        s.asked_update(2, compact());
        let refused = Err(BackendError::Api(ApiError::new(
            ErrorCode::Unavailable,
            "no",
        )));
        assert!(s.replied(2, &refused));
        assert_eq!(s.preferences(), &prefs(Density::Comfortable, 3));

        let mut huge = PreferencesPatch::default();
        huge.set.0.text_size_percent = Some(400);
        assert_eq!(s.update(&huge), Err(BAD_TEXT_SIZE));
        assert_eq!(s.preferences(), &prefs(Density::Comfortable, 3));
    }

    #[test]
    fn another_device_s_change_arrives_whole_unless_older() {
        let mut s = Settings::default();
        s.asked(1);
        s.replied(1, &synced(&prefs(Density::Comfortable, 3)));
        let newer = Push::PreferencesUpdated(prefs(Density::Compact, 5));
        assert!(s.pushed(&newer));
        assert!(!s.pushed(&Push::PreferencesUpdated(prefs(Density::Comfortable, 4))));
        assert_eq!(s.preferences(), &prefs(Density::Compact, 5));
        // While a change of this device's is on its way, it keeps showing.
        let mut patch = PreferencesPatch::default();
        patch.set.0.text_size_percent = Some(120);
        s.update(&patch).unwrap();
        s.asked_update(2, patch);
        assert!(!s.pushed(&Push::PreferencesUpdated(prefs(Density::Compact, 6))));
        assert_eq!(s.preferences().text_size_percent, Some(120));
    }

    /// C17: only the last change asked may go again (an older one would
    /// undo it), and only while it is on its way.
    #[test]
    fn only_the_latest_change_on_its_way_is_the_latest() {
        let mut s = Settings::default();
        assert!(!s.is_latest_update(1));
        s.asked_update(1, compact());
        assert!(s.is_latest_update(1));
        s.asked_update(2, compact());
        assert!(!s.is_latest_update(1) && s.is_latest_update(2));
        s.replied(2, &answer(&prefs(Density::Compact, 4)));
        assert!(!s.is_latest_update(2), "answered");
        assert!(!s.is_latest_update(1), "still superseded");
    }

    /// C17: a change goes with those not confirmed before it; an answer
    /// confirms it and those it carried, and a failure only itself.
    #[test]
    fn a_change_goes_with_those_not_confirmed_yet() {
        let mut s = Settings::default();
        s.asked(1);
        s.replied(1, &synced(&prefs(Density::Comfortable, 3)));
        s.update(&compact()).unwrap();
        s.asked_update(2, compact());
        let mut size = PreferencesPatch::default();
        size.set.0.text_size_percent = Some(120);
        s.update(&size).unwrap();
        let both = s.to_send(&size);
        assert_eq!(
            (both.set.density(), both.set.text_size_percent),
            (Density::Compact, Some(120))
        );
        assert_eq!(s.unconfirmed(), [2]);
        s.asked_update(3, both.clone());
        let failed = Err(BackendError::Api(ApiError::new(ErrorCode::Internal, "no")));
        s.replied(2, &failed);
        assert_eq!(s.to_send(&size), both, "3 still carries the first");
        assert_eq!(s.preferences().density(), Density::Compact, "on its way");
        let mut done = prefs(Density::Compact, 4);
        done.0.text_size_percent = Some(120);
        assert!(s.replied(3, &answer(&done)));
        assert!(!s.updating());
        assert_eq!(s.preferences(), &done);
        assert_eq!(s.to_send(&compact()), compact(), "all confirmed");
    }

    #[test]
    fn a_failed_fetch_says_why_and_others_answers_are_not_its() {
        let mut s = Settings::default();
        s.asked(1);
        assert!(!s.replied(9, &answer(&prefs(Density::Compact, 1))));
        let failed = Err(BackendError::Api(ApiError::new(
            ErrorCode::Unavailable,
            "down",
        )));
        assert!(s.replied(1, &failed));
        assert_eq!(s.error(), Some("down"));
        assert!(!s.loaded());
    }
}
