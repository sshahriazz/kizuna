//! Identity (C19): the person's profile, status, layout and presence,
//! whose presence shows, and finding people. The intents, and the steps
//! they share with the backend's events.

use kizuna_client_core::backend::{
    CustomStatus, LayoutPatch, Moment, PersonId, PresenceChange, ProfilePatch, Refusal,
    WorkspaceId, people_query,
};

use crate::{Engine, Outcome, Topic, done, requests};

/// What the person (or the app) wants of identity (C19). Each answer that
/// is the reply itself comes as its [`crate::Notice::Replied`]; the stores
/// keep what it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityIntent {
    /// Change the person's profile (Settings → Profile), checked by the
    /// contract's rules ([`Outcome::Refused`] if a field breaks one). The
    /// people store has it once answered.
    UpdateProfile { patch: ProfilePatch },
    /// Set the person's custom status at `now_ms` (the host's wall clock;
    /// one already over is refused); nothing in it clears it.
    SetStatus { status: CustomStatus, now_ms: i64 },
    /// Change the layout: shown at once, by the contract's rules
    /// ([`Outcome::Refused`] if the patch breaks one), then sent.
    UpdateLayout { patch: LayoutPatch },
    /// Set the person's own presence: a state, do not disturb until when,
    /// invisible.
    SetPresence { change: PresenceChange },
    /// Show `people`'s presence: watch exactly them from now on (the whole
    /// set goes at once, again on every signed-in connection not resumed;
    /// past the server's most, the rest are left out).
    WatchPresence { people: Vec<PersonId> },
    /// What `watcher` (a part of the app that comes and goes on its own:
    /// the account strip, a profile card, a member list) shows: exactly
    /// `people` from now on, none once it stops. Watched with every other
    /// watcher's and [`IdentityIntent::WatchPresence`]'s, as one set. The
    /// server also tells the profiles of those watched as they change.
    WatchPresenceFor {
        watcher: &'static str,
        people: Vec<PersonId>,
    },
    /// Ask for `people`'s profiles (a member list's statuses): those not
    /// known, or with `again` (shown in full: a profile card) known ones
    /// too; never one already on its way. The people store has them once
    /// answered.
    FetchProfiles { people: Vec<PersonId>, again: bool },
    /// Find people by name or @username (inviting, starting a message),
    /// saying whether each is in `workspace` or invited to it. The answer
    /// is the reply; the people store learns who they are.
    SearchPeople {
        query: String,
        workspace: Option<WorkspaceId>,
        limit: u32,
    },
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// [`crate::Intent::Identity`].
    pub(crate) fn identity(&mut self, intent: IdentityIntent, now: Moment) -> Outcome {
        match intent {
            IdentityIntent::UpdateProfile { patch } => match patch.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::update_profile(patch), now),
            },
            IdentityIntent::SetStatus { status, now_ms } => match status.check(now_ms) {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::set_status(status), now),
            },
            IdentityIntent::UpdateLayout { patch } => self.update_layout(patch, now),
            IdentityIntent::SetPresence { change } => match change.check() {
                Err(why) => refused(why),
                Ok(()) => {
                    self.presences.chose(change);
                    let id = self.send(requests::set_presence(change), now);
                    self.presences.asked_set(id);
                    Outcome::Sent(id)
                }
            },
            IdentityIntent::WatchPresence { people } => self.watch_presence("", &people),
            IdentityIntent::WatchPresenceFor { watcher, people } => {
                self.watch_presence(watcher, &people)
            }
            IdentityIntent::FetchProfiles { people, again } => {
                let mut asked = false;
                for person in people {
                    if self.people.pending(person) {
                        continue;
                    }
                    if again {
                        self.people.refresh(person);
                    } else {
                        self.people.want(person);
                    }
                    asked |= self.people.pending(person);
                }
                if asked {
                    // Asked for at the next poll; on its way shows now.
                    self.topics.mark(Topic::People);
                }
                done(asked)
            }
            IdentityIntent::SearchPeople {
                query,
                workspace,
                limit,
            } => match people_query(&query) {
                Err(why) => refused(why),
                Ok(query) => self.ask(
                    requests::search_people(query.to_owned(), workspace, limit),
                    now,
                ),
            },
        }
    }

    /// [`IdentityIntent::WatchPresence`] (watcher "") and
    /// [`IdentityIntent::WatchPresenceFor`].
    fn watch_presence(&mut self, watcher: &'static str, people: &[PersonId]) -> Outcome {
        let changed = self.presences.watch_for(watcher, people);
        if changed {
            // Who is watched; the set goes at the next poll.
            self.topics.mark(Topic::Presence);
        }
        done(changed)
    }

    /// [`IdentityIntent::UpdateLayout`]: shown at once, then sent (signed
    /// in to a server: the simulation keeps no layout).
    fn update_layout(&mut self, patch: LayoutPatch, now: Moment) -> Outcome {
        if !self.signed_in_live() {
            return Outcome::Unchanged;
        }
        match self.layout.update(&patch) {
            Err(why) => refused(why),
            Ok(false) => Outcome::Unchanged,
            Ok(true) => {
                self.topics.mark(Topic::Layout);
                let id = self.send(requests::update_layout(patch), now);
                self.layout.asked_update(id);
                Outcome::Sent(id)
            }
        }
    }

    /// Sends the presence set if it changed since it last went, when
    /// connected and there is someone to watch for (signed in to a server,
    /// or the simulation's person).
    pub(crate) fn subscribe_presence(&mut self, now: Moment) {
        if !self.status.is_connected() || (self.live && self.account.is_none()) {
            return;
        }
        if let Some(people) = self.presences.take_subscribe() {
            let id = self.send(requests::subscribe_presence(people), now);
            self.presences.asked_subscribe(id);
        }
    }
}
