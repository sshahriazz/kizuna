//! Discover and open join (slice 4.8) against a real PostgreSQL and
//! SpiceDB, as the workspace tests. A community is made old enough by
//! moving its `created_at` back.

use kizuna_contract_access::screening as s;
use kizuna_contract_audit as audit;
use kizuna_contract_directory::{self as contract, Kind, Visibility, discover as d};
use uuid::Uuid;

use super::super::moderation::tests::{keyed, say};
use super::super::once::Key;
use super::super::tests::{World, join, relay_all, role};
use super::super::{Error, Workspaces};

pub(super) fn id_of(made: &contract::Workspace) -> Uuid {
    Uuid::from_slice(&made.id).unwrap()
}

fn search(query: &str) -> d::DiscoverWorkspaces {
    d::DiscoverWorkspaces {
        query: query.into(),
        ..d::DiscoverWorkspaces::default()
    }
}

/// The names Discover shows `who` for `query`.
async fn found(w: &Workspaces, who: Uuid, query: &str) -> Vec<String> {
    w.discover_workspaces(who, &search(query))
        .await
        .unwrap()
        .workspaces
        .into_iter()
        .map(|l| l.name)
        .collect()
}

/// Gives `made` a description and makes it two days old: listable.
pub(super) async fn ready(
    world: &World,
    w: &Workspaces,
    made: &contract::Workspace,
    description: &str,
) {
    let owner = Uuid::from_slice(&made.owner_id).unwrap();
    w.update_workspace(
        owner,
        &contract::UpdateWorkspace {
            workspace_id: made.id.clone(),
            description: Some(description.into()),
            ..contract::UpdateWorkspace::default()
        },
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE directory.workspaces SET created_at = now() - interval '2 days' WHERE id = $1",
    )
    .bind(id_of(made))
    .execute(&world.pool)
    .await
    .unwrap();
}

fn visibility(made: &contract::Workspace, v: Visibility) -> contract::UpdateWorkspace {
    contract::UpdateWorkspace {
        workspace_id: made.id.clone(),
        visibility: Some(v.into()),
        ..contract::UpdateWorkspace::default()
    }
}

fn hide(made: &contract::Workspace, hidden: bool) -> d::SetDiscoverHidden {
    d::SetDiscoverHidden {
        workspace_id: made.id.clone(),
        hidden,
    }
}

/// A server admin, signed in.
async fn server_admin(w: &Workspaces) -> Uuid {
    let device = kizuna_contract_identity::DeviceInfo {
        name: "Test Mac".into(),
        platform: kizuna_contract_identity::Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    };
    let s = w
        .identity
        .exchange("fake:root:root@example.com:kizuna_admin", &device)
        .await
        .unwrap();
    Uuid::parse_str(&s.principal.id).unwrap()
}

