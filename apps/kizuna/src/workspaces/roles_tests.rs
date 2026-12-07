//! The role editor (slice 10.1) against a real PostgreSQL and SpiceDB, as
//! the workspace tests. The done-check: nobody edits a role at or above
//! their own; the owner, a person, is above every role.

use kizuna_contract_access::{self as contract, roles};
use kizuna_contract_authz::Capability;
use kizuna_contract_directory::Kind;
use kizuna_module_access::Question;
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

fn create(ws: &[u8], name: &str) -> roles::CreateRole {
    roles::CreateRole {
        workspace_id: ws.to_vec(),
        name: name.into(),
        colour: Some(0x0030_A46C),
        mentionable: true,
        ..roles::CreateRole::default()
    }
}

fn rename(role: Uuid, name: &str) -> roles::UpdateRole {
    roles::UpdateRole {
        role_id: role.as_bytes().to_vec(),
        name: Some(name.into()),
        ..roles::UpdateRole::default()
    }
}

fn grant_to_role(ws: &[u8], cap: Capability, role: Uuid) -> roles::Grant {
    roles::Grant {
        workspace_id: ws.to_vec(),
        capability: cap.name().into(),
        role_id: role.as_bytes().to_vec(),
        ..roles::Grant::default()
    }
}

fn hold(ws: &[u8], who: Uuid, held: &[(Uuid, i64)]) -> roles::SetMemberRoles {
    roles::SetMemberRoles {
        workspace_id: ws.to_vec(),
        principal_id: who.as_bytes().to_vec(),
        roles: held
            .iter()
            .map(|(r, until_ms)| roles::HeldRole {
                role_id: r.as_bytes().to_vec(),
                until_ms: *until_ms,
            })
            .collect(),
    }
}

