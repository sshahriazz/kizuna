//! A server admin's list of hidden communities (follow-up to 4.8) against
//! a real PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_directory::{self as contract, Kind, discover as d};
use uuid::Uuid;

use super::super::moderation::tests::keyed;
use super::super::tests::World;
use super::super::{Error, Workspaces};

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

async fn hide(w: &Workspaces, who: Uuid, made: &contract::Workspace, hidden: bool) {
    let asked = d::SetDiscoverHidden {
        workspace_id: made.id.clone(),
        hidden,
    };
    w.set_discover_hidden(who, &asked).await.unwrap();
}

fn page(limit: u32, before: Option<(i64, Vec<u8>)>) -> d::FetchDiscoverHidden {
    let (before_ms, before_id) = before.unwrap_or_default();
    d::FetchDiscoverHidden {
        before_ms,
        before_id,
        limit,
    }
}

fn names(list: &d::HiddenWorkspaces) -> Vec<&str> {
    list.workspaces
        .iter()
        .map(|h| h.workspace.as_ref().unwrap().name.as_str())
        .collect()
}

/// Only a server admin lists the hidden communities: the most recently
/// hidden first, a page at a time, each with when and by whom; one shown
/// again leaves the list.
#[tokio::test]
async fn a_server_admin_lists_the_hidden_communities() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let ada = Uuid::now_v7();
    let root = server_admin(&w).await;
    let first = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let second = w.create(ada, "Chess", Kind::Community).await.unwrap();
    let list = |who, asked| {
        let w = w.clone();
        async move { w.fetch_discover_hidden(who, &asked).await }
    };
    assert!(
        list(root, page(0, None))
            .await
            .unwrap()
            .workspaces
            .is_empty()
    );

    hide(&w, root, &first, true).await;
    hide(&w, root, &second, true).await;
    assert_eq!(
        list(ada, page(0, None)).await,
        Err(Error::Forbidden(d::NOT_SERVER_ADMIN))
    );
    let all = list(root, page(0, None)).await.unwrap();
    assert_eq!(names(&all), ["Chess", "Book club"]);
    assert!(!all.more);
    let shown = &all.workspaces[0];
    assert_eq!(shown.hidden_by, root.as_bytes().to_vec());
    assert!(shown.hidden_at_ms > 0);
    let card = shown.workspace.as_ref().unwrap();
    assert_eq!((card.id.clone(), card.joined), (second.id.clone(), false));

    // A page at a time, after the last one's place.
    let one = list(root, page(1, None)).await.unwrap();
    assert_eq!((names(&one), one.more), (vec!["Chess"], true));
    let last = &one.workspaces[0];
    let cursor = (
        last.hidden_at_ms,
        last.workspace.as_ref().unwrap().id.clone(),
    );
    let next = list(root, page(1, Some(cursor))).await.unwrap();
    assert_eq!((names(&next), next.more), (vec!["Book club"], false));
    assert_eq!(
        list(root, page(0, Some((0, second.id.clone())))).await,
        Err(Error::Invalid(d::HALF_A_CURSOR.into()))
    );

    // Shown again: off the list.
    hide(&w, root, &first, false).await;
    assert_eq!(names(&list(root, page(0, None)).await.unwrap()), ["Chess"]);
    world.finish().await;
}
