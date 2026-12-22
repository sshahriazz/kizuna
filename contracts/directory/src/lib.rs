//! Contract for workspaces (slice 4.1; docs/03 §5.2) and invites (4.2):
//! the protobuf payloads of the directory commands and events on the
//! WebSocket gateway, from `proto/kizuna/directory/v1/workspaces.proto`,
//! `invites.proto`, `members.proto` (7.4) and `discover.proto` (4.8,
//! [`discover`]; the op tables are there), and the invite preview's JSON
//! ([`invites`]).
//!
//! A workspace is created from its kind's template (roles, grants,
//! channels; docs/design/workspace-kinds.md), owned by the person who made
//! it. Who may create one is the server's [`Policy`].

/// Generated from `proto/kizuna/directory/v1/workspaces.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.directory.v1.rs"));
}

pub use generated::{
    AcceptInvite, Channel, ChannelIds, CreateInvite, CreateWorkspace, DeclineInvite, Departure,
    FetchInvites, FetchMembers, FetchMyInvites, FetchMyWorkspaces, Invite, InviteMembers, Invites,
    InvitesSent, KickMember, Kind, LeaveWorkspace, Member, MemberGroup, MemberJoined, MemberLeft,
    Members, Membership, MyInvites, MyWorkspaces, PersonalInvite, Policy, ReorderWorkspaces,
    RevokeInvite, TransferOwnership, UpdateWorkspace, Visibility, Workspace, WorkspaceCreated,
    WorkspaceCreation, WorkspaceOrder, WorkspaceUpdated,
};
pub use prost::Message;

pub mod category;
pub use category::Category;

pub mod discover;

pub mod invites;

pub mod links;

/// `Command.type`: [`FetchMembers`] → [`Members`] (an active member).
pub const FETCH_MEMBERS: &str = "directory.fetch_members";
/// [`Members`] as the reply's `Any`.
pub const MEMBERS_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.Members";
/// The most members one page holds.
pub const MEMBERS_PAGE_MAX: u32 = 100;
/// A page's size when the app doesn't say (the picker shows 8).
pub const MEMBERS_PAGE_DEFAULT: u32 = 50;
/// The longest member search, in characters.
pub const MEMBER_QUERY_MAX: usize = 64;
/// Asked about a workspace the caller isn't an active member of (or that
/// doesn't exist: the same answer).
pub const NOT_A_MEMBER: &str = "You're not a member of this workspace.";
/// A search longer than [`MEMBER_QUERY_MAX`].
pub const QUERY_TOO_LONG: &str = "Search for at most 64 characters.";
/// More than [`MEMBERS_PAGE_MAX`] people named in `FetchMembers.principal_ids`.
pub const TOO_MANY_MEMBERS: &str = "Too many people at once.";
/// `FetchMembers.capability` that isn't a workspace capability's name
/// (contracts/authz `Capability`).
pub const UNKNOWN_CAPABILITY: &str = "That isn't a permission members can hold.";
/// `FetchMembers.capability` asked by someone who is neither the owner
/// nor may time members out or manage roles (it would tell them who is
/// timed out).
pub const NO_CAPABILITY_FILTER: &str =
    "Only the owner, moderators and role managers can list who holds a permission.";

/// `Command.type`: [`UpdateWorkspace`] → [`Workspace`] (4.6: needs
/// manage_workspace).
pub const UPDATE_WORKSPACE: &str = "directory.update_workspace";
/// `Command.type`: [`TransferOwnership`] → [`Workspace`] (4.6: the owner,
/// to a member who may manage the workspace).
pub const TRANSFER_OWNERSHIP: &str = "directory.transfer_ownership";
/// `Event.type`: [`WorkspaceUpdated`], to every member.
pub const WORKSPACE_UPDATED: &str = "directory.workspace_updated";
/// The longest description, in characters.
pub const DESCRIPTION_MAX: usize = 500;
/// The palette's size: icon colours 0 to 7.
pub const ICON_COLOURS: u32 = 8;
/// Changing the workspace without manage_workspace.
pub const NO_MANAGE: &str = "You can't change this workspace's settings.";
/// A description over [`DESCRIPTION_MAX`].
pub const DESCRIPTION_TOO_LONG: &str = "Keep the description to 500 characters.";
/// An icon colour outside the palette, or one set and cleared at once.
pub const BAD_ICON_COLOUR: &str = "Choose a colour from the list.";
/// Not an icon the caller uploaded for this workspace (11.5), or set and
/// cleared at once.
pub const BAD_ICON: &str = "This picture can't be the workspace's icon. Upload it again.";
/// A default channel that isn't one every member can see.
pub const BAD_DEFAULT_CHANNEL: &str = "Choose a channel every member can see.";
/// Someone other than the owner tried to transfer ownership.
pub const OWNER_ONLY: &str = "Only the owner can transfer ownership.";
/// Transferring to someone who isn't a member who may manage it.
pub const TRANSFER_TO_ADMIN: &str =
    "Ownership can go only to a member who can manage the workspace.";
