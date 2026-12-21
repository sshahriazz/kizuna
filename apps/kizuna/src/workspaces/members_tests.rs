//! Members and roles as a member reads them (slice 7.4: the `@` picker)
//! against a real PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_access as roles;
use kizuna_contract_directory as directory;
use kizuna_module_access::NewRole;
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, service};
use super::super::{Error, Workspaces};

/// Signs `who` in and gives them `name` (and, if `Some`, a confirmed
/// username).
pub(in crate::workspaces) async fn person(
    w: &Workspaces,
    world: &World,
    who: &str,
    name: &str,
    username: Option<&str>,
) -> Uuid {
    let device = kizuna_contract_identity::DeviceInfo {
        name: "Test Mac".into(),
        platform: kizuna_contract_identity::Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    };
    let s = w
        .identity
        .exchange(&format!("fake:{who}:{who}@example.com"), &device)
        .await
        .unwrap();
    let id = Uuid::parse_str(&s.principal.id).unwrap();
    sqlx::query("UPDATE identity.profiles SET display_name = $2 WHERE principal_id = $1")
        .bind(id)
        .bind(name)
        .execute(&world.pool)
        .await
        .unwrap();
    if let Some(u) = username {
        w.identity.store().confirm_username(id, u).await.unwrap();
    }
    id
}

fn ask(ws: &[u8], query: &str, offset: u32, limit: u32) -> directory::FetchMembers {
    directory::FetchMembers {
        workspace_id: ws.to_vec(),
        query: query.into(),
        offset,
        limit,
        principal_ids: Vec::new(),
        by_group: false,
        capability: String::new(),
    }
}

fn names(m: &directory::Members) -> Vec<&str> {
    m.members.iter().map(|m| m.display_name.as_str()).collect()
}

