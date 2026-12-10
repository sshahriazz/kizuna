//! Where the person is signed in (slice 3.3; Settings → Sessions and
//! devices): the list as the server last said, this device first.
//!
//! - Fetched (`identity.fetch_sessions`) when a screen asks, and again on
//!   every signed-in connection not resumed once it has been asked for.
//! - Signing others out takes them off at once; if the server refuses,
//!   the list is fetched again (what is still signed in comes back). A
//!   fetch answered meanwhile (asked before the server signed them out)
//!   doesn't bring them back (C14 review): they stay off until a fetch no
//!   longer has them, or the revoke is refused.
//! - Another device signing in or out (`identity.session_opened`,
//!   `identity.session_revoked`) changes it at once. This device's own
//!   session never leaves the list here: the server ending it signs this
//!   app out instead.
//! - Signing out or in forgets it all.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, CommandId, DeviceSession, DeviceSessionId, IdentityReply, Push, Reply,
    RevokeTarget,
};

/// The person's sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceSessions {
    list: Vec<DeviceSession>,
    loaded: bool,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
    /// Revokes on their way.
    revoking: Vec<CommandId>,
    /// Sessions taken off here, each with the revoke that signs it out
    /// (`None` until [`DeviceSessions::asked_revoke`] names it): kept off
    /// a fetch's answer until one no longer has them, or that revoke is
    /// refused.
    off: BTreeMap<DeviceSessionId, Option<CommandId>>,
    /// Asked for since signing in: fetched again on each connection.
    wanted: bool,
}

/// What an answer did to the list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionsAnswer {
    /// The list (or its loading or failure) changed.
    pub changed: bool,
    /// A revoke was refused: fetch the list again.
    pub fetch_again: bool,
}

impl DeviceSessions {
    /// This device first, then the server's order.
    #[must_use]
    pub fn list(&self) -> &[DeviceSession] {
        &self.list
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

    /// Asked for since signing in (so fetched again on each connection).
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Fetch `id` went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId) -> bool {
        let was = self.fetching.replace(id).is_some();
        self.wanted = true;
        !was
    }

    /// Signs out `target` here at once (never this device); the sessions
    /// taken off, none if there was nothing to sign out.
    pub fn revoke(&mut self, target: &RevokeTarget) -> Vec<DeviceSession> {
        let goes = |s: &DeviceSession| {
            !s.is_current
                && match target {
                    RevokeTarget::One(id) => s.id == *id,
                    RevokeTarget::AllOthers => true,
                }
        };
        let gone: Vec<DeviceSession> = self.list.iter().filter(|s| goes(s)).cloned().collect();
        self.list.retain(|s| !goes(s));
        for s in &gone {
            self.off.insert(s.id, None);
        }
        gone
    }

    /// Revoke `id` went (after [`DeviceSessions::revoke`]): it signs out
    /// the sessions that call took off.
    pub fn asked_revoke(&mut self, id: CommandId) {
        self.revoking.push(id);
        for by in self.off.values_mut().filter(|by| by.is_none()) {
            *by = Some(id);
        }
    }

