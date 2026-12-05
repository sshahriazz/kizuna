//! What can be allowed (docs/03-DATABASE-DESIGN.md §5.3). Names are stored
//! (`access.workspace_grants.capability`, `access.channel_access.rule`) and
//! are the SpiceDB schema's, so they never change.

use std::fmt;

/// A workspace-wide capability: a row of Settings → Roles ("who can do
/// what"), granted to roles or people. The owner has all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Capability {
    ManageWorkspace,
    ManageRoles,
    /// Create channels (slice 5.1); the creator manages what they make.
    CreateChannels,
    /// Manage every channel (settings, access, categories).
    ManageChannels,
    ManageMessages,
    PinMessages,
    MentionEveryone,
    KickMembers,
    BanMembers,
    TimeoutMembers,
    ManageInvites,
    ViewAuditLog,
    ManageIntegrations,
    ManageCompliance,
}

impl Capability {
    pub const ALL: [Self; 14] = [
        Self::ManageWorkspace,
        Self::ManageRoles,
        Self::CreateChannels,
        Self::ManageChannels,
        Self::ManageMessages,
        Self::PinMessages,
        Self::MentionEveryone,
        Self::KickMembers,
        Self::BanMembers,
        Self::TimeoutMembers,
        Self::ManageInvites,
        Self::ViewAuditLog,
        Self::ManageIntegrations,
        Self::ManageCompliance,
    ];

    /// Its name: the workspace permission in the schema, and what's stored.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ManageWorkspace => "manage_workspace",
            Self::ManageRoles => "manage_roles",
            Self::CreateChannels => "create_channels",
            Self::ManageChannels => "manage_channels",
            Self::ManageMessages => "manage_messages",
            Self::PinMessages => "pin_messages",
            Self::MentionEveryone => "mention_everyone",
            Self::KickMembers => "kick_members",
            Self::BanMembers => "ban_members",
            Self::TimeoutMembers => "timeout_members",
            Self::ManageInvites => "manage_invites",
            Self::ViewAuditLog => "view_audit_log",
            Self::ManageIntegrations => "manage_integrations",
            Self::ManageCompliance => "manage_compliance",
        }
    }

    /// The relation its grants are written to (`ban_members_grant`).
    #[must_use]
    pub fn relation(self) -> String {
        format!("{}_grant", self.name())
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Who a channel lists for each part of its access (the channel's Access
/// screen): people, roles, or both, each optionally until a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// Who can see it (everyone in the workspace for a public channel).
    Viewer,
    /// Who can post in it (everyone who can see it, by default).
    Poster,
    /// Who manages it: its settings, access, messages and mutes.
    Manager,
}

impl Rule {
    pub const ALL: [Self; 3] = [Self::Viewer, Self::Poster, Self::Manager];

    /// Its relation in the schema, and what's stored.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Poster => "poster",
            Self::Manager => "manager",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }
}

/// What can be checked on a channel (and its threads).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChannelPermission {
    /// See it and read its history.
    View,
    /// Post, reply in threads, start threads, attach files.
    Post,
    React,
    Pin,
    /// Delete or hide other people's messages.
    ManageMessages,
    MentionEveryone,
    /// Mute someone in it.
    Mute,
    /// Change its settings and who can see, post or manage it.
    Manage,
}

impl ChannelPermission {
    pub const ALL: [Self; 8] = [
        Self::View,
        Self::Post,
        Self::React,
        Self::Pin,
        Self::ManageMessages,
        Self::MentionEveryone,
        Self::Mute,
        Self::Manage,
    ];

    /// Its permission in the schema.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Post => "post",
            Self::React => "react",
            Self::Pin => "pin",
            Self::ManageMessages => "manage_messages",
            Self::MentionEveryone => "mention_everyone",
            Self::Mute => "mute",
            Self::Manage => "manage",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

impl fmt::Display for ChannelPermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_are_unique() {
        for c in Capability::ALL {
            assert_eq!(Capability::from_name(c.name()), Some(c));
        }
        for r in Rule::ALL {
            assert_eq!(Rule::from_name(r.name()), Some(r));
        }
        for p in ChannelPermission::ALL {
            assert_eq!(ChannelPermission::from_name(p.name()), Some(p));
        }
        let mut names: Vec<&str> = Capability::ALL.iter().map(|c| c.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Capability::ALL.len());
    }
}