/// A member finds members by the start of their name, a word of it or
/// their username, ignoring case, sorted by name and paged with the
/// total; each with their membership and the roles they hold, most
/// senior first. Someone who isn't a member is refused, the same as for a
/// workspace that doesn't exist. Roles are listed most senior first.
#[tokio::test]
async fn members_are_found_by_name_with_their_roles() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", Some("ada")).await;
    let mei = person(&w, &world, "mei", "Mei Chen", Some("mchen")).await;
    let bo = person(&w, &world, "bo", "bo xu", None).await;
    let odd = person(&w, &world, "odd", "50%_off", None).await;
    let outsider = person(&w, &world, "zed", "Mei Outsider", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[mei, bo, odd]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let store = access.store();
    let design = store
        .create_role(
            ws,
            &NewRole {
                name: "Design".into(),
                color: Some(0x00ff_8800),
                position: 5,
                hoist: true,
                mentionable: true,
            },
        )
        .await
        .unwrap();
    let admin = super::super::tests::role(&world, ws, "Admin").await;
    store
        .assign_role(ws, mei, design, None, None)
        .await
        .unwrap();
    store.assign_role(ws, mei, admin, None, None).await.unwrap();
    let ended = store
        .create_role(
            ws,
            &NewRole {
                name: "Ended".into(),
                color: None,
                position: 1,
                hoist: false,
                mentionable: false,
            },
        )
        .await
        .unwrap();
    store
        .assign_role(ws, bo, ended, Some(now_ms() + 300), None)
        .await
        .unwrap();

    // Everyone, by name ignoring case; the total with the page.
    let all = w.fetch_members(bo, &ask(&made.id, "", 0, 0)).await.unwrap();
    assert_eq!(
        names(&all),
        ["50%_off", "Ada Lovelace", "bo xu", "Mei Chen"]
    );
    assert_eq!(all.total, 4, "not the outsider");
    let m = all
        .members
        .iter()
        .find(|m| m.display_name == "Mei Chen")
        .unwrap();
    assert_eq!(m.username, "mchen");
    assert!(m.joined_at_ms > 0 && m.nickname.is_empty());
    let mei_roles: Vec<Uuid> = m
        .role_ids
        .iter()
        .map(|r| Uuid::from_slice(r).unwrap())
        .collect();
    let senior_first: Vec<Uuid> = store
        .roles(ws)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .filter(|id| *id == admin || *id == design)
        .collect();
    assert_eq!(mei_roles, senior_first, "most senior first");
    let b = all
        .members
        .iter()
        .find(|m| m.display_name == "bo xu")
        .unwrap();
    assert!(b.username.is_empty(), "not chosen yet");

    // By the start of the name, a word of it, or the username.
    for (q, expect) in [
        ("mei", vec!["Mei Chen"]),
        ("CHEN", vec!["Mei Chen"]),
        ("mch", vec!["Mei Chen"]),
        ("a", vec!["Ada Lovelace"]),
        ("xu", vec!["bo xu"]),
        ("50%", vec!["50%_off"]),
        ("%", vec![]),
        ("_", vec![]),
        ("ei", vec![]),
    ] {
        let found = w.fetch_members(ada, &ask(&made.id, q, 0, 0)).await.unwrap();
        assert_eq!(names(&found), expect, "{q:?}");
        assert_eq!(found.total as usize, expect.len(), "{q:?}");
    }

    // Pages: the total stays, past the end is empty.
    let page = w
        .fetch_members(ada, &ask(&made.id, "", 1, 2))
        .await
        .unwrap();
    assert_eq!(
        (names(&page), page.total),
        (vec!["Ada Lovelace", "bo xu"], 4)
    );
    let past = w
        .fetch_members(ada, &ask(&made.id, "", 9, 2))
        .await
        .unwrap();
    assert_eq!((past.members.len(), past.total), (0, 4));

    // Not a member, an unknown workspace: the same refusal.
    for asked in [
        ask(&made.id, "", 0, 0),
        ask(&bytes(Uuid::now_v7()), "", 0, 0),
    ] {
        assert_eq!(
            w.fetch_members(outsider, &asked).await,
            Err(Error::Forbidden(directory::NOT_A_MEMBER))
        );
    }
    assert!(matches!(
        w.fetch_members(ada, &ask(&[1, 2], "", 0, 0)).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        w.fetch_members(ada, &ask(&made.id, &"m".repeat(65), 0, 0))
            .await,
        Err(Error::Invalid(directory::QUERY_TOO_LONG.into()))
    );

    // Roles: most senior first, the base role last.
    let listed = w
        .fetch_roles(
            bo,
            &roles::FetchRoles {
                workspace_id: made.id.clone(),
            },
        )
        .await
        .unwrap()
        .roles;
    let positions: Vec<i32> = listed.iter().map(|r| r.position).collect();
    assert!(positions.windows(2).all(|p| p[0] >= p[1]), "{positions:?}");
    let last = listed.last().unwrap();
    assert!(last.is_base && last.name == "Member" && !last.mentionable);
    let d = listed.iter().find(|r| r.name == "Design").unwrap();
    assert_eq!(
        (d.colour, d.hoist, d.mentionable, d.id.as_slice()),
        (Some(0x00ff_8800), true, true, design.as_bytes().as_slice())
    );
    assert_eq!(
        w.fetch_roles(
            outsider,
            &roles::FetchRoles {
                workspace_id: made.id.clone()
            }
        )
        .await,
        Err(Error::Forbidden(roles::NOT_A_MEMBER))
    );

    // A role that has ended isn't held any more.
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let found = w
        .fetch_members(ada, &ask(&made.id, "bo", 0, 0))
        .await
        .unwrap();
    assert!(found.members[0].role_ids.is_empty());
}

/// O8: each of a member's roles comes with its end (0: for good), in the
/// same order as `role_ids`, to any member (not only role managers): the
/// same ends `access.role_assigned` tells everyone, so a role editor can
/// send the whole set back without making a timed role permanent. A role
/// given again for good loses its end; someone without roles has none.
#[tokio::test]
async fn each_role_comes_with_its_end_as_the_push_tells_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let ada = person(&w, &world, "ada", "Ada Lovelace", None).await;
    let mei = person(&w, &world, "mei", "Mei Chen", None).await;
    let bo = person(&w, &world, "bo", "Bo Xu", None).await;
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[mei, bo]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let (admin, moderator) = (
        super::super::tests::role(&world, ws, "Admin").await,
        super::super::tests::role(&world, ws, "Moderator").await,
    );
    let later = now_ms() + 86_400_000;
    let held = |held: &[(Uuid, i64)]| roles::roles::SetMemberRoles {
        workspace_id: made.id.clone(),
        principal_id: mei.as_bytes().to_vec(),
        roles: held
            .iter()
            .map(|(r, until_ms)| roles::roles::HeldRole {
                role_id: r.as_bytes().to_vec(),
                until_ms: *until_ms,
            })
            .collect(),
    };
    let told = w
        .set_member_roles(ada, &held(&[(moderator, later), (admin, 0)]))
        .await
        .unwrap()
        .value;
    let pushed: Vec<(Vec<u8>, i64)> = told
        .roles
        .iter()
        .map(|h| (h.role_id.clone(), h.until_ms))
        .collect();
    let read = |m: &directory::Member| -> Vec<(Vec<u8>, i64)> {
        assert_eq!(m.role_ids.len(), m.role_until_ms.len(), "aligned");
        m.role_ids
            .iter()
            .cloned()
            .zip(m.role_until_ms.iter().copied())
            .collect()
    };

    // Bo, who may not manage roles, reads them: most senior first, each
    // with its end, as the push said.
    let all = w.fetch_members(bo, &ask(&made.id, "", 0, 0)).await.unwrap();
    let m = all
        .members
        .iter()
        .find(|m| m.display_name == "Mei Chen")
        .unwrap();
    assert_eq!(
        read(m),
        [
            (admin.as_bytes().to_vec(), 0),
            (moderator.as_bytes().to_vec(), later)
        ]
    );
    assert_eq!(read(m), pushed);
    for other in all.members.iter().filter(|m| m.display_name != "Mei Chen") {
        assert!(other.role_until_ms.is_empty(), "{}", other.display_name);
    }

    // A profile card (some people by id) and the grouped list carry them
    // too.
    let card = w
        .fetch_members(
            bo,
            &directory::FetchMembers {
                principal_ids: vec![mei.as_bytes().to_vec()],
                ..ask(&made.id, "", 0, 0)
            },
        )
        .await
        .unwrap();
    assert_eq!(read(&card.members[0]), pushed);
    let grouped = w
        .fetch_members(
            bo,
            &directory::FetchMembers {
                by_group: true,
                ..ask(&made.id, "mei", 0, 0)
            },
        )
        .await
        .unwrap();
    assert_eq!(read(&grouped.members[0]), pushed);

    // Moderator given again for good: its end goes.
    w.set_member_roles(ada, &held(&[(moderator, 0), (admin, 0)]))
        .await
        .unwrap();
    let again = w
        .fetch_members(ada, &ask(&made.id, "mei", 0, 0))
        .await
        .unwrap();
    assert_eq!(again.members[0].role_until_ms, [0, 0]);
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
