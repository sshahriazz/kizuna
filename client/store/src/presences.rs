//! Who is online (slice 8.1): the presence of the people the app shows
//! (the catalog's `Presence`), and the person's own.
//!
//! - The app says whom it shows ([`Presences::watch`]; parts of it that
//!   come and go on their own, such as the account strip or a profile card,
//!   each say theirs by name with [`Presences::watch_for`]), and the engine
//!   adds the people of the person's DMs ([`Presences::watch_dms`], S8);
//!   the two together ([`Presences::subscribed`]) go to the server whole
//!   (`identity.subscribe_presence`, at most
//!   [`PRESENCE_WATCH_MAX`]), whose answer is each one's presence now; it
//!   then pushes each change (`identity.presence_changed`). Only the
//!   latest set's answer counts.
//! - The server forgets the set when a connection closes: every signed-in
//!   connection sends it again ([`Presences::reconnected`]).
//! - The person's own, as they set it (`identity.set_presence`), is its
//!   answer. What they chose (online, away, do not disturb and until
//!   when, appear offline; and this device's away) is kept
//!   ([`Presences::choice`]): the server forgets it once no connection of
//!   theirs is left for long enough, so every signed-in connection that
//!   isn't resumed sends it again, and a do not disturb never lapses
//!   unseen while the picker still shows it. What the server says of the
//!   person's own presence (another device's choice) updates it first
//!   ([`Presences::set_me`]), so the latest choice from any device is the
//!   one sent, never an older one of this device's.
//! - Someone not known shows offline ([`Presences::shown`]: the catalog's
//!   `presence_indicator`, by [`Presence::shown`]).
//! - Signing out or in forgets them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kizuna_client_core::backend::people::PRESENCE_WATCH_MAX;
use kizuna_client_core::backend::{
    BackendError, CommandId, IdentityReply, PersonId, Presence, PresenceChange, PresenceState,
    Push, Reply,
};

/// The presence store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presences {
    /// Whom each watcher shows, by its name ("": [`Presences::watch`]).
    watchers: BTreeMap<&'static str, Vec<PersonId>>,
    /// Whom the app shows: every watcher's, each person once, in the
    /// watchers' order (at most the server's most).
    watching: Vec<PersonId>,
    /// The people of the person's DMs, newest first (the engine's): sent
    /// with [`Presences::watching`], after it, as room allows.
    dms: Vec<PersonId>,
    /// The set changed since it last went.
    unsent: bool,
    /// The latest set on its way.
    subscribing: Option<CommandId>,
    /// As the server last said, by person.
    known: HashMap<PersonId, Presence>,
    /// The person's own changes on their way.
    setting: BTreeSet<CommandId>,
    /// What the person chose, every change asked so far together (`None`:
    /// nothing yet this run).
    chosen: Option<PresenceChange>,
    /// Who the person is (their own presence updates [`Presences::choice`]).
    /// Not part of what the store holds: equal whoever it is.
    me: Me,
}

/// [`Presences`]' idea of who is signed in: kept beside what it holds, never compared (a store
/// that knows who you are but holds nothing is still empty).
#[derive(Debug, Clone, Copy, Default)]
struct Me(Option<PersonId>);

impl PartialEq for Me {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Me {}

impl Presences {
    /// `person`'s presence as the server last said, if known.
    #[must_use]
    pub fn get(&self, person: PersonId) -> Option<&Presence> {
        self.known.get(&person)
    }

    /// What shows for `person` at `now_ms` (the host's wall clock): the
    /// catalog's `presence_indicator`; offline when not known.
    #[must_use]
    pub fn shown(&self, person: PersonId, now_ms: i64) -> PresenceState {
        self.known
            .get(&person)
            .map_or(PresenceState::Offline, |p| p.shown(now_ms))
    }

    /// Whom the app shows.
    #[must_use]
    pub fn watching(&self) -> &[PersonId] {
        &self.watching
    }

    /// The set the server is asked to watch: whom the app shows, then the
    /// DMs' people not among them, at most the server's most.
    #[must_use]
    pub fn subscribed(&self) -> Vec<PersonId> {
        let mut set = self.watching.clone();
        for person in &self.dms {
            if set.len() == PRESENCE_WATCH_MAX {
                break;
            }
            if !set.contains(person) {
                set.push(*person);
            }
        }
        set
    }

    /// The latest set on its way, if any.
    #[must_use]
    pub fn subscribing(&self) -> Option<CommandId> {
        self.subscribing
    }

