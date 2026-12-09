//! Workspaces and invites in and out of the wire.

use kizuna_client_core::backend::{
    ChannelRef, DirectoryCommand, DirectoryReply, WorkspaceKind, WorkspacePolicy,
    WorkspaceVisibility,
};
use kizuna_contract_envelope::{Any, Body, Error, Message as _};

use super::*;

/// Slice 4.1: workspaces in and out of the wire.
#[test]
fn workspaces_are_read_from_the_wire() {
    use kizuna_contract_directory as directory;
    let id = [7u8; 16];
    let owner = [9u8; 16];
    let general = [3u8; 16];
    let made = directory::Workspace {
        id: id.to_vec(),
        slug: "book-club".into(),
        name: "Book club".into(),
        kind: directory::Kind::Community.into(),
        owner_id: owner.to_vec(),
        default_channel: Some(directory::Channel {
            id: general.to_vec(),
            name: "general".into(),
        }),
        member_count: 1,
        me: Some(directory::Membership { joined_at_ms: 42 }),
        created_at_ms: 41,
        visibility: directory::Visibility::Public.into(),
        ..directory::Workspace::default()
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let create = Command::Directory(DirectoryCommand::CreateWorkspace {
        name: "Book club".into(),
        kind: WorkspaceKind::Community,
    });
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))) =
        result(&create, ok(directory::WORKSPACE_TYPE, made.encode_to_vec()))
    else {
        panic!("the workspace")
    };
    assert_eq!(w.id, Id::from_bytes(id));
    assert_eq!(w.owner_id, Id::from_bytes(owner));
    assert_eq!(w.kind, WorkspaceKind::Community);
    assert_eq!(
        w.default_channel,
        Some(ChannelRef {
            id: Id::from_bytes(general),
            name: "general".into()
        })
    );
    assert_eq!((w.created_at_ms, w.joined_at_ms), (41, 42));
    assert_eq!(w.visibility, WorkspaceVisibility::Public);

    // The list and the policy; a missing policy means "may not".
    let mine = directory::MyWorkspaces {
        workspaces: vec![made.clone()],
        policy: Some(directory::Policy {
            workspace_creation: directory::WorkspaceCreation::Admins.into(),
            may_create_workspaces: false,
        }),
    };
    assert_eq!(
        result(
            &Command::Directory(DirectoryCommand::FetchMyWorkspaces),
            ok(directory::MY_WORKSPACES_TYPE, mine.encode_to_vec())
        ),
        Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![w.clone()],
            policy: WorkspacePolicy {
                admins_only: true,
                may_create: false
            },
        }))
    );
    let Ok(Reply::Directory(DirectoryReply::MyWorkspaces { policy, .. })) = result(
        &Command::Directory(DirectoryCommand::FetchMyWorkspaces),
        ok(
            directory::MY_WORKSPACES_TYPE,
            directory::MyWorkspaces::default().encode_to_vec(),
        ),
    ) else {
        panic!("a list")
    };
    assert!(!policy.may_create);

    // Another type, or a refusal, isn't a workspace.
    assert!(result(&create, ok(directory::MY_WORKSPACES_TYPE, Vec::new())).is_err());
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::ADMINS_ONLY.into(),
        ..Error::default()
    }));
    assert_eq!(result(&create, refused), forbidden(directory::ADMINS_ONLY));

    // Another device's creation is pushed.
    let push = directory::WorkspaceCreated {
        workspace: Some(made),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(directory::WORKSPACE_CREATED, &push),
        Some(Push::WorkspaceCreated(w))
    );
    assert_eq!(pushed(directory::WORKSPACE_CREATED, b"\xff"), None);

    // On the wire, as the gateway expects.
    let Some(Body::Command(c)) = wire(5, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::CREATE_WORKSPACE);
    let asked = directory::CreateWorkspace::decode(c.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.name.as_str(), asked.kind()),
        ("Book club", directory::Kind::Community)
    );
}

