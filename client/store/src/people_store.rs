//! Who people are (slice 6.1): the profiles of the people whose messages
//! show, fetched in batches as their authors first appear, and the
//! signed-in person (from their sign-in, never fetched).
//!
//! - Each unknown person is asked for once: never while a request that
//!   names them is on its way, at most [`profiles::PROFILES_MAX`] to a
//!   request.
//! - Someone the server doesn't answer for (not visible, or gone) is
//!   "Someone" until the next signed-in connection, when they are asked for
//!   again.
//! - Someone shown in full (a profile card, a full profile) is asked for
//!   again even if known ([`People::refresh`]): what they set may have
//!   changed while nothing pushed it (the signed-in person's sign-in says
//!   only their name).
//! - A profile the server sends otherwise is kept too: the person's own
//!   after they change it (`identity.update_profile`, `identity.set_status`),
//!   anyone's changed (`identity.profile_updated`), and those a search
//!   found (`identity.search_people`).
//! - Signing out or in forgets them.

use std::collections::{BTreeSet, HashMap, HashSet};

use kizuna_client_core::backend::{
    BackendError, CommandId, IdentityReply, PersonId, Profile, Push, Reply, SOMEONE, profiles,
};

/// The people store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct People {
    known: HashMap<PersonId, Profile>,
    /// The signed-in person.
    me: Option<Profile>,
    /// To ask for (sent by [`People::take_batches`]).
    wanted: BTreeSet<PersonId>,
    /// Requests on their way and whom they ask for.
    asking: HashMap<CommandId, Vec<PersonId>>,
    /// Asked for; the server didn't say.
    unknown: HashSet<PersonId>,
    /// Asked for; the request failed (a profile shows Try again).
    failed: HashSet<PersonId>,
}

impl People {
    /// Person `id`'s profile, if known.
    #[must_use]
    pub fn get(&self, id: PersonId) -> Option<&Profile> {
        match &self.me {
            Some(me) if me.id == id => Some(me),
            _ => self.known.get(&id),
        }
    }

    /// What person `id` is called: their display name, else @username,
    /// else "Someone" (not known, or not yet).
    #[must_use]
    pub fn name(&self, id: PersonId) -> String {
        self.get(id)
            .map_or_else(|| SOMEONE.to_owned(), Profile::name)
    }

    /// The signed-in person (live).
    #[must_use]
    pub fn me(&self) -> Option<&Profile> {
        self.me.as_ref()
    }

    /// Everyone whose profile is known here but the signed-in person, in
    /// no particular order (the composer's `@` picker sorts what it finds).
    pub fn known(&self) -> impl Iterator<Item = &Profile> {
        let me = self.me.as_ref().map(|p| p.id);
        self.known.values().filter(move |p| Some(p.id) != me)
    }

    /// Asking for person `id` failed (and they aren't asked for again yet).
    #[must_use]
    pub fn failed(&self, id: PersonId) -> bool {
        self.failed.contains(&id)
    }

    /// Person `id` is being asked for (their name is on its way).
    #[must_use]
    pub fn pending(&self, id: PersonId) -> bool {
        self.wanted.contains(&id) || self.asking.values().any(|ids| ids.contains(&id))
    }

    pub fn set_me(&mut self, me: Option<Profile>) -> bool {
        let changed = self.me != me;
        self.me = me;
        changed
    }

    /// Person `id` showed up (a message's author): asked for unless known,
    /// on the way, or the server already didn't say.
    pub fn want(&mut self, id: PersonId) {
        if self.get(id).is_some() || self.unknown.contains(&id) || self.pending(id) {
            return;
        }
        self.wanted.insert(id);
    }

    /// Person `id` is shown in full: asked for again even if known or not
    /// said before, unless already on the way.
    pub fn refresh(&mut self, id: PersonId) {
        if self.pending(id) {
            return;
        }
        self.unknown.remove(&id);
        self.failed.remove(&id);
        self.wanted.insert(id);
    }