    /// Watch exactly `people` from now on, besides what named watchers
    /// show (each once; past the server's most, the rest are left out):
    /// true if the set changed. It goes with [`Presences::take_subscribe`].
    pub fn watch(&mut self, people: &[PersonId]) -> bool {
        self.watch_for("", people)
    }

    /// Watcher `watcher` shows exactly `people` from now on (none: it
    /// stopped); the app watches every watcher's. True if the set changed.
    pub fn watch_for(&mut self, watcher: &'static str, people: &[PersonId]) -> bool {
        if people.is_empty() {
            self.watchers.remove(watcher);
        } else {
            self.watchers.insert(watcher, people.to_vec());
        }
        let mut set: Vec<PersonId> = Vec::new();
        for person in self.watchers.values().flatten() {
            if set.len() == PRESENCE_WATCH_MAX {
                break;
            }
            if !set.contains(person) {
                set.push(*person);
            }
        }
        if set == self.watching {
            return false;
        }
        let before = self.subscribed();
        self.watching = set;
        self.unsent |= !same_people(&self.subscribed(), &before);
        true
    }

    /// The people of the person's DMs, newest first (each once; the
    /// engine's, kept apart from the app's [`Presences::watch`]): true if
    /// the set sent changed. It goes with [`Presences::take_subscribe`].
    pub fn watch_dms(&mut self, people: &[PersonId]) -> bool {
        let mut list: Vec<PersonId> = Vec::new();
        for person in people {
            if list.len() == PRESENCE_WATCH_MAX {
                break;
            }
            if !list.contains(person) {
                list.push(*person);
            }
        }
        if list == self.dms {
            return false;
        }
        let before = self.subscribed();
        self.dms = list;
        // A DM moving up the list changes the order only: the set sent is the same (the
        // order matters only where the server's most cuts it, and then the people differ).
        let changed = !same_people(&self.subscribed(), &before);
        self.unsent |= changed;
        changed
    }

    /// The set to send now, if it changed since it last went.
    pub fn take_subscribe(&mut self) -> Option<Vec<PersonId>> {
        std::mem::take(&mut self.unsent).then(|| self.subscribed())
    }

    /// The set went as `id`: the latest.
    pub fn asked_subscribe(&mut self, id: CommandId) {
        self.subscribing = Some(id);
    }

    /// The person's own change went as `id`.
    pub fn asked_set(&mut self, id: CommandId) {
        self.setting.insert(id);
    }

    /// The person asked for `change`: kept with what they chose before
    /// (a field it leaves out stays as it was; do not disturb's end goes
    /// with its state).
    pub fn chose(&mut self, change: PresenceChange) {
        let mut chosen = self.chosen.unwrap_or_default();
        if let Some(state) = change.state {
            chosen.state = Some(state);
            chosen.dnd_until_ms = change.dnd_until_ms;
        }
        if change.invisible.is_some() {
            chosen.invisible = change.invisible;
        }
        if change.away.is_some() {
            chosen.away = change.away;
        }
        self.chosen = Some(chosen);
    }

    /// Who the signed-in person is (`None`: nobody), kept through
    /// [`Presences::clear`].
    pub fn set_me(&mut self, me: Option<PersonId>) {
        self.me = Me(me);
    }

    /// The server says the person's own presence is `p` (set on this
    /// device or another): what is sent again follows it. Do not disturb
    /// or online is a choice, taken whole; idle may be the devices being
    /// away, so it only ends a do not disturb chosen here (the state then
    /// isn't sent: unknown); offline says nothing of the choice.
    fn follow_mine(&mut self, p: &Presence) {
        if self.me.0 != Some(p.person) {
            return;
        }
        let Some(chosen) = self.chosen.as_mut() else {
            return;
        };
        chosen.invisible = Some(p.invisible);
        match p.state {
            PresenceState::Dnd | PresenceState::Online => {
                chosen.state = Some(p.state);
                chosen.dnd_until_ms = p.dnd_until_ms.filter(|_| p.state == PresenceState::Dnd);
            }
            PresenceState::Idle if chosen.state == Some(PresenceState::Dnd) => {
                chosen.state = None;
                chosen.dnd_until_ms = None;
            }
            _ => {}
        }
    }

    /// What the person chose, to send again on a connection the server
    /// didn't resume (it may have forgotten it); `None` if they chose
    /// nothing this run (the server's own default stands).
    #[must_use]
    pub fn choice(&self) -> Option<PresenceChange> {
        self.chosen
    }

