//! Members who hold a capability (`FetchMembers.capability`: Transfer
//! ownership's finder lists those who may manage the workspace), against
//! a real PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_authz::Capability;
use kizuna_contract_directory as directory;
use kizuna_module_access::{NewRole, Question, Who};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};
use super::members_tests::person;

fn holding(
    ws: &[u8],
    capability: &str,
    query: &str,
    offset: u32,
    limit: u32,
) -> directory::FetchMembers {
    directory::FetchMembers {
        workspace_id: ws.to_vec(),
        query: query.into(),
        offset,
        limit,
        capability: capability.into(),
        ..directory::FetchMembers::default()
    }
}

fn names(m: &directory::Members) -> Vec<&str> {
    m.members.iter().map(|m| m.display_name.as_str()).collect()
}

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// Whether SpiceDB's decision lets `who` manage `ws`.
async fn manages(w: &Workspaces, who: Uuid, ws: Uuid) -> bool {
    w.access
        .authorizer()
        .check(
            who,
            Question::Workspace {
                workspace: ws,
                capability: Capability::ManageWorkspace,
            },
        )
        .await
}

/// Who may manage the workspace: its owner, its Admins, a role granted
/// it, someone granted it directly; not a plain member, nor an Admin in a
/// timeout, nor a grant or role that has ended. The list says the same as
/// SpiceDB's decision for each member. A capability the base role has
/// (a team's manage_invites) is everyone's, the timed out aside.
#[tokio::test]
async fn only_those_who_hold_the_capability_are_listed() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", None).await;
    let mei = person(&w, &world, "mei", "Mei Chen", None).await;
    let bo = person(&w, &world, "bo", "Bo Xu", None).await;
    let cy = person(&w, &world, "cy", "Cy Park", None).await;
    let dee = person(&w, &world, "dee", "Dee Ford", None).await;
    let fay = person(&w, &world, "fay", "Fay Lin", None).await;
    let gus = person(&w, &world, "gus", "Gus Moe", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[mei, bo, cy, dee, fay, gus]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let store = access.store();
    let admin = role(&world, ws, "Admin").await;
    store.assign_role(ws, mei, admin, None, None).await.unwrap();
    store.assign_role(ws, dee, admin, None, None).await.unwrap();
    let stewards = store
        .create_role(
            ws,
            &NewRole {
                name: "Stewards".into(),
                color: None,
                position: 4,
                hoist: false,
                mentionable: false,
            },
        )
        .await
        .unwrap();
    store
        .grant(
            ws,
            Capability::ManageWorkspace,
            Who::Role(stewards),
            None,
            None,
        )
        .await
        .unwrap();
    store
        .assign_role(ws, bo, stewards, None, None)
        .await
        .unwrap();
    store
        .grant(ws, Capability::ManageWorkspace, Who::Person(cy), None, None)
        .await
        .unwrap();
    store
        .grant(
            ws,
            Capability::ManageWorkspace,
            Who::Person(gus),
            Some(now_ms() + 300),
            None,
        )
        .await
        .unwrap();
    store
        .time_out(ws, dee, now_ms() + 3_600_000, None, ada)
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    relay_all(&access).await;

    let managers = w
        .fetch_members(fay, &holding(&made.id, "manage_workspace", "", 0, 0))
        .await
        .unwrap();
    assert_eq!(
        names(&managers),
        ["Ada Lovelace", "Bo Xu", "Cy Park", "Mei Chen"],
        "the owner, a role granted it, a person granted it, an Admin"
    );
    assert_eq!(managers.total, 4);
    let listed: Vec<Uuid> = managers
        .members
        .iter()
        .map(|m| Uuid::from_slice(&m.principal_id).unwrap())
        .collect();
    for who in [ada, mei, bo, cy, dee, fay, gus] {
        assert_eq!(
            listed.contains(&who),
            manages(&w, who, ws).await,
            "the list and SpiceDB agree on {who}"
        );
    }

    // The base role's capability: every member, not the one timed out.
    let inviters = w
        .fetch_members(fay, &holding(&made.id, "manage_invites", "", 0, 0))
        .await
        .unwrap();
    assert_eq!(inviters.total, 6, "{:?}", names(&inviters));
    assert!(!names(&inviters).contains(&"Dee Ford"));

    // Her timeout over, the Admin may manage it again.
    store.end_time_out(ws, dee).await.unwrap();
    let again = w
        .fetch_members(ada, &holding(&made.id, "manage_workspace", "", 0, 0))
        .await
        .unwrap();
    assert!(names(&again).contains(&"Dee Ford"));
    world.finish().await;
}

/// The filtered list pages and searches as the whole list does: the
/// total counts only those who hold it, the query narrows them, and the
/// grouped list's groups count only them. An unknown capability (or a
/// channel permission's name) is refused before anything is read; a
/// stranger gets the member list's refusal.
#[tokio::test]
async fn the_filtered_list_pages_and_searches() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", None).await;
    let mei = person(&w, &world, "mei", "Mei Chen", None).await;
    let max = person(&w, &world, "max", "Max Meier", None).await;
    let bo = person(&w, &world, "bo", "Bo Xu", None).await;
    let fay = person(&w, &world, "fay", "Mel Fay", None).await;
    let outsider = person(&w, &world, "zed", "Zed Out", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Community)
        .await
        .unwrap();
    join(&w, &access, &made, &[mei, max, bo, fay]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let admin = role(&world, ws, "Admin").await;
    for who in [mei, max, bo] {
        access
            .store()
            .assign_role(ws, who, admin, None, None)
            .await
            .unwrap();
    }

    // Pages: the total stays, past the end is empty.
    let ask = |q: &str, offset, limit| holding(&made.id, "manage_workspace", q, offset, limit);
    let first = w.fetch_members(ada, &ask("", 0, 2)).await.unwrap();
    assert_eq!(
        (names(&first), first.total),
        (vec!["Ada Lovelace", "Bo Xu"], 4)
    );
    let second = w.fetch_members(ada, &ask("", 2, 2)).await.unwrap();
    assert_eq!(
        (names(&second), second.total),
        (vec!["Max Meier", "Mei Chen"], 4)
    );
    let past = w.fetch_members(ada, &ask("", 4, 2)).await.unwrap();
    assert_eq!((past.members.len(), past.total), (0, 4));

    // Search: among those who hold it only (Mel Fay is a plain member),
    // the start of a name before the start of a later word.
    let me = w.fetch_members(ada, &ask("me", 0, 0)).await.unwrap();
    assert_eq!((names(&me), me.total), (vec!["Mei Chen", "Max Meier"], 2));
    let mel = w.fetch_members(ada, &ask("mel", 0, 0)).await.unwrap();
    assert_eq!((mel.members.len(), mel.total), (0, 0));

    // Grouped: the groups count only those who hold it.
    let grouped = w
        .fetch_members(
            ada,
            &directory::FetchMembers {
                by_group: true,
                ..ask("", 0, 0)
            },
        )
        .await
        .unwrap();
    let counted: u32 = grouped.groups.iter().map(|g| g.total).sum();
    assert_eq!((grouped.total, counted), (4, 4));

    // Refusals.
    for unknown in ["manage_everything", "view", "Manage_Workspace"] {
        assert_eq!(
            w.fetch_members(ada, &holding(&made.id, unknown, "", 0, 0))
                .await,
            Err(Error::Invalid(directory::UNKNOWN_CAPABILITY.into())),
            "{unknown}"
        );
    }
    assert_eq!(
        w.fetch_members(outsider, &ask("", 0, 0)).await,
        Err(Error::Forbidden(directory::NOT_A_MEMBER))
    );
    world.finish().await;
}