async fn names(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<(String, i32, u32)> {
    w.fetch_roles(
        who,
        &contract::FetchRoles {
            workspace_id: ws.to_vec(),
        },
    )
    .await
    .unwrap()
    .roles
    .into_iter()
    .map(|r| (r.name, r.position, r.member_count))
    .collect()
}

async fn may(w: &Workspaces, who: Uuid, ws: Uuid, capability: Capability) -> bool {
    w.access
        .authorizer()
        .check(
            who,
            Question::Workspace {
                workspace: ws,
                capability,
            },
        )
        .await
}

/// Bo (an Admin) makes and edits roles below his own, never his own or
/// above; the owner edits anything; Cy (a Moderator) can't manage roles
/// until she's allowed to, and then only below her and only what she can
/// do herself.
#[tokio::test]
async fn nobody_edits_a_role_at_or_above_their_own() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy, dee) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = made.id.clone();
    let ws_id = Uuid::from_slice(&ws).unwrap();
    join(&w, &access, &made, &[bo, cy, dee]).await;
    let (admin, moderator) = (
        role(&world, ws_id, "Admin").await,
        role(&world, ws_id, "Moderator").await,
    );
    w.set_member_roles(ada, &hold(&ws, bo, &[(admin, 0)]))
        .await
        .unwrap();
    let told = w
        .set_member_roles(ada, &hold(&ws, cy, &[(moderator, 0)]))
        .await
        .unwrap();
    assert_eq!(told.events[0].0, roles::ROLE_ASSIGNED);
    assert_eq!(told.audience.len(), 4, "everyone hears it");
    relay_all(&access).await;

    // Cy may not manage roles.
    assert_eq!(
        w.create_role(cy, &create(&ws, "Nope"))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::NO_MANAGE_ROLES))
    );
    // Bo makes Design: just above the base role, below his.
    let design = w.create_role(bo, &create(&ws, "Design")).await.unwrap();
    assert_eq!(design.value.position, 1);
    assert_eq!(design.events[0].0, roles::ROLE_CREATED);
    let design_id = Uuid::from_slice(&design.value.id).unwrap();
    assert_eq!(
        names(&w, dee, &ws).await,
        [
            ("Admin".to_owned(), 3, 1),
            ("Moderator".to_owned(), 2, 1),
            ("Design".to_owned(), 1, 0),
            ("Member".to_owned(), 0, 4),
        ]
    );
    // He edits roles below his own, never his own.
    let renamed = w
        .update_role(bo, &rename(design_id, "Designers"))
        .await
        .unwrap();
    assert_eq!(renamed.value.name, "Designers");
    assert_eq!(renamed.events[0].0, roles::ROLE_UPDATED);
    let again = w
        .update_role(bo, &rename(design_id, "Designers"))
        .await
        .unwrap();
    assert!(again.events.is_empty(), "nothing changed, nobody told");
    for (role, why) in [(admin, roles::ROLE_ABOVE)] {
        assert_eq!(
            w.update_role(bo, &rename(role, "Boss"))
                .await
                .map(|r| r.value),
            Err(Error::Forbidden(why))
        );
        assert_eq!(
            w.delete_role(
                bo,
                &roles::DeleteRole {
                    role_id: role.as_bytes().to_vec()
                }
            )
            .await
            .map(|r| r.value),
            Err(Error::Forbidden(why))
        );
    }
    let base = role(&world, ws_id, "Member").await;
    assert_eq!(
        w.update_role(bo, &rename(base, "Everyone"))
            .await
            .map(|r| r.value),
        Err(Error::Invalid(roles::BASE_ROLE_FIXED.into()))
    );
    // The owner is above every role.
    w.update_role(ada, &rename(admin, "Admins")).await.unwrap();
    // A stranger learns nothing.
    assert_eq!(
        w.update_role(Uuid::now_v7(), &rename(design_id, "x"))
            .await
            .map(|r| r.value),
        Err(Error::NotFound(roles::NO_SUCH_ROLE.into()))
    );

    // The order: Bo may move what's below him, not his own.
    let order = |ids: &[Uuid]| roles::ReorderRoles {
        workspace_id: ws.clone(),
        role_ids: ids.iter().map(|r| r.as_bytes().to_vec()).collect(),
    };
    assert_eq!(
        w.reorder_roles(bo, &order(&[moderator, admin, design_id]))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::ROLE_ABOVE))
    );
    assert_eq!(
        w.reorder_roles(bo, &order(&[admin, design_id]))
            .await
            .map(|r| r.value),
        Err(Error::Invalid(roles::BAD_ORDER.into()))
    );
    let moved = w
        .reorder_roles(bo, &order(&[admin, design_id, moderator]))
        .await
        .unwrap();
    assert_eq!(moved.events.len(), 2, "Designers and Moderator moved");
    assert_eq!(
        moved
            .value
            .roles
            .iter()
            .map(|r| (r.name.as_str(), r.position))
            .collect::<Vec<_>>(),
        [
            ("Admins", 3),
            ("Designers", 2),
            ("Moderator", 1),
            ("Member", 0)
        ]
    );

    // Who can do what: Bo shares what he can do with roles below him.
    w.grant(bo, &grant_to_role(&ws, Capability::BanMembers, design_id))
        .await
        .unwrap();
    assert_eq!(
        w.grant(bo, &grant_to_role(&ws, Capability::BanMembers, admin))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::ROLE_ABOVE))
    );
    assert_eq!(
        w.grant(
            bo,
            &roles::Grant {
                capability: "fly".into(),
                ..grant_to_role(&ws, Capability::BanMembers, design_id)
            }
        )
        .await
        .map(|r| r.value),
        Err(Error::Invalid(roles::UNKNOWN_CAPABILITY.into()))
    );
    // Dee holds Designers for a while, so she may ban, once the relay has it.
    let later = super::super::files::now_ms() + 3_600_000;
    let held = w
        .set_member_roles(bo, &hold(&ws, dee, &[(design_id, later)]))
        .await
        .unwrap();
    assert_eq!(held.value.roles[0].until_ms, later);
    assert_eq!(
        w.set_member_roles(bo, &hold(&ws, dee, &[(admin, 0)]))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::ROLE_ABOVE))
    );
    relay_all(&access).await;
    assert!(may(&w, dee, ws_id, Capability::BanMembers).await);

    // Cy is allowed to manage roles by name: below her (Moderator, 1) is
    // only the base role, and she can't share what she can't do.
    w.grant(
        ada,
        &roles::Grant {
            workspace_id: ws.clone(),
            capability: Capability::ManageRoles.name().into(),
            principal_id: cy.as_bytes().to_vec(),
            ..roles::Grant::default()
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    assert_eq!(
        w.set_member_roles(cy, &hold(&ws, bo, &[]))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::PERSON_ABOVE))
    );
    assert_eq!(
        w.grant(cy, &grant_to_role(&ws, Capability::ManageWorkspace, base))
            .await
            .map(|r| r.value),
        Err(Error::Forbidden(roles::NOT_YOURS_TO_SHARE))
    );
    w.grant(cy, &grant_to_role(&ws, Capability::BanMembers, base))
        .await
        .unwrap();
    let all = w
        .fetch_roles(
            cy,
            &contract::FetchRoles {
                workspace_id: ws.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(all.my_position, 1);
    assert!(
        all.grants
            .iter()
            .any(|g| g.capability == "manage_roles" && g.principal_id == cy.as_bytes())
    );
    let removed = w
        .revoke(
            cy,
            &roles::Revoke {
                workspace_id: ws.clone(),
                capability: Capability::BanMembers.name().into(),
                role_id: base.as_bytes().to_vec(),
                ..roles::Revoke::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(removed.events[0].0, roles::GRANT_REMOVED);
    // A group's revocation denies everyone there until SpiceDB has it.
    relay_all(&access).await;

    // Deleting Designers takes it from Dee at once (before SpiceDB has it).
    let gone = w
        .delete_role(
            bo,
            &roles::DeleteRole {
                role_id: design_id.as_bytes().to_vec(),
            },
        )
        .await
        .unwrap();
    assert_eq!(gone.events[0].0, roles::ROLE_DELETED);
    assert!(!may(&w, dee, ws_id, Capability::BanMembers).await);
    relay_all(&access).await;
    assert!(!may(&w, dee, ws_id, Capability::BanMembers).await);
    assert_eq!(
        w.fetch_roles(
            ada,
            &contract::FetchRoles {
                workspace_id: ws.clone()
            }
        )
        .await
        .unwrap()
        .my_position,
        roles::OWNER_POSITION
    );
    world.finish().await;
}