/// Transferring to oneself.
pub const TRANSFER_TO_YOURSELF: &str = "You own this workspace already.";

/// A description as stored: trimmed, at most [`DESCRIPTION_MAX`].
///
/// # Errors
/// [`DESCRIPTION_TOO_LONG`].
pub fn workspace_description(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > DESCRIPTION_MAX {
        return Err(DESCRIPTION_TOO_LONG);
    }
    Ok(trimmed.to_owned())
}

/// `Command.type`: [`LeaveWorkspace`] → [`MemberLeft`] (4.5: a member,
/// not the owner).
pub const LEAVE_WORKSPACE: &str = "directory.leave_workspace";
/// `Command.type`: [`KickMember`] → [`MemberLeft`] (4.5: kick_members,
/// and a role above theirs unless the owner).
pub const KICK_MEMBER: &str = "directory.kick_member";
/// `Event.type`: [`MemberLeft`], to every session of the person who left
/// or was kicked.
pub const MEMBER_LEFT: &str = "directory.member_left";
/// The `Any` type of a [`MemberLeft`] reply.
pub const MEMBER_LEFT_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.MemberLeft";
/// The longest kick reason, in characters.
pub const REASON_MAX: usize = 512;
/// A kick reason over [`REASON_MAX`].
pub const REASON_TOO_LONG: &str = "Keep the reason to 512 characters.";
/// The owner asked to leave.
pub const OWNER_STAYS: &str = "Transfer ownership before you leave.";
/// Someone tried to kick the owner.
pub const OWNER_NOT_KICKED: &str = "The owner can't be kicked.";
/// Someone tried to kick themselves.
pub const KICK_YOURSELF: &str = "To go, leave the workspace instead.";
/// Kicking without kick_members.
pub const NO_KICK: &str = "You can't kick members in this workspace.";
/// Kicking someone whose most senior role is as senior as yours, or more.
pub const KICK_ABOVE: &str = "You can only kick members whose roles are below yours.";

/// `Command.type`: [`ReorderWorkspaces`] → [`WorkspaceOrder`] (4.4: the
/// rail's order, the person's own).
pub const REORDER_WORKSPACES: &str = "directory.reorder_workspaces";
/// `Event.type`: [`WorkspaceOrder`], to the person's other sessions when
/// the order changed.
pub const WORKSPACES_REORDERED: &str = "directory.workspaces_reordered";
/// The `Any` type of a [`WorkspaceOrder`] reply.
pub const WORKSPACE_ORDER_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.WorkspaceOrder";
/// The most workspaces one reorder names.
pub const REORDER_MAX: usize = 500;
/// More than [`REORDER_MAX`] workspaces in one reorder.
pub const TOO_MANY_WORKSPACES: &str = "Too many workspaces at once.";
/// A workspace named twice in one reorder.
pub const NAMED_TWICE: &str = "A workspace is named twice.";

/// `Command.type`: [`InviteMembers`] → [`InvitesSent`] (4.7: needs
/// manage_invites).
pub const INVITE_MEMBERS: &str = "directory.invite_members";
/// `Command.type`: [`FetchMyInvites`] → [`MyInvites`] (your own).
pub const FETCH_MY_INVITES: &str = "directory.fetch_my_invites";
/// `Command.type`: [`DeclineInvite`] → [`MyInvites`] (your own).
pub const DECLINE_INVITE: &str = "directory.decline_invite";
/// `Event.type`: [`PersonalInvite`], to every session of the invitee.
pub const INVITE_RECEIVED: &str = "directory.invite_received";
/// The `Any` type of an [`InvitesSent`] reply.
pub const INVITES_SENT_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.InvitesSent";
/// The `Any` type of a [`MyInvites`] reply.
pub const MY_INVITES_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.MyInvites";
/// The most people one [`InviteMembers`] names.
pub const INVITE_MEMBERS_MAX: usize = 20;
/// How long a personal invite works, in seconds (30 days).
pub const PERSONAL_INVITE_S: u32 = 30 * 86_400;
/// More than [`INVITE_MEMBERS_MAX`] people at once, or none.
pub const BAD_INVITEES: &str = "Invite 1 to 20 people at a time.";

