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
//! - Signing out or in forgets them.

use std::collections::{BTreeSet, HashMap, HashSet};

use kizuna_client_core::backend::{BackendError, CommandId, Profile, Reply, SOMEONE, profiles};

/// The people store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct People {
    known: HashMap<String, Profile>,
    /// The signed-in person.
    me: Option<Profile>,
    /// To ask for (sent by [`People::take_batches`]).
    wanted: BTreeSet<String>,
    /// Requests on their way and whom they ask for.
    asking: HashMap<CommandId, Vec<String>>,
    /// Asked for; the server didn't say.
    unknown: HashSet<String>,
}

impl People {
    /// Person `id`'s profile, if known.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Profile> {
        match &self.me {
            Some(me) if me.id == id => Some(me),
            _ => self.known.get(id),
        }
    }

    /// What person `id` is called: their display name, else @username,
    /// else "Someone" (not known, or not yet).
    #[must_use]
    pub fn name(&self, id: &str) -> String {
        self.get(id)
            .map_or_else(|| SOMEONE.to_owned(), Profile::name)
    }

    /// The signed-in person (live).
    #[must_use]
    pub fn me(&self) -> Option<&Profile> {
        self.me.as_ref()
    }

    /// Person `id` is being asked for (their name is on its way).
    #[must_use]
    pub fn pending(&self, id: &str) -> bool {
        self.wanted.contains(id) || self.asking.values().any(|ids| ids.iter().any(|i| i == id))
    }

    pub fn set_me(&mut self, me: Option<Profile>) -> bool {
        let changed = self.me != me;
        self.me = me;
        changed
    }

    /// Person `id` showed up (a message's author): asked for unless known,
    /// on the way, or the server already didn't say.
    pub fn want(&mut self, id: &str) {
        if id.is_empty() || self.get(id).is_some() || self.unknown.contains(id) || self.pending(id)
        {
            return;
        }
        self.wanted.insert(id.to_owned());
    }

    /// The people to ask for now, in requests of at most
    /// [`profiles::PROFILES_MAX`].
    pub fn take_batches(&mut self) -> Vec<Vec<String>> {
        let wanted: Vec<String> = std::mem::take(&mut self.wanted).into_iter().collect();
        wanted
            .chunks(profiles::PROFILES_MAX)
            .map(<[String]>::to_vec)
            .collect()
    }

    /// Request `id` asks for `ids`.
    pub fn asked(&mut self, id: CommandId, ids: Vec<String>) {
        self.asking.insert(id, ids);
    }

    /// The server's answer to command `id`; true if anyone's name changed
    /// (or stopped being on its way).
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some(asked) = self.asking.remove(&id) else {
            return false;
        };
        // A failure: asked for again when they next show up.
        if let Ok(Reply::Profiles(found)) = result {
            for p in found {
                self.known.insert(p.id.clone(), p.clone());
            }
            for id in asked {
                if !self.known.contains_key(&id) {
                    self.unknown.insert(id);
                }
            }
        }
        true
    }

    /// A new signed-in connection: those the server didn't say may be
    /// asked for again.
    pub fn forget_unknown(&mut self) {
        self.unknown.clear();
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

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.into(),
            username: id.into(),
            display_name: name.into(),
        }
    }

    #[test]
    fn people_are_asked_for_once_in_batches() {
        let mut p = People::default();
        p.set_me(Some(profile("me", "Ada")));
        for id in ["mei", "me", "noah", "mei", ""] {
            p.want(id);
        }
        assert!(p.pending("mei") && !p.pending("me"));
        let batches = p.take_batches();
        assert_eq!(batches, [vec!["mei".to_owned(), "noah".to_owned()]]);
        p.asked(1, batches[0].clone());
        // On its way: not asked again.
        p.want("mei");
        assert!(p.take_batches().is_empty());
        assert_eq!(p.name("mei"), "Someone");
        assert!(p.replied(1, &Ok(Reply::Profiles(vec![profile("mei", "Mei Chen")]))));
        assert_eq!(
            (p.name("mei"), p.name("me")),
            ("Mei Chen".into(), "Ada".into())
        );
        // The server didn't say who noah is: not asked again…
        p.want("noah");
        assert!(p.take_batches().is_empty());
        assert_eq!(p.name("noah"), "Someone");
        // …until the next signed-in connection.
        p.forget_unknown();
        p.want("noah");
        assert_eq!(p.take_batches(), [vec!["noah".to_owned()]]);
        assert!(!p.replied(9, &Ok(Reply::Pong)), "not a profiles request");

        // Many at once: in requests of at most PROFILES_MAX.
        for n in 0..profiles::PROFILES_MAX + 5 {
            p.want(&format!("p{n:03}"));
        }
        let sizes: Vec<usize> = p.take_batches().iter().map(Vec::len).collect();
        assert_eq!(sizes, [profiles::PROFILES_MAX, 5]);

        // A failed request: asked for again when they next show up.
        p.want("zoe");
        let batch = p.take_batches().remove(0);
        p.asked(2, batch);
        assert!(p.replied(
            2,
            &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
        ));
        p.want("zoe");
        assert_eq!(p.take_batches(), [vec!["zoe".to_owned()]]);

        p.clear();
        assert_eq!(
            (p.name("mei"), p.name("me")),
            ("Someone".into(), "Ada".into())
        );
    }
}