    /// Forgets everything (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> SessionsAnswer {
        if self.fetching == Some(id) {
            self.fetching = None;
            let changed = match result {
                Ok(Reply::Identity(IdentityReply::Sessions(list))) => {
                    // Those taken off stay off; once the server no longer
                    // has one, it needn't be remembered.
                    self.off.retain(|off, _| list.iter().any(|s| s.id == *off));
                    let mut list: Vec<DeviceSession> = list
                        .iter()
                        .filter(|s| !self.off.contains_key(&s.id))
                        .cloned()
                        .collect();
                    // Stable: the rest keep the server's order.
                    list.sort_by_key(|s| !s.is_current);
                    let changed = !self.loaded || self.error.is_some() || self.list != list;
                    self.list = list;
                    self.loaded = true;
                    self.error = None;
                    changed
                }
                Ok(_) => self.failed(BackendError::NotUnderstood.message()),
                Err(e) => self.failed(e.message()),
            };
            return SessionsAnswer {
                changed,
                fetch_again: false,
            };
        }
        if let Some(at) = self.revoking.iter().position(|r| *r == id) {
            self.revoking.remove(at);
            if result.is_err() {
                // Refused: what it took off may come back (fetched again).
                self.off.retain(|_, by| *by != Some(id));
            }
            return SessionsAnswer {
                changed: false,
                fetch_again: result.is_err(),
            };
        }
        SessionsAnswer::default()
    }

    fn failed(&mut self, why: &str) -> bool {
        self.error = Some(why.to_owned());
        true
    }

    /// Something the server pushed; true if it changed the list.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            // Only into a list that is shown (one not yet fetched has it
            // when it comes).
            Push::SessionOpened(s) if self.loaded && !self.list.iter().any(|h| h.id == s.id) => {
                let at = usize::from(self.list.first().is_some_and(|h| h.is_current));
                self.list.insert(at, s.clone());
                true
            }
            Push::SessionRevoked { id } => {
                let before = self.list.len();
                self.list.retain(|s| s.id != *id || s.is_current);
                self.list.len() != before
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, DeviceSessionId, ErrorCode, Platform};

    use super::*;
    use crate::test_id;

    fn session(name: &str, current: bool) -> DeviceSession {
        DeviceSession {
            id: test_id(name),
            device_name: name.into(),
            platform: Platform::Macos,
            app_version: "1.0".into(),
            place: String::new(),
            last_seen_at_ms: 1,
            is_current: current,
        }
    }

    fn sessions(list: Vec<DeviceSession>) -> Result<Reply, BackendError> {
        Ok(Reply::Identity(IdentityReply::Sessions(list)))
    }

    fn names(s: &DeviceSessions) -> Vec<&str> {
        s.list().iter().map(|d| d.device_name.as_str()).collect()
    }

    fn loaded() -> DeviceSessions {
        let mut s = DeviceSessions::default();
        assert!(s.asked(1));
        let answer = s.replied(
            1,
            &sessions(vec![
                session("phone", false),
                session("mac", true),
                session("tablet", false),
            ]),
        );
        assert!(answer.changed && !answer.fetch_again);
        s
    }

    #[test]
    fn the_list_comes_this_device_first() {
        let s = loaded();
        assert_eq!(names(&s), ["mac", "phone", "tablet"]);
        assert!(s.loaded() && !s.fetching() && s.wanted());
    }

    #[test]
    fn a_refused_revoke_fetches_again_and_a_fine_one_changes_nothing_more() {
        let mut s = loaded();
        let gone = s.revoke(&RevokeTarget::AllOthers);
        assert_eq!(gone.len(), 2);
        assert_eq!(names(&s), ["mac"], "off at once, never this device");
        s.asked_revoke(2);
        let refused = Err(BackendError::Api(ApiError::new(
            ErrorCode::Unavailable,
            "no",
        )));
        assert_eq!(
            s.replied(2, &refused),
            SessionsAnswer {
                changed: false,
                fetch_again: true
            }
        );
        let phone: DeviceSessionId = test_id("phone");
        assert_eq!(
            s.revoke(&RevokeTarget::One(phone)),
            Vec::new(),
            "gone already"
        );
        s.asked_revoke(3);
        assert_eq!(
            s.replied(3, &Ok(Reply::Identity(IdentityReply::SessionsRevoked(0)))),
            SessionsAnswer::default()
        );
    }

    /// C14 review: a fetch asked before a revoke, answered after it,
    /// doesn't bring the revoked session back, whether the revoke's answer
    /// came first or not; a refused revoke lets it come back.
    #[test]
    fn a_fetch_on_its_way_never_brings_a_revoked_session_back() {
        let all = || {
            sessions(vec![
                session("mac", true),
                session("phone", false),
                session("tablet", false),
            ])
        };
        let mut s = loaded();
        assert!(s.asked(10));
        let phone: DeviceSessionId = test_id("phone");
        assert_eq!(s.revoke(&RevokeTarget::One(phone)).len(), 1);
        s.asked_revoke(11);
        // The fetch was asked before the revoke reached the server.
        assert!(!s.replied(10, &all()).changed, "still off");
        assert_eq!(names(&s), ["mac", "tablet"]);
        assert_eq!(
            s.replied(11, &Ok(Reply::Identity(IdentityReply::SessionsRevoked(1)))),
            SessionsAnswer::default()
        );
        // A fetch answered after the revoke but asked before it.
        assert!(s.asked(12));
        assert!(!s.replied(12, &all()).changed);
        assert_eq!(names(&s), ["mac", "tablet"]);
        // Once the server no longer has it, it is forgotten.
        assert!(s.asked(13));
        s.replied(
            13,
            &sessions(vec![session("mac", true), session("tablet", false)]),
        );
        assert!(s.off.is_empty());

        // Refused: it comes back with the next fetch.
        let tablet: DeviceSessionId = test_id("tablet");
        assert_eq!(s.revoke(&RevokeTarget::One(tablet)).len(), 1);
        s.asked_revoke(14);
        let refused = Err(BackendError::Api(ApiError::new(ErrorCode::Forbidden, "no")));
        assert!(s.replied(14, &refused).fetch_again);
        assert!(s.asked(15));
        assert!(
            s.replied(
                15,
                &sessions(vec![session("mac", true), session("tablet", false)])
            )
            .changed
        );
        assert_eq!(names(&s), ["mac", "tablet"]);
    }

    #[test]
    fn pushes_add_and_remove_others_only() {
        let mut s = loaded();
        assert!(s.pushed(&Push::SessionOpened(session("laptop", false))));
        assert!(
            !s.pushed(&Push::SessionOpened(session("laptop", false))),
            "once"
        );
        assert_eq!(names(&s), ["mac", "laptop", "phone", "tablet"]);
        assert!(s.pushed(&Push::SessionRevoked {
            id: test_id("phone")
        }));
        assert!(
            !s.pushed(&Push::SessionRevoked { id: test_id("mac") }),
            "this device stays"
        );
        assert_eq!(names(&s), ["mac", "laptop", "tablet"]);
        // Not fetched yet: nothing to add to.
        let mut fresh = DeviceSessions::default();
        assert!(!fresh.pushed(&Push::SessionOpened(session("laptop", false))));
    }

    #[test]
    fn a_failed_fetch_keeps_the_list_and_says_why() {
        let mut s = loaded();
        assert!(s.asked(4));
        assert!(!s.asked(5), "already on its way");
        assert!(!s.replied(4, &sessions(Vec::new())).changed, "superseded");
        let failed = Err(BackendError::Api(ApiError::new(
            ErrorCode::Unavailable,
            "down",
        )));
        assert!(s.replied(5, &failed).changed);
        assert_eq!(s.error(), Some("down"));
        assert_eq!(names(&s), ["mac", "phone", "tablet"]);
    }
}
