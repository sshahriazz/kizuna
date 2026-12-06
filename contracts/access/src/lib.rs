//! Contract for roles (docs/03 §5.3; ADR 028): the protobuf payloads of
//! the access commands on the WebSocket gateway, from
//! `proto/kizuna/access/v1/roles.proto` (the op table is there). First
//! used by the `@` picker (slice 7.4); Settings → Roles extends it (3.4,
//! 10.1).

/// Generated from `proto/kizuna/access/v1/roles.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.access.v1.rs"));
}

pub use generated::{FetchRoles, Role, Roles};
pub use prost::Message;

/// `Command.type`: [`FetchRoles`] → [`Roles`] (an active member).
pub const FETCH_ROLES: &str = "access.fetch_roles";
/// [`Roles`] as the reply's `Any`.
pub const ROLES_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Roles";
/// Asked about a workspace the caller isn't an active member of (or that
/// doesn't exist: the same answer).
pub const NOT_A_MEMBER: &str = "You're not a member of this workspace.";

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
