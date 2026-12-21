//! The directory beyond the person's own list (C19): changing a
//! workspace (slice 4.6), who is in it (7.4, 4.3) and who leaves (4.5),
//! personal invites (4.7) and Discover (4.8). The contract owns each rule
//! and each word; these are the shapes the app keeps.

use kizuna_contract_directory as wire;

use super::{
    ChannelId, HeldRole, PersonId, RoleId, WorkspaceId, WorkspaceKind, WorkspaceVisibility,
};

/// What a community is about (the contract's list; unspecified: not
/// given).
pub use wire::Category as WorkspaceCategory;
/// How someone stopped being a member: left, kicked or banned.
pub use wire::Departure;

/// Limits and the server's words for the directory's commands, for forms
/// to check before sending and to show what the server would.
pub mod limits {
    /// A workspace icon that isn't one (11.5, C24).
    pub use kizuna_contract_directory::BAD_ICON;
    pub use kizuna_contract_directory::category::{
        BAD_LANGUAGE, LANGUAGE_TAG_MAX, LISTING_OWNER_ONLY, language_tag,
    };
    pub use kizuna_contract_directory::discover::{
        DISCOVER_PAGE_DEFAULT, DISCOVER_PAGE_MAX, DISCOVER_QUERY_MAX, HIDDEN_PAGE_MAX, NOT_LISTED,
        NOT_SERVER_ADMIN, QUERY_TOO_LONG as DISCOVER_QUERY_TOO_LONG, TEAMS_ARE_PRIVATE,
        VISIBILITY_OWNER_ONLY,
    };
    pub use kizuna_contract_directory::{
        BAD_ICON_COLOUR, BAD_INVITEES, DESCRIPTION_MAX, DESCRIPTION_TOO_LONG, ICON_COLOURS,
        INVITE_MEMBERS_MAX, KICK_YOURSELF, MEMBER_QUERY_MAX, MEMBERS_PAGE_MAX, NAMED_TWICE,
        NO_KICK, NO_MANAGE, NOT_A_MEMBER, OWNER_NOT_KICKED, OWNER_ONLY, OWNER_STAYS,
        QUERY_TOO_LONG, REASON_MAX, REASON_TOO_LONG, REORDER_MAX, TOO_MANY_MEMBERS,
        TOO_MANY_WORKSPACES, TRANSFER_TO_YOURSELF, workspace_description,
    };
}

/// What a workspace says about itself beyond its name (the catalog's
/// `Workspace.description`, with its icon colour, category and language):
/// Overview (4.6) and Discover (4.8).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceAbout {
    /// Empty: not given.
    pub description: String,
    /// 0 to [`limits::ICON_COLOURS`] − 1; `None`: the default.
    pub icon_colour: Option<u32>,
    /// A community's; unspecified: not given.
    pub category: WorkspaceCategory,
    /// A BCP 47 tag (`pt-BR`); empty: not given.
    pub language: String,
    /// Its uploaded icon (11.5, C24), read like a file; `None`: its
    /// initials on the icon colour.
    pub icon: Option<super::AttachmentId>,
}

/// A change to a workspace's settings (`directory.update_workspace`):
/// what is set changes, the rest stays. A team's default channels and
/// link cards come with their slices (C21, C22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceChange {
    pub workspace: WorkspaceId,
    pub name: Option<String>,
    /// Empty clears it.
    pub description: Option<String>,
    /// `Some(None)`: back to the default colour.
    pub icon_colour: Option<Option<u32>>,
    /// An icon picture of this workspace the person uploaded
    /// (`media.begin_picture`, C24); `Some(None)` removes the icon.
    pub icon: Option<Option<super::AttachmentId>>,
    /// Where new members land: a channel every member can see.
    pub default_channel: Option<ChannelId>,
    /// The owner's, a community's only.
    pub visibility: Option<WorkspaceVisibility>,
    /// The owner's, a community's only; unspecified clears it.
    pub category: Option<WorkspaceCategory>,
    /// The owner's, a community's only; empty clears it.
    pub language: Option<String>,
}

