//! Identity on the wire: where the person is signed in (slice 3.3),
//! people's profiles (6.1) and the person's preferences (3.6).

use kizuna_client_core::backend::{
    DeviceSession, IdError, IdentityCommand, IdentityReply, Preferences, Profile, Push,
    RevokeTarget,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_identity::{preferences, profiles, sessions};

use super::ids::{all, id, to_wire};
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
    }
}

/// Every identity command is the server's.
pub(super) fn on_server(command: &IdentityCommand) -> bool {
    match command {
        IdentityCommand::FetchSessions
        | IdentityCommand::RevokeSessions(_)
        | IdentityCommand::FetchProfiles { .. }
        | IdentityCommand::FetchPreferences
        | IdentityCommand::UpdatePreferences(_) => true,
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
            IdentityReply::Preferences(Preferences(synced.preferences.unwrap_or_default()))
        }
        IdentityCommand::UpdatePreferences(_) => {
            let now: preferences::Preferences = decode(any, preferences::PREFERENCES_TYPE)?;
            IdentityReply::Preferences(Preferences(now))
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

/// A profile as the app keeps it.
fn profile(p: profiles::Profile) -> Result<Profile, IdError> {
    Ok(Profile {
        id: id(&p.principal_id)?,
        username: p.username,
        display_name: p.display_name,
    })
}
