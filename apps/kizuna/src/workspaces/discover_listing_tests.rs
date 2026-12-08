//! A community's category and primary language (follow-up of 4.8) against
//! a real PostgreSQL and SpiceDB, as the Discover tests: only its owner
//! sets them, checked; its card shows them; Discover filters by them.

use kizuna_contract_audit as audit;
use kizuna_contract_directory::{self as contract, Category, Kind, category, discover as d};
use uuid::Uuid;

use super::super::moderation::tests::keyed;
use super::super::tests::{World, join, relay_all, role};
use super::super::{Error, MALFORMED, Workspaces};
use super::tests::{id_of, ready};

fn listing(
    made: &contract::Workspace,
    category: Option<Category>,
    language: Option<&str>,
) -> contract::UpdateWorkspace {
    contract::UpdateWorkspace {
        workspace_id: made.id.clone(),
        category: category.map(Into::into),
        language: language.map(Into::into),
        ..contract::UpdateWorkspace::default()
    }
}

/// The names Discover shows `who` for a category and language.
async fn filtered(w: &Workspaces, who: Uuid, category: Category, language: &str) -> Vec<String> {
    w.discover_workspaces(
        who,
        &d::DiscoverWorkspaces {
            category: category.into(),
            language: language.into(),
            ..d::DiscoverWorkspaces::default()
        },
    )
    .await
    .unwrap()
    .workspaces
    .into_iter()
    .map(|l| l.name)
    .collect()
}

#[tokio::test]
async fn an_owner_files_their_community_and_discover_filters_by_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let chess = w.create(ada, "Chess club", Kind::Community).await.unwrap();
    let books = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let synth = w.create(bo, "Synth makers", Kind::Community).await.unwrap();
    let team = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &chess, &[cy]).await;
    let admin = role(&world, id_of(&chess), "Admin").await;
    access
        .store()
        .assign_role(id_of(&chess), cy, admin, None, None)
        .await
        .unwrap();
    relay_all(&access).await;
    for made in [&chess, &books, &synth] {
        ready(&world, &w, made, "Weekly").await;
    }

    // The owner's; the tag kept in its canonical case.
    let filed = w
        .update_workspace(ada, &listing(&chess, Some(Category::Gaming), Some("pt-br")))
        .await
        .unwrap();
    assert!(filed.changed);
    assert_eq!(
        (
            filed.workspace.category(),
            filed.workspace.language.as_str()
        ),
        (Category::Gaming, "pt-BR")
    );
    w.update_workspace(ada, &listing(&books, Some(Category::Education), Some("en")))
        .await
        .unwrap();
    w.update_workspace(bo, &listing(&synth, Some(Category::Music), Some("pt-BR")))
        .await
        .unwrap();

    // An admin who isn't the owner, a team, a bad tag, an unknown category.
    assert_eq!(
        w.update_workspace(cy, &listing(&chess, Some(Category::Sports), None))
            .await
            .map(|_| ()),
        Err(Error::Forbidden(category::LISTING_OWNER_ONLY))
    );
    assert!(
        w.update_workspace(cy, &listing(&chess, Some(Category::Gaming), Some("PT-BR")))
            .await
            .is_ok_and(|u| !u.changed),
        "the same values aren't a change: an admin may send them"
    );
    assert_eq!(
        w.update_workspace(ada, &listing(&team, None, Some("en")))
            .await
            .map(|_| ()),
        Err(Error::Invalid(category::COMMUNITIES_ONLY.into()))
    );
    assert_eq!(
        w.update_workspace(ada, &listing(&books, None, Some("english")))
            .await
            .map(|_| ()),
        Err(Error::Invalid(category::BAD_LANGUAGE.into()))
    );
    let mut unknown = listing(&books, None, None);
    unknown.category = Some(99);
    assert_eq!(
        w.update_workspace(ada, &unknown).await.map(|_| ()),
        Err(Error::Invalid(MALFORMED.into()))
    );

    // The cards show them; the filters narrow the list.
    let all = w
        .discover_workspaces(bo, &d::DiscoverWorkspaces::default())
        .await
        .unwrap();
    let card = all
        .workspaces
        .iter()
        .find(|l| l.name == "Chess club")
        .unwrap();
    assert_eq!(
        (card.category(), card.language.as_str()),
        (Category::Gaming, "pt-BR")
    );
    assert_eq!(all.total, 3);
    assert_eq!(filtered(&w, bo, Category::Gaming, "").await, ["Chess club"]);
    assert_eq!(
        filtered(&w, bo, Category::Unspecified, "Pt-Br").await,
        ["Chess club", "Synth makers"],
        "most members first"
    );
    assert_eq!(
        filtered(&w, bo, Category::Music, "pt-BR").await,
        ["Synth makers"]
    );
    assert!(filtered(&w, bo, Category::Science, "").await.is_empty());
    assert_eq!(
        w.discover_workspaces(
            bo,
            &d::DiscoverWorkspaces {
                language: "en_GB".into(),
                ..d::DiscoverWorkspaces::default()
            }
        )
        .await
        .map(|_| ()),
        Err(Error::Invalid(category::BAD_LANGUAGE.into()))
    );

    // Cleared: unspecified and empty; and in the audit log.
    let cleared = w
        .update_workspace(ada, &listing(&chess, Some(Category::Unspecified), Some("")))
        .await
        .unwrap();
    assert_eq!(
        (
            cleared.workspace.category(),
            cleared.workspace.language.as_str()
        ),
        (Category::Unspecified, "")
    );
    assert!(filtered(&w, bo, Category::Gaming, "").await.is_empty());
    let log = w
        .fetch_audit_events(
            ada,
            &audit::FetchAuditEvents {
                workspace_id: chess.id.clone(),
                actions: vec![audit::WORKSPACE_UPDATED.into()],
                ..audit::FetchAuditEvents::default()
            },
        )
        .await
        .unwrap();
    let changes: Vec<(&str, &str, &str)> = log.events[0]
        .changes
        .iter()
        .map(|c| (c.field.as_str(), c.before.as_str(), c.after.as_str()))
        .collect();
    assert_eq!(
        changes,
        [("category", "Gaming", ""), ("language", "pt-BR", "")]
    );
    world.finish().await;
}