impl WorkspaceChange {
    /// A change to `workspace` that changes nothing yet.
    #[must_use]
    pub fn of(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            name: None,
            description: None,
            icon_colour: None,
            icon: None,
            default_channel: None,
            visibility: None,
            category: None,
            language: None,
        }
    }

    /// Checked by the contract's rules, the server's own (who may change
    /// what is the server's to say).
    ///
    /// # Errors
    /// The first field that breaks its rule, in the server's words.
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(name) = &self.name {
            wire::workspace_name(name)?;
        }
        if let Some(description) = &self.description {
            wire::workspace_description(description)?;
        }
        if let Some(Some(colour)) = self.icon_colour
            && colour >= wire::ICON_COLOURS
        {
            return Err(wire::BAD_ICON_COLOUR);
        }
        if let Some(language) = &self.language {
            wire::category::language_tag(language)?;
        }
        Ok(())
    }
}

/// Who `directory.fetch_members` asks for: a workspace's members, found
/// by name, a page at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberQuery {
    pub workspace: WorkspaceId,
    /// Empty: everyone; at most [`limits::MEMBER_QUERY_MAX`] characters.
    pub query: String,
    /// Matches to skip (the next page).
    pub offset: u32,
    /// 0: the server's page ([`wire::MEMBERS_PAGE_DEFAULT`]).
    pub limit: u32,
    /// Only these people (a profile card's roles); empty: everyone.
    pub people: Vec<PersonId>,
    /// The member list's order: in groups by hoisted role (4.3).
    pub by_group: bool,
    /// Only those who hold this workspace capability now (one of
    /// [`CAPABILITIES`](super::access::CAPABILITIES): the owner, and whoever
    /// it is granted to, directly or by a role, not timed out); empty:
    /// everyone. Transfer ownership's finder asks for `manage_workspace`.
    pub capability: String,
}

impl MemberQuery {
    /// Everyone in `workspace`, from the first.
    #[must_use]
    pub fn everyone(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            query: String::new(),
            offset: 0,
            limit: 0,
            people: Vec::new(),
            by_group: false,
            capability: String::new(),
        }
    }

    /// Those in `workspace` who hold `capability` (one of
    /// [`CAPABILITIES`](super::access::CAPABILITIES)), from the first:
    /// `holding(workspace, "manage_workspace")` lists who ownership can be
    /// handed to (and the owner).
    #[must_use]
    pub fn holding(workspace: WorkspaceId, capability: &str) -> Self {
        Self {
            capability: capability.to_owned(),
            ..Self::everyone(workspace)
        }
    }
}

/// A member of a workspace (the catalog's `Member`), as the picker and
/// the member list show them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub person: PersonId,
    /// Empty until the person has chosen one.
    pub username: String,
    pub display_name: String,
    /// Their name in this workspace; empty: none.
    pub nickname: String,
    pub joined_at_ms: i64,
    /// The roles they hold, most senior first (the base role left out).
    pub roles: Vec<RoleId>,
    /// When each of `roles` ends, in the same order (Unix ms; `None`: for
    /// good), as every member is told (O8). `None` when the server didn't
    /// say (one from before O8 sends no ends while `roles` isn't empty):
    /// then the set can't be sent back whole without making a timed role
    /// permanent. [`Member::held`] pairs them.
    pub role_until_ms: Option<Vec<Option<i64>>>,
    /// In a grouped page: the group they are listed in (`None`:
    /// "Members").
    pub group: Option<RoleId>,
    /// In a timeout until then (Unix ms); only for those who may time
    /// members out.
    pub timed_out_until_ms: Option<i64>,
    /// Still has to agree to the rules (only for moderators).
    pub awaiting_rules: bool,
    /// When they agreed to the rules (Unix ms; only for moderators).
    pub rules_agreed_at_ms: Option<i64>,
}

impl Member {
    /// The roles they hold with when each ends, most senior first: what
    /// `access.set_member_roles` takes back whole. `None` when the server
    /// didn't say when they end.
    #[must_use]
    pub fn held(&self) -> Option<Vec<HeldRole>> {
        let ends = self.role_until_ms.as_ref()?;
        (ends.len() == self.roles.len()).then(|| {
            self.roles
                .iter()
                .zip(ends)
                .map(|(role, until_ms)| HeldRole {
                    role: *role,
                    until_ms: *until_ms,
                })
                .collect()
        })
    }
}