    /// The people to ask for now, in requests of at most
    /// [`profiles::PROFILES_MAX`].
    pub fn take_batches(&mut self) -> Vec<Vec<PersonId>> {
        let wanted: Vec<PersonId> = std::mem::take(&mut self.wanted).into_iter().collect();
        wanted
            .chunks(profiles::PROFILES_MAX)
            .map(<[PersonId]>::to_vec)
            .collect()
    }

    /// Request `id` asks for `ids`.
    pub fn asked(&mut self, id: CommandId, ids: Vec<PersonId>) {
        self.asking.insert(id, ids);
    }

    /// The server said who `p` is now; true if that changed anything.
    fn learn(&mut self, p: &Profile) -> bool {
        self.unknown.remove(&p.id);
        self.failed.remove(&p.id);
        match &mut self.me {
            Some(me) if me.id == p.id => {
                let changed = me != p;
                me.clone_from(p);
                changed
            }
            _ => self.known.insert(p.id, p.clone()).as_ref() != Some(p),
        }
    }

    /// Something the server pushed; true if anyone changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            Push::ProfileUpdated(p) => self.learn(p),
            _ => false,
        }
    }

    /// The server's answer to command `id`; true if anyone's name changed
    /// (or stopped being on its way).
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some(asked) = self.asking.remove(&id) else {
            // Your own, changed; or those a search found.
            return match result {
                Ok(Reply::Identity(IdentityReply::Profile(p))) => self.learn(p),
                Ok(Reply::Identity(IdentityReply::People(found))) => {
                    // Each one learnt, whatever the others did.
                    let mut changed = false;
                    for f in found {
                        changed |= self.learn(&f.profile);
                    }
                    changed
                }
                _ => false,
            };
        };
        // A failure: asked for again when they next show up, and said (`failed`).
        if let Ok(Reply::Identity(IdentityReply::Profiles(found))) = result {
            for p in found {
                // The signed-in person's too: theirs is `me`.
                self.learn(p);
            }
            for id in asked {
                if self.get(id).is_none() {
                    self.unknown.insert(id);
                }
            }
        } else {
            self.failed.extend(asked);
        }
        true
    }

    /// A new signed-in connection: those the server didn't say may be
    /// asked for again.
    pub fn forget_unknown(&mut self) {
        self.unknown.clear();
        self.failed.clear();
    }

    /// Forgets everyone but the signed-in person.
    pub fn clear(&mut self) {
        let me = self.me.take();
        *self = Self {
            me,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;
    use crate::test_id as id;

    fn profile(handle: &str, name: &str) -> Profile {
        Profile::new(id(handle), handle, name)
    }

    #[test]
    fn people_are_asked_for_once_in_batches() {
        let mut p = People::default();
        p.set_me(Some(profile("me", "Ada")));
        for handle in ["mei", "me", "noah", "mei"] {
            p.want(id(handle));
        }
        assert!(p.pending(id("mei")) && !p.pending(id("me")));
        let batches = p.take_batches();
        assert_eq!(batches, [vec![id("mei"), id("noah")]]);
        p.asked(1, batches[0].clone());
        // On its way: not asked again.
        p.want(id("mei"));
        assert!(p.take_batches().is_empty());
        assert_eq!(p.name(id("mei")), "Someone");
        assert!(p.replied(
            1,
            &Ok(Reply::Identity(IdentityReply::Profiles(vec![profile(
                "mei", "Mei Chen"
            )])))
        ));
        assert_eq!(
            (p.name(id("mei")), p.name(id("me"))),
            ("Mei Chen".into(), "Ada".into())
        );
        // The server didn't say who noah is: not asked again…
        p.want(id("noah"));
        assert!(p.take_batches().is_empty());
        assert_eq!(p.name(id("noah")), "Someone");
        // …until the next signed-in connection.
        p.forget_unknown();
        p.want(id("noah"));
        assert_eq!(p.take_batches(), [vec![id("noah")]]);
        assert!(!p.replied(9, &Ok(Reply::Pong)), "not a profiles request");

        // Many at once: in requests of at most PROFILES_MAX.
        for n in 0..profiles::PROFILES_MAX + 5 {
            p.want(id(&format!("p{n:03}")));
        }
        let sizes: Vec<usize> = p.take_batches().iter().map(Vec::len).collect();
        assert_eq!(sizes, [profiles::PROFILES_MAX, 5]);

        // A failed request: asked for again when they next show up.
        p.want(id("zoe"));
        let batch = p.take_batches().remove(0);
        p.asked(2, batch);
        assert!(p.replied(
            2,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ));
        p.want(id("zoe"));
        assert_eq!(p.take_batches(), [vec![id("zoe")]]);

        p.clear();
        assert_eq!(
            (p.name(id("mei")), p.name(id("me"))),
            ("Someone".into(), "Ada".into())
        );
    }

    #[test]
    fn known_people_leave_out_the_signed_in_person() {
        let mut p = People::default();
        p.set_me(Some(profile("me", "Ada")));
        p.asked(1, vec![id("mei"), id("me")]);
        assert!(p.replied(
            1,
            &Ok(Reply::Identity(IdentityReply::Profiles(vec![
                profile("mei", "Mei Chen"),
                profile("me", "Ada"),
            ])))
        ));
        let known: Vec<&str> = p.known().map(|p| p.display_name.as_str()).collect();
        assert_eq!(known, ["Mei Chen"]);
    }

    #[test]
    fn profiles_sent_otherwise_are_kept() {
        use kizuna_client_core::backend::{CustomStatus, PersonFound};
        let mut p = People::default();
        p.set_me(Some(profile("me", "Ada")));
        // Your own, changed: its answer.
        let mut renamed = profile("me", "Ada O.");
        renamed.status = Some(CustomStatus {
            emoji: "🍜".into(),
            text: "Lunch".into(),
            expires_at_ms: None,
        });
        assert!(p.replied(
            1,
            &Ok(Reply::Identity(IdentityReply::Profile(renamed.clone())))
        ));
        assert_eq!(p.me(), Some(&renamed));
        // Someone's, pushed; again changes nothing.
        let mei = profile("mei", "Mei Chen");
        assert!(p.pushed(&Push::ProfileUpdated(mei.clone())));
        assert!(!p.pushed(&Push::ProfileUpdated(mei)));
        assert_eq!(p.name(id("mei")), "Mei Chen");
        // Found by a search, no longer "not known".
        p.want(id("noah"));
        let batch = p.take_batches().remove(0);
        p.asked(2, batch);
        p.replied(2, &Ok(Reply::Identity(IdentityReply::Profiles(Vec::new()))));
        let found = PersonFound {
            profile: profile("noah", "Noah"),
            member: true,
            invited: false,
        };
        assert!(p.replied(3, &Ok(Reply::Identity(IdentityReply::People(vec![found])))));
        assert_eq!(p.name(id("noah")), "Noah");
        assert!(!p.replied(4, &Ok(Reply::Pong)));
    }

    #[test]
    fn someone_shown_in_full_is_asked_for_again() {
        let mut p = People::default();
        p.set_me(Some(profile("me", "Ada")));
        // Known: asked for again all the same, once.
        p.refresh(id("me"));
        p.refresh(id("me"));
        assert!(p.pending(id("me")));
        let batch = p.take_batches().remove(0);
        assert_eq!(batch, [id("me")]);
        p.asked(1, batch);
        p.refresh(id("me"));
        assert!(p.take_batches().is_empty(), "on its way");
        // The answer updates the signed-in person.
        let mut now = profile("me", "Ada");
        now.title = "Engineer".into();
        assert!(p.replied(
            1,
            &Ok(Reply::Identity(IdentityReply::Profiles(vec![now.clone()])))
        ));
        assert_eq!(p.me(), Some(&now));
        // Not said before: asked for again when shown in full.
        p.want(id("noah"));
        let batch = p.take_batches().remove(0);
        p.asked(2, batch);
        p.replied(2, &Ok(Reply::Identity(IdentityReply::Profiles(Vec::new()))));
        p.want(id("noah"));
        assert!(p.take_batches().is_empty());
        p.refresh(id("noah"));
        assert_eq!(p.take_batches(), [vec![id("noah")]]);
    }
}
