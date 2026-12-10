//! People (C19): the mock person's profile, status, layout and presence,
//! the mock people's profiles and presence, and finding them, as the
//! server answers (the contract's rules and words).

use kizuna_contract_identity::{people, presence, profiles, status};

use super::MockBackend;
use super::directory::invalid;
use crate::backend::{
    ApiError, CustomStatus, IdentityReply, LayoutPatch, LayoutState, PersonFound, PersonId,
    Presence, PresenceChange, PresenceState, Profile, ProfilePatch, WorkspaceId,
};
use crate::mock::{self, ME, PEOPLE, Person, person_id, person_with_id};

/// What identity keeps of the mock person beyond their sessions and
/// preferences, and what this connection watches.
#[derive(Debug, Clone)]
pub(super) struct People {
    /// The mock person's profile, as they changed it.
    me: Profile,
    /// Their layout (never changed: the defaults, version 0).
    layout: LayoutState,
    /// Their presence as they see it.
    presence: Presence,
    /// Whom this connection watches.
    watched: Vec<PersonId>,
}

impl Default for People {
    fn default() -> Self {
        let me = PEOPLE
            .iter()
            .find(|p| p.id == ME)
            .map_or_else(|| Profile::new(mock::ME_ID, ME, ME), profile_of);
        Self {
            presence: Presence {
                person: me.id,
                state: PresenceState::Online,
                dnd_until_ms: None,
                invisible: false,
            },
            me,
            layout: LayoutState::default(),
            watched: Vec::new(),
        }
    }
}

/// A mock person's profile as the server has it (their made-up time zones
/// aren't IANA names: left out).
fn profile_of(p: &Person) -> Profile {
    Profile {
        pronouns: p.pronouns.to_owned(),
        title: p.title.to_owned(),
        ..Profile::new(person_id(p.id), p.username, p.name)
    }
}

/// A mock person's presence as others see it.
fn presence_of(p: &Person) -> Presence {
    Presence {
        person: person_id(p.id),
        state: match p.presence {
            mock::Presence::Online => PresenceState::Online,
            mock::Presence::Idle => PresenceState::Idle,
            mock::Presence::DoNotDisturb => PresenceState::Dnd,
            mock::Presence::Offline => PresenceState::Offline,
        },
        dnd_until_ms: None,
        invisible: false,
    }
}

impl MockBackend {
    /// The layout as the fetch answers it.
    pub(super) fn layout(&self) -> LayoutState {
        self.people.layout.clone()
    }

    /// The mock people asked for (each once; unknown ids left out), as
    /// the server answers `identity.fetch_profiles`.
    pub(super) fn fetch_profiles(&self, ids: &[PersonId]) -> Result<IdentityReply, ApiError> {
        if ids.len() > profiles::PROFILES_MAX {
            return Err(invalid(profiles::TOO_MANY_PROFILES));
        }
        let mut out: Vec<Profile> = Vec::new();
        for id in ids {
            if out.iter().any(|p| p.id == *id) {
                continue;
            }
            if *id == self.people.me.id {
                out.push(self.people.me.clone());
            } else if let Some(p) = person_with_id(*id) {
                out.push(profile_of(p));
            }
        }
        Ok(IdentityReply::Profiles(out))
    }

    /// `identity.update_profile`: checked by the contract's rules, then
    /// kept; the answer is the profile now.
    pub(super) fn update_profile(
        &mut self,
        patch: &ProfilePatch,
    ) -> Result<IdentityReply, ApiError> {
        let change = profiles::checked(&patch.0).map_err(invalid)?;
        // Its picture (11.5, C24): one the person uploaded, or none.
        if let Some(next) = change.avatar {
            let next = next.map(crate::backend::AttachmentId::from_bytes);
            let kind = (crate::backend::media::PictureKind::Avatar, None);
            if !self.swap_picture(kind, self.people.me.avatar, next) {
                return Err(invalid(profiles::BAD_AVATAR));
            }
            self.people.me.avatar = next;
        }
        let me = &mut self.people.me;
        if let Some(name) = change.display_name {
            me.display_name = name;
        }
        if let Some(pronouns) = change.pronouns {
            me.pronouns = pronouns.unwrap_or_default();
        }
        if let Some(title) = change.title {
            me.title = title.unwrap_or_default();
        }
        if let Some(timezone) = change.timezone {
            me.timezone = timezone.unwrap_or_default();
        }
        if let Some(colour) = change.picture_colour {
            me.picture_colour = colour;
        }
        Ok(IdentityReply::Profile(me.clone()))
    }