/// Only a public community with a description, old and big enough, that
/// screens newcomers and isn't hidden is listed; search matches its name
/// or description; a preview shows the channels everyone sees.
#[tokio::test]
async fn discover_lists_only_ready_public_communities() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let root = server_admin(&w).await;
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let team = w.create(ada, "Studio", Kind::Team).await.unwrap();
    relay_all(&access).await;

    // No description, and new: not yet.
    assert!(found(&w, bo, "").await.is_empty());
    let preview = d::PreviewWorkspace {
        workspace_id: made.id.clone(),
    };
    assert_eq!(
        w.preview_workspace(bo, &preview).await.map(|_| ()),
        Err(Error::NotFound(d::NOT_LISTED.into()))
    );
    ready(&world, &w, &made, "Books, monthly. 100% fun").await;
    ready(&world, &w, &team, "Our studio").await;
    assert_eq!(found(&w, bo, "").await, vec!["Book club"], "teams never");

    // Search: name or description, `%` taken literally.
    assert_eq!(found(&w, bo, "monthly").await, vec!["Book club"]);
    assert_eq!(found(&w, bo, "BOOK").await, vec!["Book club"]);
    assert_eq!(found(&w, bo, "100%").await, vec!["Book club"]);
    assert!(found(&w, bo, "%chess").await.is_empty());
    assert_eq!(
        w.discover_workspaces(bo, &search(&"x".repeat(d::DISCOVER_QUERY_MAX + 1)))
            .await
            .map(|_| ()),
        Err(Error::Invalid(d::QUERY_TOO_LONG.into()))
    );
    let mine = w.discover_workspaces(ada, &search("")).await.unwrap();
    assert!(mine.workspaces[0].joined && mine.total == 1);
    let theirs = w.discover_workspaces(bo, &search("")).await.unwrap();
    assert!(!theirs.workspaces[0].joined);
    assert_eq!(theirs.workspaces[0].member_count, 1);

    // The preview: the card and the channels everyone sees.
    let seen = w.preview_workspace(bo, &preview).await.unwrap();
    assert_eq!(seen.workspace.unwrap().name, "Book club");
    assert!(seen.channel_names.iter().any(|n| n == "general"));
    assert!(seen.channel_names.iter().any(|n| n == "rules"));
    assert!(seen.rules_screening);

    // Private: gone, and the same answer as for no community at all.
    w.update_workspace(ada, &visibility(&made, Visibility::Private))
        .await
        .unwrap();
    assert!(found(&w, bo, "").await.is_empty());
    assert_eq!(
        w.preview_workspace(bo, &preview).await.map(|_| ()),
        Err(Error::NotFound(d::NOT_LISTED.into()))
    );
    w.update_workspace(ada, &visibility(&made, Visibility::Public))
        .await
        .unwrap();
    assert_eq!(found(&w, bo, "").await.len(), 1);

    // Without rules screening: not listed.
    let screening = |enabled| s::UpdateRulesScreening {
        workspace_id: made.id.clone(),
        enabled: Some(enabled),
        rules_channel_id: None,
    };
    w.update_rules_screening(ada, &screening(false))
        .await
        .unwrap();
    assert!(found(&w, bo, "").await.is_empty());
    w.update_rules_screening(ada, &screening(true))
        .await
        .unwrap();
    assert_eq!(found(&w, bo, "").await.len(), 1);

    // Hidden by a server admin (only), and shown again; in the log.
    assert_eq!(
        w.set_discover_hidden(ada, &hide(&made, true))
            .await
            .map(|_| ()),
        Err(Error::Forbidden(d::NOT_SERVER_ADMIN))
    );
    let (hidden, changed) = w
        .set_discover_hidden(root, &hide(&made, true))
        .await
        .unwrap();
    assert!(hidden.hidden && changed);
    assert!(found(&w, bo, "").await.is_empty());
    assert_eq!(
        w.join_workspace(bo, id_of(&made)).await.map(|_| ()),
        Err(Error::NotFound(d::NOT_LISTED.into()))
    );
    let (_, again) = w
        .set_discover_hidden(root, &hide(&made, true))
        .await
        .unwrap();
    assert!(!again, "already hidden");
    w.set_discover_hidden(root, &hide(&made, false))
        .await
        .unwrap();
    assert_eq!(found(&w, bo, "").await.len(), 1);
    assert_eq!(
        w.set_discover_hidden(root, &hide(&contract::Workspace::default(), true))
            .await
            .map(|_| ()),
        Err(Error::Invalid(super::super::MALFORMED.into()))
    );
    let log = w
        .fetch_audit_events(
            ada,
            &audit::FetchAuditEvents {
                workspace_id: made.id.clone(),
                actions: vec![audit::DISCOVER_HIDDEN.into()],
                ..audit::FetchAuditEvents::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(log.events.len(), 2, "a repeat isn't logged");
    assert_eq!(log.events[0].changes[0].after, "false", "shown again");

    // Too few members for the server's rule.
    let mut strict = w.clone();
    strict.config.discover.min_members = 2;
    assert!(found(&strict, bo, "").await.is_empty());
    world.finish().await;
}

/// Joining a listed community without an invite: the newcomer waits for
/// the rules, it is in the audit log (and an invite's join too), once per
/// key; a banned person can't; joining again changes nothing.
#[tokio::test]
async fn people_join_listed_communities_and_agree_first() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, bo, cy, mei) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let ws = id_of(&made);
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[cy]).await;
    ready(&world, &w, &made, "Books, monthly.").await;

    let asked = d::JoinWorkspace {
        workspace_id: made.id.clone(),
    };
    let key = Key::new(Uuid::now_v7(), d::JOIN_WORKSPACE, &made.id);
    let first = w.join_workspace_once(bo, &asked, Some(key)).await.unwrap();
    assert!(first.joined && !first.replayed);
    assert!(first.posted.is_some(), "\"joined\" in #general");
    let replay = w.join_workspace_once(bo, &asked, Some(key)).await.unwrap();
    assert!(replay.replayed && !replay.joined);
    assert_eq!(replay.workspace.id, first.workspace.id);
    let again = w.join_workspace(bo, ws).await.unwrap();
    assert!(!again.joined && again.posted.is_none());
    relay_all(&access).await;

    // In, but waiting for the rules.
    assert_eq!(
        w.send_message_once(bo, &say(general, "hi"), None)
            .await
            .map(|_| ()),
        Err(Error::Forbidden(s::AGREE_FIRST))
    );
    w.agree_to_rules(
        bo,
        &s::AgreeToRules {
            workspace_id: made.id.clone(),
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    assert!(
        w.send_message_once(bo, &say(general, "hi"), None)
            .await
            .is_ok()
    );
    let listed = w.discover_workspaces(bo, &search("")).await.unwrap();
    assert!(listed.workspaces[0].joined);
    assert_eq!(listed.workspaces[0].member_count, 3);

    // Banned: refused, nothing joined.
    w.ban_member(
        ada,
        &kizuna_contract_access::moderation::BanMember {
            workspace_id: made.id.clone(),
            principal_id: cy.as_bytes().to_vec(),
            reason: String::new(),
            delete_messages: 0,
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    assert_eq!(
        w.join_workspace(cy, ws).await.map(|_| ()),
        Err(Error::Forbidden(contract::BANNED))
    );

    // Every join is in the log, with how they got in.
    w.join_workspace(mei, ws).await.unwrap();
    let log = w
        .fetch_audit_events(
            ada,
            &audit::FetchAuditEvents {
                workspace_id: made.id.clone(),
                actions: vec![audit::MEMBER_JOINED.into()],
                ..audit::FetchAuditEvents::default()
            },
        )
        .await
        .unwrap();
    let via: Vec<&str> = log
        .events
        .iter()
        .map(|e| e.changes[0].after.as_str())
        .collect();
    assert_eq!(via, vec!["discover", "discover", "invite"]);
    world.finish().await;
}

/// Only the owner makes a community public or private; a team stays
/// private.
#[tokio::test]
async fn only_the_owner_changes_who_may_find_a_community() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, cy) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let team = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[cy]).await;
    let admin = role(&world, id_of(&made), "Admin").await;
    access
        .store()
        .assign_role(id_of(&made), cy, admin, None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    assert_eq!(
        w.update_workspace(cy, &visibility(&made, Visibility::Private))
            .await
            .map(|_| ()),
        Err(Error::Forbidden(d::VISIBILITY_OWNER_ONLY))
    );
    // The same value isn't a change: an admin may send it.
    assert!(
        w.update_workspace(cy, &visibility(&made, Visibility::Public))
            .await
            .is_ok()
    );
    assert_eq!(
        w.update_workspace(ada, &visibility(&team, Visibility::Public))
            .await
            .map(|_| ()),
        Err(Error::Invalid(d::TEAMS_ARE_PRIVATE.into()))
    );
    let private = w
        .update_workspace(ada, &visibility(&made, Visibility::Private))
        .await
        .unwrap();
    assert_eq!(private.workspace.visibility(), Visibility::Private);
    let log = w
        .fetch_audit_events(
            ada,
            &audit::FetchAuditEvents {
                workspace_id: made.id.clone(),
                actions: vec![audit::WORKSPACE_UPDATED.into()],
                ..audit::FetchAuditEvents::default()
            },
        )
        .await
        .unwrap();
    let change = &log.events[0].changes[0];
    assert_eq!(
        (change.field.as_str(), change.after.as_str()),
        ("visibility", "private")
    );
    world.finish().await;
}

/// A search lists the best matches first (the name starts with it, then a
/// word of the name does, then the name has it, then only the
/// description does), then most members; no search: most members first.
#[tokio::test]
async fn discover_ranks_a_search_by_how_well_it_matches() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    // Bigger as the match gets worse, so size alone would reverse them.
    for (name, description, members) in [
        ("Chess club", "Weekly", 2),
        ("Tuesday chess", "Weekly", 30),
        ("Bookchess", "Weekly", 40),
        ("Games", "Chess and go", 50),
    ] {
        let made = w.create(ada, name, Kind::Community).await.unwrap();
        relay_all(&access).await;
        ready(&world, &w, &made, description).await;
        sqlx::query("UPDATE directory.workspaces SET member_count = $2 WHERE id = $1")
            .bind(id_of(&made))
            .bind(members)
            .execute(&world.pool)
            .await
            .unwrap();
    }
    relay_all(&access).await;
    assert_eq!(
        found(&w, bo, "chess").await,
        ["Chess club", "Tuesday chess", "Bookchess", "Games"]
    );
    assert_eq!(
        found(&w, bo, "").await,
        ["Games", "Bookchess", "Tuesday chess", "Chess club"]
    );
    world.finish().await;
}
