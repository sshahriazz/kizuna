//! Members who hold a capability (`FetchMembers.capability`: Transfer
//! ownership's finder lists those who may manage the workspace), against
//! a real PostgreSQL and SpiceDB, as the workspace tests.

use std::time::Duration;

use kizuna_contract_access::moderation::BanMember;
use kizuna_contract_authz::Capability;
use kizuna_contract_directory as directory;
use kizuna_module_access::{NewRole, Question, Who};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};
use super::members_tests::person;

/// How long an end set in the future takes to come: long enough that the
/// grant is never refused as already ended, however slow the machine.
const ENDS_IN_MS: i64 = 3_000;
/// How long SpiceDB may take to agree after a change is relayed.
const SETTLES_IN: Duration = Duration::from_secs(30);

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

async fn role_named(w: &Workspaces, ws: Uuid, name: &str) -> Uuid {
    w.access
        .store()
        .create_role(
            ws,
            &NewRole {
                name: name.into(),
                color: None,
                position: 4,
                hoist: false,
                mentionable: false,
            },
        )
        .await
        .unwrap()
}

/// `asker`'s list of those holding `capability`, by display name, after
/// checking it against SpiceDB's decision for each of `people`: listed
/// exactly when SpiceDB says they hold it (waiting, up to
/// [`SETTLES_IN`], for SpiceDB to see what was relayed).
async fn agreed(
    w: &Workspaces,
    asker: Uuid,
    made: &directory::Workspace,
    capability: Capability,
    people: &[(Uuid, &str)],
) -> Vec<String> {
    let ws = Uuid::from_slice(&made.id).unwrap();
    let list = w
        .fetch_members(asker, &holding(&made.id, capability.name(), "", 0, 100))
        .await
        .unwrap();
    let listed: Vec<Uuid> = list
        .members
        .iter()
        .map(|m| Uuid::from_slice(&m.principal_id).unwrap())
        .collect();
    assert_eq!(list.total as usize, listed.len());
    for (who, name) in people {
        let expected = listed.contains(who);
        let question = Question::Workspace {
            workspace: ws,
            capability,
        };
        let deadline = tokio::time::Instant::now() + SETTLES_IN;
        while w.access.authorizer().check(*who, question).await != expected {
            assert!(
                tokio::time::Instant::now() < deadline,
                "{name}: listed {expected} for {capability:?}, SpiceDB disagrees"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    names(&list).into_iter().map(str::to_owned).collect()
}

/// Who may manage the workspace, compared with SpiceDB's decision person
/// by person through every way of holding it or losing it: the owner
/// (and, after a transfer, no longer the old one), an Admin, a role
/// granted it, a direct grant; not a plain member, an Admin timed out
/// (until it ends), a role held until a time now past, a role granted it
/// until a time now past, a direct grant now ended, a deleted role, a
/// member who left keeping a direct grant, or one banned. The base role's
/// capability (a team's manage_invites) is everyone's but the timed out.
#[tokio::test]
async fn only_those_who_hold_the_capability_are_listed() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let mut people = Vec::new();
    for (handle, name) in [
        ("ada", "Ada Lovelace"),
        ("mei", "Mei Chen"),
        ("bo", "Bo Xu"),
        ("cy", "Cy Park"),
        ("dee", "Dee Ford"),
        ("fay", "Fay Lin"),
        ("gus", "Gus Moe"),
        ("hal", "Hal Ito"),
        ("ivy", "Ivy Sun"),
        ("jo", "Jo Bell"),
        ("kim", "Kim Ash"),
        ("lee", "Lee Ray"),
    ] {
        people.push((person(&w, &world, handle, name, None).await, name));
    }
    let id = |n: &str| {
        people
            .iter()
            .find(|(_, name)| name.starts_with(n))
            .unwrap()
            .0
    };
    let (ada, mei, bo, cy, dee) = (id("Ada"), id("Mei"), id("Bo"), id("Cy"), id("Dee"));
    let (gus, hal, ivy, jo, kim, lee) = (
        id("Gus"),
        id("Hal"),
        id("Ivy"),
        id("Jo"),
        id("Kim"),
        id("Lee"),
    );
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let others: Vec<Uuid> = people
        .iter()
        .map(|(p, _)| *p)
        .filter(|p| *p != ada)
        .collect();
    join(&w, &access, &made, &others).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let store = access.store();
    let manage = Capability::ManageWorkspace;
    let admin = role(&world, ws, "Admin").await;
    for who in [mei, dee, lee] {
        store.assign_role(ws, who, admin, None, None).await.unwrap();
    }
    let stewards = role_named(&w, ws, "Stewards").await;
    store
        .grant(ws, manage, Who::Role(stewards), None, None)
        .await
        .unwrap();
    store
        .assign_role(ws, bo, stewards, None, None)
        .await
        .unwrap();
    for who in [cy, kim] {
        store
            .grant(ws, manage, Who::Person(who), None, None)
            .await
            .unwrap();
    }
    // Deleted with everything naming it.
    let temp = role_named(&w, ws, "Temp").await;
    store
        .grant(ws, manage, Who::Role(temp), None, None)
        .await
        .unwrap();
    store.assign_role(ws, jo, temp, None, None).await.unwrap();
    store.delete_role(ws, temp).await.unwrap();
    // Ending soon: a direct grant, an Admin held until, a role granted
    // until.
    let ends = now_ms() + ENDS_IN_MS;
    store
        .grant(ws, manage, Who::Person(gus), Some(ends), None)
        .await
        .unwrap();
    store
        .assign_role(ws, hal, admin, Some(ends), None)
        .await
        .unwrap();
    let interim = role_named(&w, ws, "Interim").await;
    store
        .grant(ws, manage, Who::Role(interim), Some(ends), None)
        .await
        .unwrap();
    store
        .assign_role(ws, ivy, interim, None, None)
        .await
        .unwrap();
    store
        .time_out(ws, dee, now_ms() + 3_600_000, None, ada)
        .await
        .unwrap();
    // Left, keeping a direct grant; banned, an Admin (the owner's ban is
    // decided on what SpiceDB has: relayed first).
    relay_all(&access).await;
    w.leave(
        kim,
        &directory::LeaveWorkspace {
            workspace_id: made.id.clone(),
        },
    )
    .await
    .unwrap();
    w.ban_member(
        ada,
        &BanMember {
            workspace_id: made.id.clone(),
            principal_id: lee.as_bytes().to_vec(),
            reason: String::new(),
            delete_messages: 0,
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    // Past the ends, by the clock both PostgreSQL and SpiceDB read.
    let left = ends + 100 - now_ms();
    if left > 0 {
        tokio::time::sleep(Duration::from_millis(left.unsigned_abs())).await;
    }

    assert_eq!(
        agreed(&w, ada, &made, manage, &people).await,
        ["Ada Lovelace", "Bo Xu", "Cy Park", "Mei Chen"],
        "the owner, a role granted it, a person granted it, an Admin"
    );

    // The base role's capability: every member but the one timed out
    // (and those gone).
    assert_eq!(
        agreed(&w, ada, &made, Capability::ManageInvites, &people).await,
        [
            "Ada Lovelace",
            "Bo Xu",
            "Cy Park",
            "Fay Lin",
            "Gus Moe",
            "Hal Ito",
            "Ivy Sun",
            "Jo Bell",
            "Mei Chen",
        ]
    );

    // Her timeout over, the Admin may manage it again.
    store.end_time_out(ws, dee).await.unwrap();
    relay_all(&access).await;
    assert_eq!(
        agreed(&w, ada, &made, manage, &people).await,
        ["Ada Lovelace", "Bo Xu", "Cy Park", "Dee Ford", "Mei Chen"]
    );

    // Handed to an Admin: the new owner holds it; the old one, holding
    // nothing else, no longer does.
    w.transfer_ownership(
        ada,
        &directory::TransferOwnership {
            workspace_id: made.id.clone(),
            principal_id: mei.as_bytes().to_vec(),
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    assert_eq!(
        agreed(&w, mei, &made, manage, &people).await,
        ["Bo Xu", "Cy Park", "Dee Ford", "Mei Chen"]
    );
    world.finish().await;
}

/// Only the owner, or someone who may time members out or manage roles
/// (who see timeouts and grants already), may ask who holds a
/// capability: anyone else could learn who is timed out (everyone, less
/// those holding a capability everyone holds). The whole list stays open
/// to every member.
#[tokio::test]
async fn only_the_owner_moderators_and_role_managers_may_filter() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", None).await;
    let mod_ = person(&w, &world, "mo", "Mo Dee", None).await;
    let roles = person(&w, &world, "ro", "Ro Lee", None).await;
    let fay = person(&w, &world, "fay", "Fay Lin", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[mod_, roles, fay]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let store = access.store();
    store
        .grant(
            ws,
            Capability::TimeoutMembers,
            Who::Person(mod_),
            None,
            None,
        )
        .await
        .unwrap();
    store
        .grant(ws, Capability::ManageRoles, Who::Person(roles), None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    let ask = holding(&made.id, "manage_invites", "", 0, 0);
    assert_eq!(
        w.fetch_members(fay, &ask).await,
        Err(Error::Forbidden(directory::NO_CAPABILITY_FILTER)),
        "a plain member is refused"
    );
    assert_eq!(
        w.fetch_members(fay, &holding(&made.id, "", "", 0, 0))
            .await
            .unwrap()
            .total,
        4,
        "the whole list stays theirs"
    );
    for who in [ada, mod_, roles] {
        assert_eq!(w.fetch_members(who, &ask).await.unwrap().total, 4);
    }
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