    /// A new signed-in connection: the server knows no set (sent again if
    /// there is one), and an answer of the old one's isn't coming.
    pub fn reconnected(&mut self) {
        self.subscribing = None;
        self.unsent = !self.watching.is_empty() || !self.dms.is_empty();
    }

    /// Forgets them (signed out, or someone else signed in); who the
    /// person is stays ([`Presences::set_me`]).
    pub fn clear(&mut self) {
        let me = self.me;
        *self = Self::default();
        self.me = me;
    }

    /// The server's answer to command `id`; true if anyone's presence
    /// changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let latest_set = self.subscribing == Some(id);
        if latest_set {
            self.subscribing = None;
        }
        let own = self.setting.remove(&id);
        match result {
            Ok(Reply::Identity(IdentityReply::Presences(now))) if latest_set => {
                // No longer watched: no longer kept (pushes stopped).
                let before = self.known.clone();
                let set = self.subscribed();
                self.known.retain(|person, _| set.contains(person));
                for p in now {
                    self.follow_mine(p);
                    self.known.insert(p.person, *p);
                }
                self.known != before
            }
            Ok(Reply::Identity(IdentityReply::Presence(mine))) if own => self.heard(*mine),
            _ => false,
        }
    }

    /// Something the server pushed; true if anyone's presence changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            Push::PresenceChanged(p) => self.heard(*p),
            _ => false,
        }
    }

    fn heard(&mut self, p: Presence) -> bool {
        self.follow_mine(&p);
        self.known.insert(p.person, p) != Some(p)
    }
}

