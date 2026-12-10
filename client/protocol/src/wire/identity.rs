//! Identity on the wire: where the person is signed in (slice 3.3),
//! people's profiles (6.1, 3.4) and status (8.4), the person's
//! preferences and layout (3.6), presence (8.1) and finding people (4.7).

use kizuna_client_core::backend::{
    CustomStatus, DeviceSession, IdError, IdentityCommand, IdentityReply, LayoutState, PersonFound,
    Preferences, Presence, PresenceState, Profile, Push, RevokeTarget,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_identity::{people, preferences, presence, profiles, sessions, status};

use super::ids::{all, id, optional_id, to_wire};
use super::{Fault, Request, decode};

pub(super) fn request(command: &IdentityCommand) -> Request {
    match command {
        IdentityCommand::FetchSessions => {
            Request::new(sessions::FETCH_SESSIONS, &sessions::FetchSessions {})
        }
        IdentityCommand::RevokeSessions(target) => Request::new(
            sessions::REVOKE_SESSION,
            &sessions::RevokeSession {
                target: Some(match target {
                    RevokeTarget::One(id) => sessions::Target::SessionId(id.to_wire()),
                    RevokeTarget::AllOthers => sessions::Target::AllOthers(true),
                }),
            },
        ),
        IdentityCommand::FetchProfiles { ids } => Request::new(
            profiles::FETCH_PROFILES,
            &profiles::FetchProfiles {
                principal_ids: to_wire(ids),
            },
        ),
        IdentityCommand::FetchPreferences => Request::new(
            preferences::FETCH_PREFERENCES,
            &preferences::FetchPreferences {},
        ),
        IdentityCommand::UpdatePreferences(patch) => {
            Request::new(preferences::UPDATE_PREFERENCES, &patch.to_wire())
        }
        IdentityCommand::UpdateProfile(patch) => Request::new(profiles::UPDATE_PROFILE, &patch.0),
        IdentityCommand::SetStatus(s) => Request::new(status::SET_STATUS, &s.to_wire()),
        IdentityCommand::UpdateLayout(patch) => Request::new(preferences::UPDATE_LAYOUT, &patch.0),
        IdentityCommand::SetPresence(change) => Request::new(
            presence::SET_PRESENCE,
            &presence::SetPresence {
                state: change.state.unwrap_or(PresenceState::Unspecified).into(),
                dnd_until_ms: change.dnd_until_ms.unwrap_or(0),
                invisible: change.invisible,
                away: change.away,
            },
        ),
        IdentityCommand::SubscribePresence { people } => Request::new(
            presence::SUBSCRIBE_PRESENCE,
            &presence::SubscribePresence {
                principal_ids: to_wire(people),
            },
        ),
        IdentityCommand::SearchPeople {
            query,
            workspace,
            limit,
        } => Request::new(
            people::SEARCH_PEOPLE,
            &people::SearchPeople {
                query: query.clone(),
                workspace_id: optional_id(*workspace),
                limit: *limit,
            },
        ),
    }
}

pub(super) fn reply(command: &IdentityCommand, any: &Any) -> Result<IdentityReply, Fault> {
    Ok(match command {
        IdentityCommand::FetchSessions => {
            let list: sessions::SessionList = decode(any, sessions::SESSION_LIST_TYPE)?;
            IdentityReply::Sessions(all(list.sessions, device_session)?)
        }
        IdentityCommand::RevokeSessions(_) => {
            let done: sessions::SessionsRevoked = decode(any, sessions::SESSIONS_REVOKED_TYPE)?;
            IdentityReply::SessionsRevoked(done.revoked)
        }
        IdentityCommand::FetchProfiles { .. } => {
            let list: profiles::Profiles = decode(any, profiles::PROFILES_TYPE)?;
            IdentityReply::Profiles(all(list.profiles, profile)?)
        }
        IdentityCommand::FetchPreferences => {
            let synced: preferences::SyncedPreferences = decode(any, preferences::SYNCED_TYPE)?;
            // Never changed: the defaults (the server sends them, version 0).
            IdentityReply::Synced {
                preferences: Preferences(synced.preferences.unwrap_or_default()),
                layout: LayoutState(synced.layout.unwrap_or_default()),
            }
        }
        IdentityCommand::UpdatePreferences(_) => {
            let now: preferences::Preferences = decode(any, preferences::PREFERENCES_TYPE)?;
            IdentityReply::Preferences(Preferences(now))
        }
        IdentityCommand::UpdateProfile(_) | IdentityCommand::SetStatus(_) => {
            let now: profiles::Profile = decode(any, profiles::PROFILE_TYPE)?;
            IdentityReply::Profile(profile(now)?)
        }
        IdentityCommand::UpdateLayout(_) => {
            let now: preferences::LayoutState = decode(any, preferences::LAYOUT_TYPE)?;
            IdentityReply::Layout(LayoutState(now))
        }
        IdentityCommand::SetPresence(_) => {
            let now: presence::Presence = decode(any, presence::PRESENCE_TYPE)?;
            IdentityReply::Presence(presence_of(&now)?)
        }
        IdentityCommand::SubscribePresence { .. } => {
            let now: presence::Presences = decode(any, presence::PRESENCES_TYPE)?;
            IdentityReply::Presences(
                now.presences
                    .iter()
                    .map(presence_of)
                    .collect::<Result<_, _>>()?,
            )
        }
        IdentityCommand::SearchPeople { .. } => {
            let found: people::People = decode(any, people::PEOPLE_TYPE)?;
            IdentityReply::People(all(found.people, person_found)?)
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        sessions::SESSION_OPENED => sessions::SessionOpened::decode(payload)
            .ok()
            .and_then(|o| o.session)
            .map(device_session)
            .transpose()?
            .map(Push::SessionOpened),
        sessions::SESSION_REVOKED => match sessions::SessionRevoked::decode(payload) {
            Ok(gone) => Some(Push::SessionRevoked {
                id: id(&gone.session_id)?,
            }),
            Err(_) => None,
        },
        preferences::PREFERENCES_UPDATED => preferences::PreferencesUpdated::decode(payload)
            .ok()
            .and_then(|u| u.preferences)
            .map(|p| Push::PreferencesUpdated(Preferences(p))),
        preferences::LAYOUT_UPDATED => preferences::LayoutUpdated::decode(payload)
            .ok()
            .and_then(|u| u.layout)
            .map(|l| Push::LayoutUpdated(LayoutState(l))),
        profiles::PROFILE_UPDATED => profiles::ProfileUpdated::decode(payload)
            .ok()
            .and_then(|u| u.profile)
            .map(profile)
            .transpose()?
            .map(Push::ProfileUpdated),
        presence::PRESENCE_CHANGED => match presence::Presence::decode(payload) {
            Ok(p) => Some(Push::PresenceChanged(presence_of(&p)?)),
            Err(_) => None,
        },
        _ => None,
    })
}

/// A session as the app keeps it.
fn device_session(s: sessions::Session) -> Result<DeviceSession, IdError> {
    Ok(DeviceSession {
        id: id(&s.id)?,
        platform: s.platform(),
        device_name: s.device_name,
        app_version: s.app_version,
        place: s.place,
        last_seen_at_ms: s.last_seen_at_ms,
        is_current: s.is_current,
    })
}

/// A profile as the app keeps it: a status with nothing in it is none.
fn profile(p: profiles::Profile) -> Result<Profile, IdError> {
    let status = p
        .status
        .filter(|s| !s.emoji.is_empty() || !s.text.is_empty())
        .map(|s| CustomStatus {
            emoji: s.emoji,
            text: s.text,
            expires_at_ms: (s.expires_at_ms > 0).then_some(s.expires_at_ms),
        });
    Ok(Profile {
        pronouns: p.pronouns,
        title: p.title,
        timezone: p.timezone,
        picture_colour: p.picture_colour,
        status,
        avatar: super::ids::maybe_id(&p.avatar_id)?,
        ..Profile::new(id(&p.principal_id)?, p.username, p.display_name)
    })
}

/// A presence as the app keeps it (0: no end).
fn presence_of(p: &presence::Presence) -> Result<Presence, IdError> {
    Ok(Presence {
        person: id(&p.principal_id)?,
        state: p.state(),
        dnd_until_ms: (p.dnd_until_ms > 0).then_some(p.dnd_until_ms),
        invisible: p.invisible,
    })
}

/// Someone a search found.
fn person_found(p: people::PersonFound) -> Result<PersonFound, IdError> {
    Ok(PersonFound {
        // A found person without a profile has no id: not understood.
        profile: profile(p.profile.unwrap_or_default())?,
        member: p.member,
        invited: p.invited,
    })
}