/// `Command.type`: [`CreateInvite`] → [`Invite`] (needs manage_invites).
pub const CREATE_INVITE: &str = "directory.create_invite";
/// `Command.type`: [`FetchInvites`] → [`Invites`] (needs manage_invites).
pub const FETCH_INVITES: &str = "directory.fetch_invites";
/// `Command.type`: [`RevokeInvite`] → [`Invite`] (needs manage_invites).
pub const REVOKE_INVITE: &str = "directory.revoke_invite";
/// `Command.type`: [`AcceptInvite`] → [`Workspace`].
pub const ACCEPT_INVITE: &str = "directory.accept_invite";
/// `Event.type`: [`MemberJoined`], to the joiner's other connections.
pub const MEMBER_JOINED: &str = "directory.member_joined";
/// The `Any` type of an [`Invite`] reply.
pub const INVITE_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.Invite";
/// The `Any` type of an [`Invites`] reply.
pub const INVITES_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.Invites";
/// The answer without manage_invites.
pub const NO_INVITES: &str = "You can't manage invites in this workspace.";
/// The answer to someone banned from the workspace.
pub const BANNED: &str = "You can't join this workspace.";

/// `Command.type`: [`CreateWorkspace`] → [`Workspace`].
pub const CREATE_WORKSPACE: &str = "directory.create_workspace";
/// `Command.type`: [`FetchMyWorkspaces`] → [`MyWorkspaces`].
pub const FETCH_MY_WORKSPACES: &str = "directory.fetch_my_workspaces";
/// `Event.type`: [`WorkspaceCreated`], to the creator's other connections.
pub const WORKSPACE_CREATED: &str = "directory.workspace_created";
/// The `Any` type of a [`Workspace`] reply.
pub const WORKSPACE_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.Workspace";
/// The `Any` type of a [`MyWorkspaces`] reply.
pub const MY_WORKSPACES_TYPE: &str = "type.googleapis.com/kizuna.directory.v1.MyWorkspaces";

/// The longest workspace name, in characters (the create form says so).
pub const MAX_NAME_CHARS: usize = 64;

/// The answer when the server's policy doesn't let this person create one.
pub const ADMINS_ONLY: &str = "Only admins can create workspaces on this server.";

impl Visibility {
    /// As stored (`directory.workspaces.settings.visibility`).
    #[must_use]
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private | Self::Unspecified => "private",
        }
    }

    /// From the stored setting; missing or unknown is private.
    #[must_use]
    pub fn from_db(value: Option<&str>) -> Self {
        match value {
            Some("public") => Self::Public,
            _ => Self::Private,
        }
    }

    /// Where a new workspace of `kind` starts: a team private, a
    /// community public.
    #[must_use]
    pub fn default_for(kind: Kind) -> Self {
        match kind {
            Kind::Community => Self::Public,
            Kind::Team | Kind::Unspecified => Self::Private,
        }
    }
}

impl Kind {
    /// As stored (`directory.workspaces.kind`); unspecified is a team.
    #[must_use]
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Community => "community",
            Self::Team | Self::Unspecified => "team",
        }
    }

    /// From `directory.workspaces.kind`.
    #[must_use]
    pub fn from_db(kind: &str) -> Self {
        match kind {
            "community" => Self::Community,
            _ => Self::Team,
        }
    }

    /// As people read it: "Team", "Community".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Community => "Community",
            Self::Team | Self::Unspecified => "Team",
        }
    }
}

/// A workspace name as it is kept: trimmed, 1 to [`MAX_NAME_CHARS`]
/// characters, no control characters. `Err` is safe to show.
///
/// # Errors
/// Empty, too long, or with control characters.
pub fn workspace_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Give the workspace a name.");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("Use at most 64 characters.");
    }
    if name.chars().any(char::is_control) {
        return Err("A workspace name can't contain control characters.");
    }
    Ok(name.to_owned())
}