/// The same people, in any order (each list holds each person once).
fn same_people(a: &[PersonId], b: &[PersonId]) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.contains(p))
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;
    use crate::test_id as id;

    fn presence(handle: &str, state: PresenceState) -> Presence {
        Presence {
            person: id(handle),
            state,
            dnd_until_ms: None,
            invisible: false,
        }
    }

    fn presences(list: Vec<Presence>) -> Result<Reply, BackendError> {
        Ok(Reply::Identity(IdentityReply::Presences(list)))
    }

    #[test]
    fn the_set_goes_whole_and_only_the_latest_answer_counts() {
        let mut p = Presences::default();
        assert!(p.take_subscribe().is_none(), "nothing to send");
        assert!(p.watch(&[id("mei"), id("noah"), id("mei")]));
        assert!(!p.watch(&[id("mei"), id("noah")]), "the same set");
        assert_eq!(p.take_subscribe(), Some(vec![id("mei"), id("noah")]));
        assert!(p.take_subscribe().is_none(), "sent");
        p.asked_subscribe(1);
        assert_eq!(p.shown(id("mei"), 0), PresenceState::Offline, "not known");
        // A newer set went before the first answer: the first is old.
        p.watch(&[id("mei")]);
        p.take_subscribe();
        p.asked_subscribe(2);
        assert!(!p.replied(1, &presences(vec![presence("noah", PresenceState::Online)])));
        assert!(p.replied(2, &presences(vec![presence("mei", PresenceState::Idle)])));
        assert_eq!(p.shown(id("mei"), 0), PresenceState::Idle);
        assert_eq!(p.subscribing(), None);

        // Pushed as they change; DND that ended shows online.
        let mut dnd = presence("mei", PresenceState::Dnd);
        dnd.dnd_until_ms = Some(100);
        assert!(p.pushed(&Push::PresenceChanged(dnd)));
        assert!(!p.pushed(&Push::PresenceChanged(dnd)), "the same");
        assert_eq!(p.shown(id("mei"), 50), PresenceState::Dnd);
        assert_eq!(p.shown(id("mei"), 100), PresenceState::Online);

        // Watching fewer: the others are forgotten with the answer.
        p.watch(&[id("noah")]);
        p.take_subscribe();
        p.asked_subscribe(3);
        assert!(p.replied(3, &presences(Vec::new())));
        assert!(p.get(id("mei")).is_none());
    }

    #[test]
    fn the_dms_people_go_with_the_apps_set_after_it() {
        let mut p = Presences::default();
        assert!(p.watch_dms(&[id("aiko"), id("mateo"), id("aiko")]));
        assert!(!p.watch_dms(&[id("aiko"), id("mateo")]), "the same");
        assert_eq!(p.take_subscribe(), Some(vec![id("aiko"), id("mateo")]));
        // The app's own set leaves the DMs' people in, after its own.
        assert!(p.watch(&[id("mei"), id("mateo")]));
        assert_eq!(p.watching(), [id("mei"), id("mateo")]);
        assert_eq!(
            p.take_subscribe(),
            Some(vec![id("mei"), id("mateo"), id("aiko")])
        );
        // The DMs reordered (a new message moves one up): nothing to send.
        assert!(!p.watch_dms(&[id("mateo"), id("aiko")]), "the same people");
        assert!(p.take_subscribe().is_none(), "a reorder sends nothing");
        // A DM's person the app already watches changes nothing sent.
        assert!(!p.watch_dms(&[id("mateo"), id("aiko"), id("mei")]));
        assert!(p.take_subscribe().is_none());
        // The answer keeps everyone in the set, whoever asked for them.
        p.asked_subscribe(1);
        let now = vec![
            presence("aiko", PresenceState::Online),
            presence("mei", PresenceState::Idle),
        ];
        assert!(p.replied(1, &presences(now)));
        assert!(p.watch_dms(&[id("mateo")]));
        p.take_subscribe();
        p.asked_subscribe(2);
        p.replied(2, &presences(Vec::new()));
        assert!(p.get(id("aiko")).is_none(), "no longer in a DM");
        assert_eq!(p.shown(id("mei"), 0), PresenceState::Idle, "the app's");
        // A new connection sends the DMs' people too.
        p.watch(&[]);
        p.take_subscribe();
        p.reconnected();
        assert_eq!(p.take_subscribe(), Some(vec![id("mateo")]));
        // Room for the app's first.
        let crowd: Vec<PersonId> = (0..PRESENCE_WATCH_MAX)
            .map(|n| id(&format!("p{n}")))
            .collect();
        p.watch(&crowd);
        assert_eq!(p.subscribed().len(), PRESENCE_WATCH_MAX);
        assert!(!p.subscribed().contains(&id("mateo")));
    }

    #[test]
    fn a_new_connection_sends_the_set_again_and_your_own_is_kept() {
        let mut p = Presences::default();
        p.reconnected();
        assert!(p.take_subscribe().is_none(), "no set");
        let crowd: Vec<PersonId> = (0..=PRESENCE_WATCH_MAX)
            .map(|n| id(&format!("p{n}")))
            .collect();
        p.watch(&crowd);
        assert_eq!(p.watching().len(), PRESENCE_WATCH_MAX);
        p.take_subscribe();
        p.asked_subscribe(1);
        p.reconnected();
        assert_eq!(p.subscribing(), None);
        assert_eq!(
            p.take_subscribe().map(|s| s.len()),
            Some(PRESENCE_WATCH_MAX)
        );
        // Failed: nothing changes (the policy sends it again).
        p.asked_subscribe(2);
        assert!(!p.replied(
            2,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ));

        p.asked_set(3);
        let mine = presence("me", PresenceState::Dnd);
        assert!(p.replied(3, &Ok(Reply::Identity(IdentityReply::Presence(mine)))));
        assert_eq!(p.get(id("me")), Some(&mine));
        p.clear();
        assert!(p.get(id("me")).is_none() && p.watching().is_empty());
    }

    #[test]
    fn named_watchers_are_watched_together_until_each_stops() {
        let mut p = Presences::default();
        assert!(p.watch_for("strip", &[id("me")]));
        assert!(p.watch(&[id("mei"), id("me")]));
        assert!(p.watch_for("card", &[id("noah")]));
        // In the watchers' order, each person once.
        assert_eq!(p.watching(), [id("mei"), id("me"), id("noah")]);
        assert_eq!(
            p.take_subscribe(),
            Some(vec![id("mei"), id("me"), id("noah")])
        );
        // The same again: nothing to send.
        assert!(!p.watch_for("card", &[id("noah")]));
        assert!(!p.watch_for("strip", &[id("me"), id("me")]));
        assert!(p.take_subscribe().is_none());
        // The card closed: noah is no longer watched; the others stay.
        assert!(p.watch_for("card", &[]));
        assert_eq!(p.watching(), [id("mei"), id("me")]);
        // Nobody from watch: the strip's still are.
        assert!(p.watch(&[]));
        assert_eq!(p.watching(), [id("me")]);
        assert!(!p.watch_for("gone", &[]), "a watcher that never watched");
        p.clear();
        assert!(p.watching().is_empty());
        assert!(p.watch_for("strip", &[id("me")]), "forgotten with the rest");
    }
}
