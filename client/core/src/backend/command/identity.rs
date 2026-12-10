//! Identity's commands and replies: where the person is signed in,
//! people's profiles and presence, and the person's own preferences,
//! layout, profile and status.

use super::{Command, Reply};
use crate::backend::{
    CustomStatus, DeviceSession, DeviceSessionId, LayoutPatch, LayoutState, PersonFound, PersonId,
    Preferences, PreferencesPatch, Presence, PresenceChange, Profile, ProfilePatch, WorkspaceId,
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
    /// The person's preferences and layout (`identity.fetch_preferences`,
    /// slice 3.6; after sign-in and on every signed-in connection not
    /// resumed).
    FetchPreferences,
    /// Changes the preferences (`identity.update_preferences`); the
    /// answer is all of them, now.
    UpdatePreferences(PreferencesPatch),
    /// Changes your profile (`identity.update_profile`, slice 3.4); the
    /// answer is your profile, now.
    UpdateProfile(ProfilePatch),
    /// Sets your custom status, or clears it (`identity.set_status`,
    /// slice 8.4); the answer is your profile, now.
    SetStatus(CustomStatus),
    /// Changes the layout (`identity.update_layout`, slice 3.6); the
    /// answer is all of it, now.
    UpdateLayout(LayoutPatch),
    /// Changes your presence (`identity.set_presence`, slice 8.1); the
    /// answer is your presence, now.
    SetPresence(PresenceChange),
    /// Watch exactly these people's presence from now on, on this
    /// connection (`identity.subscribe_presence`; empty: nobody).
    SubscribePresence { people: Vec<PersonId> },
    /// People on this server by name or @username
    /// (`identity.search_people`, slice 4.7); with `workspace`, whether
    /// each is in it or invited. `limit` 0: the server's.
    SearchPeople {
        query: String,
        workspace: Option<WorkspaceId>,
        limit: u32,
    },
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
    /// The preferences and the layout, as synced (the fetch's answer).
    Synced {
        preferences: Preferences,
        layout: LayoutState,
    },
    /// The preferences now (a change's answer).
    Preferences(Preferences),
    /// Your profile now (a profile or status change's answer).
    Profile(Profile),
    /// The layout now (a change's answer).
    Layout(LayoutState),
    /// Your presence now, as you see it.
    Presence(Presence),
    /// Each watched person's presence now (yourself as you see it).
    Presences(Vec<Presence>),
    /// The people found, best match first.
    People(Vec<PersonFound>),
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