    /// `identity.set_status` at the mock's wall time: checked by the
    /// contract's rules; no emoji and no text clears it.
    pub(super) fn set_custom_status(
        &mut self,
        asked: &CustomStatus,
    ) -> Result<IdentityReply, ApiError> {
        let kept = status::checked(&asked.to_wire(), self.now_ms).map_err(invalid)?;
        self.people.me.status = kept.map(|s| CustomStatus {
            emoji: s.emoji,
            text: s.text,
            expires_at_ms: s.expires_at_ms,
        });
        Ok(IdentityReply::Profile(self.people.me.clone()))
    }

    /// `identity.update_layout`: by the contract's rules; a change that
    /// changes nothing writes nothing.
    pub(super) fn update_layout(&mut self, patch: &LayoutPatch) -> Result<IdentityReply, ApiError> {
        let layout = &mut self.people.layout;
        if layout.apply(patch).map_err(invalid)? {
            layout.0.version += 1;
        }
        Ok(IdentityReply::Layout(layout.clone()))
    }

    /// `identity.set_presence`: what is set changes; the answer is the
    /// mock person's presence as they see it.
    pub(super) fn set_presence(
        &mut self,
        change: &PresenceChange,
    ) -> Result<IdentityReply, ApiError> {
        change.check().map_err(invalid)?;
        let mine = &mut self.people.presence;
        if let Some(state) = change.state.filter(|s| *s != PresenceState::Unspecified) {
            mine.state = state;
            mine.dnd_until_ms = change.dnd_until_ms.filter(|_| state == PresenceState::Dnd);
        }
        if let Some(invisible) = change.invisible {
            mine.invisible = invisible;
        }
        Ok(IdentityReply::Presence(*mine))
    }

    /// `identity.subscribe_presence`: watch exactly these from now on;
    /// the answer is each one's presence now, by id as the server lists
    /// them (unknown ids left out). The limit counts what was asked.
    pub(super) fn subscribe_presence(
        &mut self,
        asked: &[PersonId],
    ) -> Result<IdentityReply, ApiError> {
        if asked.len() > presence::WATCH_MAX {
            return Err(invalid(presence::TOO_MANY_PEOPLE));
        }
        let mut watched: Vec<PersonId> = Vec::new();
        for id in asked {
            if !watched.contains(id) {
                watched.push(*id);
            }
        }
        let mut now: Vec<Presence> = watched
            .iter()
            .filter_map(|id| {
                if *id == self.people.me.id {
                    Some(self.people.presence)
                } else {
                    person_with_id(*id).map(presence_of)
                }
            })
            .collect();
        now.sort_by_key(|p| p.person);
        self.people.watched = watched;
        Ok(IdentityReply::Presences(now))
    }

    /// `identity.search_people`: the mock people whose @username or name
    /// starts with the query, never the asker, an exact @username first.
    /// With a workspace (one of the mock person's), whether each is in it
    /// or holds a personal invite to it.
    pub(super) fn search_people(
        &self,
        query: &str,
        workspace: Option<WorkspaceId>,
        limit: u32,
    ) -> Result<IdentityReply, ApiError> {
        let q = people::query(query).map_err(invalid)?.to_lowercase();
        if let Some(w) = workspace
            && !self.workspaces.iter().any(|have| have.id == w)
        {
            return Err(super::directory::forbidden(
                kizuna_contract_directory::NOT_A_MEMBER,
            ));
        }
        let limit = match limit {
            0 => people::PEOPLE_DEFAULT,
            n => n.min(people::PEOPLE_MAX),
        };
        let mut found: Vec<&Person> = PEOPLE
            .iter()
            .filter(|p| p.id != ME)
            .filter(|p| p.username.starts_with(&q) || p.name.to_lowercase().starts_with(&q))
            .collect();
        found.sort_by_key(|p| (p.username != q, p.name.to_lowercase()));
        Ok(IdentityReply::People(
            found
                .into_iter()
                .take(usize::try_from(limit).unwrap_or(usize::MAX))
                .map(|p| {
                    let id = person_id(p.id);
                    PersonFound {
                        profile: profile_of(p),
                        member: workspace.is_some_and(|w| self.is_member(w, id)),
                        invited: workspace.is_some_and(|w| self.invited(w, id)),
                    }
                })
                .collect(),
        ))
    }
}

impl People {
    /// The mock person's presence as they see it (C23: an alert skips do
    /// not disturb).
    pub(super) fn mine(&self) -> Presence {
        self.presence
    }
}
