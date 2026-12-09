//! Identity's commands and replies: where the person is signed in, and
//! people's profiles.

use super::{Command, Reply};
use crate::backend::{DeviceSession, DeviceSessionId, PersonId, Profile};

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
