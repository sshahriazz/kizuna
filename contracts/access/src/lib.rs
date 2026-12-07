//! Contract for roles and channel access (docs/03 §5.3; ADR 028): the
//! protobuf payloads of the access commands on the WebSocket gateway, from
//! `proto/kizuna/access/v1/roles.proto`, `role_editor.proto` (10.1,
//! [`roles`]) and `channel_access.proto` (5.2; the editor and mutes 10.2,
//! [`channel_access`]) and `permissions.proto` (10.3, effective
//! permissions, [`permissions`]) and `moderation.proto` (10.4, bans,
//! timeouts and automod, [`moderation`]) and `screening.proto` (10.6, rules
//! screening, [`screening`]); the op tables are there.
//! First used by the `@` picker (slice 7.4); Settings → Roles extends it
//! (10.1).

/// Generated from `proto/kizuna/access/v1/roles.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.access.v1.rs"));
}

pub use generated::{
    AccessLevel, ChannelAccessChanged, FetchRoles, RemoveChannelAccess, Role, Roles,
    SetChannelAccess,
};
pub use prost::Message;
pub use roles::WorkspaceGrant;

pub mod channel_access;
pub mod moderation;
pub mod permissions;
pub mod roles;
pub mod screening;

/// `Command.type`: [`FetchRoles`] → [`Roles`] (an active member; with
/// every grant, member counts and the caller's position from 10.1).
pub const FETCH_ROLES: &str = "access.fetch_roles";
/// [`Roles`] as the reply's `Any`.
pub const ROLES_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Roles";
/// Asked about a workspace the caller isn't an active member of (or that
/// doesn't exist: the same answer).
pub const NOT_A_MEMBER: &str = "You're not a member of this workspace.";

/// `Command.type`: [`SetChannelAccess`] → [`ChannelAccessChanged`] (5.2:
/// manage the channel; a private channel's people).
pub const SET_CHANNEL_ACCESS: &str = "access.set_channel_access";
/// `Command.type`: [`RemoveChannelAccess`] → [`ChannelAccessChanged`].
pub const REMOVE_CHANNEL_ACCESS: &str = "access.remove_channel_access";
/// `Event.type`: [`ChannelAccessChanged`], to someone whose level changed.
pub const CHANNEL_ACCESS_SET: &str = "access.channel_access_set";
/// `Event.type`: [`ChannelAccessChanged`], to someone taken out.
pub const CHANNEL_ACCESS_REMOVED: &str = "access.channel_access_removed";
/// [`ChannelAccessChanged`] as the reply's `Any`.
pub const CHANNEL_ACCESS_CHANGED_TYPE: &str =
    "type.googleapis.com/kizuna.access.v1.ChannelAccessChanged";
/// Without manage on the channel.
pub const NO_MANAGE_CHANNEL: &str = "Only the channel's managers can change who is in it.";
/// Neither or both of a person and a role (10.2).
pub const PERSON_OR_ROLE: &str = "Choose a person or a role.";
/// Someone who isn't a member of the workspace, or is banned from it.
pub const NOT_THEIR_WORKSPACE: &str = "Only members of the workspace can be added.";
/// Changing the channel access of the owner, or of someone or a role more
/// senior than the caller (10.4 follow-up).
pub const ACCESS_ABOVE: &str = "You can't change access for people or roles above you.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_round_trip() {
        let roles = Roles {
            roles: vec![
                Role {
                    id: vec![1; 16],
                    workspace_id: vec![2; 16],
                    name: "Design".into(),
                    colour: Some(0x00ff_8800),
                    position: 3,
                    mentionable: true,
                    ..Role::default()
                },
                Role {
                    name: "Member".into(),
                    is_base: true,
                    ..Role::default()
                },
            ],
            grants: vec![WorkspaceGrant {
                capability: "ban_members".into(),
                role_id: vec![1; 16],
                ..WorkspaceGrant::default()
            }],
            my_position: 4,
        };
        assert_eq!(
            Roles::decode(roles.encode_to_vec().as_slice()).unwrap(),
            roles
        );
        assert_eq!(
            Role::default().colour,
            None,
            "no colour is unset, not black"
        );
    }
}
