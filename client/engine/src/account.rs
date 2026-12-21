//! Who is signed in (slice 3.1): signing in and out here, the server
//! ending a sign-in, and forgetting what was known of the person when it
//! changes. The browser flow is the host's; its secrets and checks are
//! [`crate::sign_in`].

use kizuna_client_core::backend::{ChannelId, PersonId, Profile, SignedOutReason};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::Workspaces;

use crate::{Effect, Engine, Notice, Outcome, Topic};

impl Engine {
    /// [`crate::Intent::SignedIn`]: keeps `account`, reconnects as it, and
    /// forgets what was known before (fetched again once the connection
    /// opens as this person).
    pub(crate) fn signed_in(&mut self, account: StoredSession) -> Outcome {
        if !self.live {
            return Outcome::Unchanged;
        }
        self.effects.push(Effect::KeepSession {
            account: account.clone(),
        });
        self.backend.set_session(Some(account.token.clone()));
        self.account = Some(account);
        self.signed_out = None;
        self.topics.mark(Topic::Account);
        self.sync_me();
        self.forget_person();
        Outcome::Done
    }

    /// [`crate::Intent::PrincipalChanged`]: the signed-in person changed at
    /// the server; kept too.
    pub(crate) fn principal_changed(&mut self, principal: Principal) -> Outcome {
        let Some(account) = &mut self.account else {
            return Outcome::Unchanged;
        };
        if account.principal == principal {
            return Outcome::Unchanged;
        }
        account.principal = principal;
        let account = account.clone();
        self.effects.push(Effect::KeepSession { account });
        self.topics.mark(Topic::Account);
        self.sync_me();
        Outcome::Done
    }

    /// [`crate::Intent::SignOut`]: forgets the session and this device's
    /// state for the person, goes on signed out, and ends it at the server.
    pub(crate) fn sign_out(&mut self) -> Outcome {
        if !self.live {
            return Outcome::Unchanged;
        }
        // Wiped even when nobody is signed in: whatever was left goes.
        self.effects.push(Effect::ForgetAccountState);
        let Some(account) = self.account.take() else {
            return Outcome::Done;
        };
        self.topics.mark(Topic::Account);
        self.effects.push(Effect::ForgetSession);
        self.effects.push(Effect::EndSession { account });
        self.backend.set_session(None);
        self.sync_me();
        self.forget_person();
        Outcome::Done
    }

    /// The server no longer takes the session (the connection already went
    /// on signed out): forget it, and what this device kept of the person.
    ///
    /// It is always about the session the engine last handed the backend:
    /// the backend drops one about an earlier session
    /// ([`kizuna_client_core::backend::Backend::set_session`]; the live one
    /// knows which token each connection used), so a late one from the
    /// connection before a sign-in never forgets the new account (C14
    /// review).
    pub(crate) fn server_signed_out(&mut self, reason: SignedOutReason) {
        // Signed out here already, or the simulation: nothing to forget.
        if !self.live || self.account.is_none() {
            return;
        }
        self.account = None;
        self.signed_out = Some(reason);
        self.topics.mark(Topic::Account);
        self.sync_me();
        self.forget_person();
        self.effects.push(Effect::ForgetSession);
        self.effects.push(Effect::ForgetAccountState);
        self.notices.push(Notice::SignedOut(reason));
    }

    /// Forgets what was known of the person: workspaces, channels,
    /// messages (your own on their way too, and the store they were kept
    /// in with the snapshots, wiped: O4, O5), people and their presence,
    /// sessions, preferences, layout, invites, DMs, threads and forums
    /// (someone else, or nobody, is signed in).
    pub(crate) fn forget_person(&mut self) {
        self.forget_kept_outbox();
        self.forget_snapshots();
        if self.workspaces != Workspaces::default() {
            self.workspaces.clear();
            self.topics.mark(Topic::Workspaces);
        }
        for workspace in self.channels.clear() {
            self.topics.mark(Topic::Channels(workspace));
        }
        let heads: Vec<ChannelId> = self.messages.head_channels().collect();
        let subscriptions = !self.messages.wanted().is_empty()
            || !self.messages.subscribed().is_empty()
            || !self.messages.refused().is_empty();
        for channel in self.messages.clear() {
            self.topics.mark(Topic::Messages(channel));
        }
        for channel in heads {
            self.topics.mark(Topic::Head(channel));
        }
        if subscriptions {
            self.topics.mark(Topic::Subscriptions);
        }
        // Compared whole: only on signing out or in.
        let before = self.people.clone();
        self.people.clear();
        if self.people != before {
            self.topics.mark(Topic::People);
        }
        if *self.sessions() != Default::default() {
            self.sessions.clear();
            self.topics.mark(Topic::Sessions);
        }
        if *self.settings() != Default::default() {
            self.settings.clear();
            self.topics.mark(Topic::Preferences);
        }
        if *self.layout() != Default::default() {
            self.layout.clear();
            self.topics.mark(Topic::Layout);
        }
        if *self.presences() != Default::default() {
            self.presences.clear();
            self.topics.mark(Topic::Presence);
        }
        if *self.invitations() != Default::default() {
            self.invitations.clear();
            self.topics.mark(Topic::Invitations);
        }
        self.forget_conversation();
        self.forget_messaging();
        self.forget_readstate();
        self.forget_media();
        self.forget_access();
        self.forget_compliance();
        // Nothing goes again for them.
        self.stop_retrying();
        self.forget_sync();
    }

    /// The people store's idea of who is signed in follows the account.
    /// The account's id enters here, from the sign-in (the identity API's
    /// text): one that isn't a UUID leaves nobody known (and is logged),
    /// never an empty id.
    pub(crate) fn sync_me(&mut self) {
        let me = match &self.account {
            None => None,
            Some(a) => match PersonId::parse(&a.principal.id) {
                // The rest of their profile, if known, stays.
                Ok(id) => Some(Profile {
                    username: a.principal.username.clone(),
                    display_name: a.principal.display_name.clone(),
                    ..self
                        .people
                        .me()
                        .filter(|me| me.id == id)
                        .cloned()
                        .unwrap_or_else(|| Profile::new(id, "", ""))
                }),
                Err(e) => {
                    self.effects
                        .push(Effect::Warn(format!("the signed-in person's id: {e}")));
                    None
                }
            },
        };
        self.presences.set_me(me.as_ref().map(|me| me.id));
        if self.people.set_me(me) {
            self.topics.mark(Topic::People);
        }
    }

    /// Who sends a message: the signed-in person (live, the account's; or
    /// the one the server welcomed), or in the simulation the mock's
    /// person (you are "ada" there). `None`: nobody, so nothing is sent.
    pub(crate) fn me_id(&self) -> Option<PersonId> {
        self.people
            .me()
            .map(|me| me.id)
            .or_else(|| self.server.as_ref().and_then(|s| s.principal_id))
            .or_else(|| (!self.live).then_some(kizuna_client_core::mock::ME_ID))
    }

    /// Who "you" are, as sends are written (the signed-in person, the one
    /// the server welcomed, or the mock's person in the simulation): what a
    /// view marks as yours ([`Topic::People`], [`Topic::Connection`]).
    #[must_use]
    pub fn me(&self) -> Option<PersonId> {
        self.me_id()
    }
}
