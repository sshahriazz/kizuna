//! Identity's commands and replies: where the person is signed in, and
//! people's profiles.

use super::{Command, Reply};
use crate::backend::{
    DeviceSession, DeviceSessionId, PersonId, Preferences, PreferencesPatch, Profile,
};

/// What the app asks identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityCommand {
    /// Where the person is signed in (`identity.fetch_sessions`, slice 3.3).
    FetchSessions,
    /// Sign out other sessions (`identity.revoke_session`).
    RevokeSessions(RevokeTarget),
    /// These people's profiles (`identity.fetch_profiles`; at most
    /// [`profiles::PROFILES_MAX`](crate::backend::profiles::PROFILES_MAX)
    /// ids). Ids the person may not see are left out of the answer, like
    /// unknown ones.
    FetchProfiles { ids: Vec<PersonId> },
    /// The person's preferences (`identity.fetch_preferences`, slice 3.6;
    /// after sign-in and on every signed-in connection).
    FetchPreferences,
    /// Changes the preferences (`identity.update_preferences`); the
    /// answer is all of them, now.
    UpdatePreferences(PreferencesPatch),
}

/// Which sessions [`IdentityCommand::RevokeSessions`] signs out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeTarget {
    /// One, by [`DeviceSession::id`].
    One(DeviceSessionId),
    /// Every one but this device's.
    AllOthers,
}

/// Identity's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityReply {
    /// Every active session, this device first.
    Sessions(Vec<DeviceSession>),
    /// How many sessions were signed out (0: they already were).
    SessionsRevoked(u32),
    /// The profiles asked for that the person may see.
    Profiles(Vec<Profile>),
    /// The preferences now (both preference commands answer with them).
    Preferences(Preferences),
}

impl From<IdentityCommand> for Command {
    fn from(command: IdentityCommand) -> Self {
        Self::Identity(command)
    }
}

impl From<IdentityReply> for Reply {
    fn from(reply: IdentityReply) -> Self {
        Self::Identity(reply)
    }
}