/// Slice 4.2: invites in and out of the wire.
#[test]
fn invites_are_read_from_the_wire() {
    use kizuna_contract_directory as directory;

    use kizuna_client_core::backend::Invite;
    let space = [7u8; 16];
    let ada = [9u8; 16];
    let wire_invite = directory::Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: space.to_vec(),
        created_by: ada.to_vec(),
        created_by_name: "Ada".into(),
        uses: 2,
        max_uses: 0,
        expires_at_ms: 0,
        created_at_ms: 40,
        revoked_at_ms: 0,
    };
    let want = Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: Id::from_bytes(space),
        created_by: Id::from_bytes(ada),
        created_by_name: "Ada".into(),
        uses: 2,
        max_uses: None,
        expires_at_ms: None,
        created_at_ms: 40,
        revoked: false,
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let create = Command::Directory(DirectoryCommand::CreateInvite {
        workspace: want.workspace_id,
        expires_in_s: 604_800,
        max_uses: 25,
    });
    assert_eq!(
        result(
            &create,
            ok(directory::INVITE_TYPE, wire_invite.encode_to_vec())
        ),
        Ok(Reply::Directory(DirectoryReply::Invite(want.clone())))
    );
    // Zero means "no limit" and "never"; a revoked time means revoked.
    let revoked = directory::Invite {
        max_uses: 5,
        expires_at_ms: 99,
        revoked_at_ms: 50,
        ..wire_invite.clone()
    };
    let revoke = Command::Directory(DirectoryCommand::RevokeInvite {
        workspace: want.workspace_id,
        code: want.code.clone(),
    });
    let Ok(Reply::Directory(DirectoryReply::Invite(r))) =
        result(&revoke, ok(directory::INVITE_TYPE, revoked.encode_to_vec()))
    else {
        panic!("the invite")
    };
    assert_eq!(
        (r.max_uses, r.expires_at_ms, r.revoked),
        (Some(5), Some(99), true)
    );
    assert_eq!(r.uses_label(), "2 / 5");

    let list = directory::Invites {
        invites: vec![wire_invite.clone()],
    };
    let fetch = Command::Directory(DirectoryCommand::FetchInvites {
        workspace: want.workspace_id,
    });
    assert_eq!(
        result(&fetch, ok(directory::INVITES_TYPE, list.encode_to_vec())),
        Ok(Reply::Directory(DirectoryReply::Invites(vec![
            want.clone()
        ])))
    );
    // Not a UUID: the answer isn't understood (never an item left out).
    let broken = directory::Invites {
        invites: vec![
            wire_invite,
            directory::Invite {
                workspace_id: vec![1],
                ..directory::Invite::default()
            },
        ],
    };
    assert_eq!(
        result(&fetch, ok(directory::INVITES_TYPE, broken.encode_to_vec())),
        Err(BackendError::NotUnderstood)
    );
    assert!(result(&fetch, ok(directory::INVITE_TYPE, Vec::new())).is_err());

    // Accepting answers with the workspace; another device hears it.
    let joined = directory::Workspace {
        id: space.to_vec(),
        slug: "garden".into(),
        name: "Garden".into(),
        kind: directory::Kind::Team.into(),
        owner_id: ada.to_vec(),
        member_count: 5,
        me: Some(directory::Membership { joined_at_ms: 77 }),
        ..directory::Workspace::default()
    };
    let accept = Command::Directory(DirectoryCommand::AcceptInvite {
        code: "8XK2-PQ7M-4D9R".into(),
    });
    let Ok(Reply::Directory(DirectoryReply::Joined(w))) = result(
        &accept,
        ok(directory::WORKSPACE_TYPE, joined.encode_to_vec()),
    ) else {
        panic!("joined")
    };
    assert_eq!(
        (w.name.as_str(), w.member_count, w.joined_at_ms),
        ("Garden", 5, 77)
    );
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::BANNED.into(),
        ..Error::default()
    }));
    assert_eq!(result(&accept, refused), forbidden(directory::BANNED));
    let push = directory::MemberJoined {
        workspace: Some(joined),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(directory::MEMBER_JOINED, &push),
        Some(Push::WorkspaceJoined(w))
    );

    // On the wire, as the gateway expects.
    let Some(Body::Command(c)) = wire(6, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::CREATE_INVITE);
    let asked = directory::CreateInvite::decode(c.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.workspace_id, asked.expires_in_s, asked.max_uses),
        (space.to_vec(), 604_800, 25)
    );
    let Some(Body::Command(c)) = wire(7, None, &accept).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::ACCEPT_INVITE);
    assert_eq!(
        directory::AcceptInvite::decode(c.payload.as_slice())
            .unwrap()
            .code,
        "8XK2-PQ7M-4D9R"
    );
}