/// A heading of the member list: a hoisted role (`None`: everyone
/// without one, "Members") and how many match in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberGroup {
    pub role: Option<RoleId>,
    pub total: u32,
}

/// One page of members.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemberPage {
    pub members: Vec<Member>,
    /// How many match in all.
    pub total: u32,
    /// With `by_group`: every group with a match, in list order.
    pub groups: Vec<MemberGroup>,
}

/// Someone stopped being a member (`directory.member_left`, and the
/// answer to leaving or kicking).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberLeft {
    pub workspace: WorkspaceId,
    pub person: PersonId,
    pub departure: Departure,
    /// A kick's reason; empty otherwise.
    pub reason: String,
    /// Members now; 0 when they were gone already (nothing changed).
    pub member_count: u32,
}

/// An invite to you (4.7), as your Inbox shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalInvite {
    pub code: String,
    pub workspace: WorkspaceId,
    pub workspace_name: String,
    pub kind: WorkspaceKind,
    pub member_count: u32,
    pub icon_colour: Option<u32>,
    pub invited_by: PersonId,
    pub invited_by_name: String,
    pub created_at_ms: i64,
    /// `None`: never.
    pub expires_at_ms: Option<i64>,
}

/// What became of each person `directory.invite_members` named.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvitesSent {
    /// Invited now.
    pub invited: Vec<PersonId>,
    /// In the workspace already.
    pub members: Vec<PersonId>,
    /// Holding a personal invite already.
    pub invited_before: Vec<PersonId>,
    /// Banned, or no such person.
    pub not_invited: Vec<PersonId>,
}

/// A community listed on Discover (the catalog's `DiscoverListing`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverListing {
    pub id: WorkspaceId,
    pub name: String,
    pub description: String,
    pub icon_colour: Option<u32>,
    pub member_count: u32,
    pub created_at_ms: i64,
    /// You are a member already.
    pub joined: bool,
    pub category: WorkspaceCategory,
    pub language: String,
}

/// What `directory.discover_workspaces` asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscoverQuery {
    /// Empty: all of them; at most [`limits::DISCOVER_QUERY_MAX`]
    /// characters.
    pub query: String,
    pub offset: u32,
    /// 0: the server's page ([`limits::DISCOVER_PAGE_DEFAULT`]).
    pub limit: u32,
    /// Unspecified: any.
    pub category: WorkspaceCategory,
    /// Empty: any.
    pub language: String,
}

/// What a stranger sees of a listed community before joining.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePreview {
    pub listing: DiscoverListing,
    /// Its channels everyone there can see, in sidebar order (names only).
    pub channel_names: Vec<String>,
    /// Newcomers agree to its rules before they post.
    pub rules_screening: bool,
}

/// A community hidden from Discover (a server admin's list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenListing {
    pub listing: DiscoverListing,
    pub hidden_at_ms: i64,
    /// The server admin who hid it, if known.
    pub hidden_by: Option<PersonId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Id;

    #[test]
    fn a_workspace_change_is_checked_as_the_server_checks_it() {
        let mut change = WorkspaceChange::of(Id::from_u128(1));
        assert_eq!(change.check(), Ok(()));
        change.icon_colour = Some(Some(limits::ICON_COLOURS));
        assert_eq!(change.check(), Err(limits::BAD_ICON_COLOUR));
        change.icon_colour = Some(None);
        change.description = Some("é".repeat(limits::DESCRIPTION_MAX + 1));
        assert_eq!(change.check(), Err(limits::DESCRIPTION_TOO_LONG));
        change.description = Some("Books".into());
        change.language = Some("not a tag".into());
        assert_eq!(change.check(), Err(limits::BAD_LANGUAGE));
        change.language = Some("pt-br".into());
        change.name = Some("   ".into());
        assert!(change.check().is_err(), "an empty name");
        change.name = Some("Book club".into());
        assert_eq!(change.check(), Ok(()));
    }
}
