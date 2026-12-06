//! The member list (slice 4.3): members grouped under their most senior
//! hoisted role, everyone else last; within a group by presence as the
//! asker sees it, then by name; each group's total; against a real
//! PostgreSQL and SpiceDB, as the workspace tests.

use std::collections::HashMap;

use kizuna_contract_directory as directory;
use kizuna_module_access::NewRole;
use uuid::Uuid;

use super::super::tests::{World, join, role, service};
use super::OFFLINE;
use super::members_tests::person;

fn listed(ws: &[u8], query: &str, offset: u32, limit: u32) -> directory::FetchMembers {
    directory::FetchMembers {
        workspace_id: ws.to_vec(),
        query: query.into(),
        offset,
        limit,
        by_group: true,
        ..directory::FetchMembers::default()
    }
}

fn names(m: &directory::Members) -> Vec<&str> {
    m.members.iter().map(|m| m.display_name.as_str()).collect()
}

fn groups(m: &directory::Members) -> Vec<(Vec<u8>, u32)> {
    m.groups
        .iter()
        .map(|g| (g.role_id.clone(), g.total))
        .collect()
}

/// Admins, then Moderators (hoisted, most senior first), then everyone
/// else, whatever other roles they hold; one with two hoisted roles is
/// under the senior one. Within a group: online, idle, do not disturb,
/// offline, then by name. Totals per group, with a query only the matches;
/// pages carry on in the same order. Without `by_group` nothing changes.
#[tokio::test]
async fn the_member_list_is_grouped_by_role_then_presence() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei Chen", None).await;
    let bo = person(&w, &world, "bo", "Bo Xu", None).await;
    let cy = person(&w, &world, "cy", "Cy Twombly", None).await;
    let dee = person(&w, &world, "dee", "Dee Dee", None).await;
    let eve = person(&w, &world, "eve", "Eve Arden", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Community)
        .await
        .unwrap();
    join(&w, &access, &made, &[mei, bo, cy, dee, eve]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let store = access.store();
    let admin = role(&world, ws, "Admin").await;
    let moderator = role(&world, ws, "Moderator").await;
    let quiet = store
        .create_role(
            ws,
            &NewRole {
                name: "Quiet".into(),
                color: None,
                position: 9,
                hoist: false,
                mentionable: false,
            },
        )
        .await
        .unwrap();
    for (who, r) in [
        (mei, admin),
        (cy, moderator),
        (cy, admin),
        (bo, moderator),
        (dee, quiet),
    ] {
        store.assign_role(ws, who, r, None, None).await.unwrap();
    }
    // Dee and Bo online, Eve idle, Mei do not disturb; the rest offline.
    let seen: HashMap<Uuid, i16> = [(dee, 0), (bo, 0), (eve, 1), (mei, 2)].into();
    let presence = |ids: &[Uuid]| -> Vec<i16> {
        ids.iter()
            .map(|id| seen.get(id).copied().unwrap_or(OFFLINE))
            .collect()
    };
    let a = admin.as_bytes().to_vec();
    let m = moderator.as_bytes().to_vec();

    let all = w
        .fetch_members_seen(eve, &listed(&made.id, "", 0, 0), presence)
        .await
        .unwrap();
    assert_eq!(
        names(&all),
        [
            "Mei Chen",
            "Cy Twombly",
            "Bo Xu",
            "Dee Dee",
            "Eve Arden",
            "Ada Lovelace"
        ]
    );
    assert_eq!(all.total, 6);
    assert_eq!(
        groups(&all),
        [(a.clone(), 2), (m.clone(), 1), (Vec::new(), 3)]
    );
    let of: Vec<&[u8]> = all
        .members
        .iter()
        .map(|x| x.group_role_id.as_slice())
        .collect();
    assert_eq!(of, [&a[..], &a, &m, &[], &[], &[]]);
    let cy_roles = &all.members[1].role_ids;
    assert_eq!(cy_roles.len(), 2, "both roles still listed");

    // Pages carry on in the list's order, the groups with each.
    let page = w
        .fetch_members_seen(eve, &listed(&made.id, "", 2, 2), presence)
        .await
        .unwrap();
    assert_eq!(names(&page), ["Bo Xu", "Dee Dee"]);
    assert_eq!(page.groups, all.groups);

    // A query counts only its matches.
    let found = w
        .fetch_members_seen(eve, &listed(&made.id, "d", 0, 0), presence)
        .await
        .unwrap();
    assert_eq!(names(&found), ["Dee Dee"]);
    assert_eq!(groups(&found), [(Vec::new(), 1)]);

    // Some people by id: grouped among them only.
    let only = directory::FetchMembers {
        principal_ids: vec![bo.as_bytes().to_vec(), ada.as_bytes().to_vec()],
        ..listed(&made.id, "", 0, 0)
    };
    let two = w.fetch_members_seen(eve, &only, presence).await.unwrap();
    assert_eq!(names(&two), ["Bo Xu", "Ada Lovelace"]);
    assert_eq!(groups(&two), [(m.clone(), 1), (Vec::new(), 1)]);

    // Not grouped: by name, as before, with no groups.
    let plain = w
        .fetch_members_seen(
            eve,
            &directory::FetchMembers {
                by_group: false,
                ..listed(&made.id, "", 0, 0)
            },
            |_| panic!("presence isn't asked for a plain list"),
        )
        .await
        .unwrap();
    assert_eq!(
        names(&plain),
        [
            "Ada Lovelace",
            "Bo Xu",
            "Cy Twombly",
            "Dee Dee",
            "Eve Arden",
            "Mei Chen"
        ]
    );
    assert!(plain.groups.is_empty());
    assert!(plain.members.iter().all(|x| x.group_role_id.is_empty()));

    // A role that stops being hoisted stops being a group.
    sqlx::query("UPDATE access.roles SET hoist = false WHERE id = $1")
        .bind(moderator)
        .execute(&world.pool)
        .await
        .unwrap();
    let after = w
        .fetch_members_seen(eve, &listed(&made.id, "", 0, 0), presence)
        .await
        .unwrap();
    assert_eq!(groups(&after), [(a, 2), (Vec::new(), 4)]);
}