/// A slug made from `name`: lowercase ASCII letters and digits joined by
/// single hyphens, 3 to 40 characters ("Design guild" → "design-guild"),
/// or `None` when the name has too few of them (the server then uses
/// another base, e.g. "workspace"). The server adds "-2", "-3"… if taken.
#[must_use]
pub fn slug_base(name: &str) -> Option<String> {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-').to_owned();
    (slug.len() >= 3).then_some(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(
            workspace_name("  Design guild "),
            Ok("Design guild".to_owned())
        );
        assert!(workspace_name("   ").is_err());
        assert!(workspace_name(&"a".repeat(65)).is_err());
        assert_eq!(
            workspace_name(&"é".repeat(64)).map(|n| n.chars().count()),
            Ok(64)
        );
        assert!(workspace_name("tab\there").is_err());
    }

    #[test]
    fn slugs_are_plain_and_short() {
        assert_eq!(slug_base("Design guild").as_deref(), Some("design-guild"));
        assert_eq!(slug_base("  Kizuna — HQ!! ").as_deref(), Some("kizuna-hq"));
        assert_eq!(slug_base("絆"), None);
        assert_eq!(slug_base("ab"), None);
        assert!(slug_base(&"x".repeat(80)).is_some_and(|s| s.len() == 40));
    }

    #[test]
    fn payloads_round_trip() {
        let ws = Workspace {
            id: vec![1; 16],
            slug: "design-guild".into(),
            name: "Design guild".into(),
            kind: Kind::Community as i32,
            owner_id: vec![2; 16],
            default_channel: Some(Channel {
                id: vec![3; 16],
                name: "general".into(),
            }),
            member_count: 1,
            me: Some(Membership { joined_at_ms: 1 }),
            created_at_ms: 1,
            visibility: Visibility::Public as i32,
            description: "Books".into(),
            icon_colour: Some(3),
            default_channel_ids: vec![vec![4; 16]],
            link_cards_off: true,
            icon_id: vec![5; 16],
            category: Category::ArtAndDesign as i32,
            language: "pt-BR".into(),
        };
        let list = MyWorkspaces {
            workspaces: vec![ws.clone()],
            policy: Some(Policy {
                workspace_creation: WorkspaceCreation::Admins as i32,
                may_create_workspaces: false,
            }),
        };
        let back = MyWorkspaces::decode(list.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back, list);
        assert_eq!(back.workspaces[0].kind(), Kind::Community);
        assert_eq!(Kind::from_db(Kind::Community.as_db()), Kind::Community);
        assert_eq!(Kind::Unspecified.as_db(), "team");
        assert_eq!(back.workspaces[0].visibility(), Visibility::Public);
        assert_eq!(Visibility::default_for(Kind::Community), Visibility::Public);
        assert_eq!(Visibility::default_for(Kind::Team), Visibility::Private);
        assert_eq!(Visibility::from_db(None), Visibility::Private);
        assert_eq!(
            Visibility::from_db(Some(Visibility::Public.as_db())),
            Visibility::Public
        );
    }

    #[test]
    fn descriptions_are_trimmed_and_bounded() {
        assert_eq!(workspace_description("  Books  ").unwrap(), "Books");
        assert_eq!(workspace_description("").unwrap(), "");
        assert!(workspace_description(&"é".repeat(DESCRIPTION_MAX)).is_ok());
        assert_eq!(
            workspace_description(&"é".repeat(DESCRIPTION_MAX + 1)),
            Err(DESCRIPTION_TOO_LONG)
        );
    }

    /// The member list's page (4.3): groups with their totals, each member
    /// with theirs.
    #[test]
    fn grouped_members_round_trip() {
        let page = Members {
            members: vec![Member {
                principal_id: vec![1; 16],
                username: "ada".into(),
                display_name: "Ada".into(),
                nickname: String::new(),
                joined_at_ms: 1,
                role_ids: vec![vec![2; 16]],
                group_role_id: vec![2; 16],
                timed_out_until_ms: 0,
                ..Member::default()
            }],
            total: 4,
            groups: vec![
                MemberGroup {
                    role_id: vec![2; 16],
                    total: 1,
                },
                MemberGroup {
                    role_id: Vec::new(),
                    total: 3,
                },
            ],
        };
        let back = Members::decode(page.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back, page);
        let asked = FetchMembers {
            by_group: true,
            ..FetchMembers::default()
        };
        assert!(
            FetchMembers::decode(asked.encode_to_vec().as_slice())
                .unwrap()
                .by_group
        );
    }

    /// Without a capability a query is the bytes it was before the field
    /// (old servers read new apps' queries as before); with one it
    /// follows them, and reads back.
    #[test]
    fn a_capability_filter_keeps_old_queries_byte_for_byte() {
        let plain = FetchMembers {
            offset: 3,
            by_group: true,
            ..FetchMembers::default()
        };
        let golden = [0x18, 0x03, 0x30, 0x01];
        assert_eq!(plain.encode_to_vec(), golden);
        let holding = FetchMembers {
            capability: "manage_workspace".into(),
            ..plain.clone()
        };
        let bytes = holding.encode_to_vec();
        assert_eq!(bytes[..4], golden);
        assert_eq!(bytes[4..6], [0x3a, 16]);
        assert_eq!(&bytes[6..], b"manage_workspace");
        assert_eq!(FetchMembers::decode(bytes.as_slice()).unwrap(), holding);
        assert_eq!(FetchMembers::decode(golden.as_slice()).unwrap(), plain);
    }
}
