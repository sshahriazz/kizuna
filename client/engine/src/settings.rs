//! The person's sessions (slice 3.3) and preferences (3.6): the intents,
//! and what a signed-in connection asks for again.

use kizuna_client_core::backend::{CommandId, Moment, PreferencesPatch, Refusal, RevokeTarget};

use crate::{Engine, Outcome, Topic, requests};

impl Engine {
    /// Sends `identity.fetch_sessions` when there is someone to ask for
    /// (live and signed in); its id.
    pub(crate) fn fetch_sessions(&mut self, now: Moment) -> Option<CommandId> {
        if !self.signed_in_live() {
            return None;
        }
        let id = self.send(requests::sessions(), now);
        if self.sessions.asked(id) {
            self.topics.mark(Topic::Sessions);
        }
        Some(id)
    }

    /// [`crate::Intent::RevokeSessions`]: off the list at once, then sent;
    /// unchanged when nothing on the list goes (never this device).
    pub(crate) fn revoke_sessions(&mut self, target: RevokeTarget, now: Moment) -> Outcome {
        if !self.signed_in_live() {
            return Outcome::Unchanged;
        }
        if self.sessions.revoke(&target).is_empty() {
            return Outcome::Unchanged;
        }
        self.topics.mark(Topic::Sessions);
        let id = self.send(requests::revoke_sessions(target), now);
        self.sessions.asked_revoke(id);
        Outcome::Sent(id)
    }

    /// Sends `identity.fetch_preferences` when there is someone to ask for.
    pub(crate) fn fetch_preferences(&mut self, now: Moment) {
        if !self.signed_in_live() {
            return;
        }
        let id = self.send(requests::preferences(), now);
        if self.settings.asked(id) {
            self.topics.mark(Topic::Preferences);
        }
    }

    /// [`crate::Intent::UpdatePreferences`]: shown at once, then sent.
    pub(crate) fn update_preferences(&mut self, patch: PreferencesPatch, now: Moment) -> Outcome {
        if !self.signed_in_live() {
            return Outcome::Unchanged;
        }
        match self.settings.update(&patch) {
            Err(why) => Outcome::Refused(Refusal::Invalid(why.to_owned())),
            Ok(false) => Outcome::Unchanged,
            Ok(true) => {
                self.topics.mark(Topic::Preferences);
                // With the changes before it not confirmed yet: one that
                // failed and is superseded is never lost (C17).
                let folded = self.settings.unconfirmed();
                let sent = self.settings.to_send(&patch);
                let id = self.send(requests::update_preferences(sent.clone()), now);
                self.settings.asked_update(id, sent);
                // Its answer is theirs too, if theirs fails.
                self.retrying.carries(id, &folded);
                Outcome::Sent(id)
            }
        }
    }
}
