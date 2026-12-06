//! Workspace settings → Overview (slice 4.6) against a real PostgreSQL and
//! SpiceDB, as the workspace tests.

use kizuna_contract_directory as contract;
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, role, service};
use super::super::{Error, Workspaces};

fn update(ws: &[u8]) -> contract::UpdateWorkspace {
    contract::UpdateWorkspace {
        workspace_id: ws.to_vec(),
        ..contract::UpdateWorkspace::default()
    }
}

fn transfer(ws: &[u8], to: Uuid) -> contract::TransferOwnership {
    contract::TransferOwnership {
        workspace_id: ws.to_vec(),
        principal_id: to.as_bytes().to_vec(),
    }
}

async fn seen_by(w: &Workspaces, who: Uuid) -> contract::Workspace {
    w.mine(who).await.unwrap().workspaces.remove(0)
}

/// Admins change the name, description, colour and default channel; only
/// what changed is written, and every member is told. Plain members and
/// strangers can't; bad values are refused.
#[tokio::test]
async fn admins_change_the_overview_and_members_hear_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy, stranger) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w
        .create(ada, "Book club", contract::Kind::Community)
        .await
        .unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    join(&w, &access, &made, &[bo, cy]).await;
    let admin = role(&world, ws, "Admin").await;
    access
        .store()
        .assign_role(ws, cy, admin, None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    let rename = contract::UpdateWorkspace {
        name: Some("  Readers ".into()),
        description: Some(" Books, monthly. ".into()),
        icon_colour: Some(3),
        ..update(&made.id)
    };
    assert_eq!(
        w.update_workspace(bo, &rename).await,
        Err(Error::Forbidden(contract::NO_MANAGE))
    );
    assert_eq!(
        w.update_workspace(stranger, &rename).await,
        Err(Error::Forbidden(contract::NOT_A_MEMBER))
    );
    let done = w.update_workspace(cy, &rename).await.unwrap();
    assert!(done.changed);
    let mut audience = done.audience.clone();
    audience.sort();
    let mut everyone = vec![ada, bo, cy];
    everyone.sort();
    assert_eq!(audience, everyone);
    let x = &done.workspace;
    assert_eq!(
        (
            x.name.as_str(),
            x.description.as_str(),
            x.icon_colour,
            x.slug.as_str()
        ),
        ("Readers", "Books, monthly.", Some(3), made.slug.as_str()),
        "the slug stays"
    );
    assert_eq!(seen_by(&w, bo).await.name, "Readers");

    // The same again, and the default channel it has: nothing written.
    let again = w.update_workspace(cy, &rename).await.unwrap();
    assert!(!again.changed && again.audience.is_empty());
    let same = contract::UpdateWorkspace {
        default_channel_id: general.clone(),
        ..update(&made.id)
    };
    assert!(!w.update_workspace(cy, &same).await.unwrap().changed);

    // Refused.
    for (bad, why) in [
        (
            contract::UpdateWorkspace {
                icon_colour: Some(contract::ICON_COLOURS),
                ..update(&made.id)
            },
            contract::BAD_ICON_COLOUR,
        ),
        (
            contract::UpdateWorkspace {
                icon_colour: Some(1),
                clear_icon_colour: true,
                ..update(&made.id)
            },
            contract::BAD_ICON_COLOUR,
        ),
        (
            contract::UpdateWorkspace {
                description: Some("x".repeat(contract::DESCRIPTION_MAX + 1)),
                ..update(&made.id)
            },
            contract::DESCRIPTION_TOO_LONG,
        ),
        (
            contract::UpdateWorkspace {
                default_channel_id: Uuid::now_v7().as_bytes().to_vec(),
                ..update(&made.id)
            },
            contract::BAD_DEFAULT_CHANNEL,
        ),
    ] {
        assert_eq!(
            w.update_workspace(cy, &bad).await,
            Err(Error::Invalid(why.into()))
        );
    }
    assert!(matches!(
        w.update_workspace(
            cy,
            &contract::UpdateWorkspace {
                name: Some("   ".into()),
                ..update(&made.id)
            }
        )
        .await,
        Err(Error::Invalid(_))
    ));

    // The colour back to the default; the description cleared.
    let plain = contract::UpdateWorkspace {
        description: Some(String::new()),
        clear_icon_colour: true,
        ..update(&made.id)
    };
    let done = w.update_workspace(cy, &plain).await.unwrap();
    assert!(done.changed);
    assert_eq!(
        (
            done.workspace.description.as_str(),
            done.workspace.icon_colour
        ),
        ("", None)
    );
    world.finish().await;
}

/// The owner hands the workspace to an admin, at once; nobody else can,
/// and not to a plain member. The old owner keeps their roles (none here),
/// so they can no longer manage it, and may now leave.
#[tokio::test]
async fn the_owner_hands_the_workspace_to_an_admin() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", contract::Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let admin = role(&world, ws, "Admin").await;
    access
        .store()
        .assign_role(ws, cy, admin, None, None)
        .await
        .unwrap();
    relay_all(&access).await;

    assert_eq!(
        w.transfer_ownership(cy, &transfer(&made.id, bo)).await,
        Err(Error::Forbidden(contract::OWNER_ONLY))
    );
    assert_eq!(
        w.transfer_ownership(ada, &transfer(&made.id, ada)).await,
        Err(Error::Invalid(contract::TRANSFER_TO_YOURSELF.into()))
    );
    assert_eq!(
        w.transfer_ownership(ada, &transfer(&made.id, bo)).await,
        Err(Error::Invalid(contract::TRANSFER_TO_ADMIN.into())),
        "a plain member"
    );
    assert_eq!(
        w.transfer_ownership(ada, &transfer(&made.id, Uuid::now_v7()))
            .await,
        Err(Error::Invalid(contract::TRANSFER_TO_ADMIN.into())),
        "not a member"
    );

    let done = w
        .transfer_ownership(ada, &transfer(&made.id, cy))
        .await
        .unwrap();
    assert!(done.changed);
    assert_eq!(done.workspace.owner_id, cy.as_bytes().to_vec());
    assert_eq!(done.audience.len(), 3);
    relay_all(&access).await;
    assert_eq!(
        w.transfer_ownership(ada, &transfer(&made.id, cy)).await,
        Err(Error::Forbidden(contract::OWNER_ONLY)),
        "not hers any more"
    );
    assert_eq!(
        w.update_workspace(
            ada,
            &contract::UpdateWorkspace {
                name: Some("Mine".into()),
                ..update(&made.id)
            }
        )
        .await,
        Err(Error::Forbidden(contract::NO_MANAGE))
    );
    assert!(
        w.leave(
            ada,
            &contract::LeaveWorkspace {
                workspace_id: made.id.clone()
            }
        )
        .await
        .unwrap()
        .changed
    );
    assert_eq!(
        w.leave(
            cy,
            &contract::LeaveWorkspace {
                workspace_id: made.id.clone()
            }
        )
        .await,
        Err(Error::Forbidden(contract::OWNER_STAYS))
    );
    world.finish().await;
}

/// Overview's numbers: members, channels not archived, and the messages of
/// the last 7 UTC days from the daily counts; for those who manage the
/// workspace only.
#[tokio::test]
async fn admins_see_the_workspace_numbers() {
    use kizuna_contract_messaging::{self as messaging, stats};

    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", contract::Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo]).await;
    let asked = messaging::FetchWorkspaceStats {
        workspace_id: made.id.clone(),
    };
    assert_eq!(
        w.workspace_stats(bo, &asked).await,
        Err(Error::Forbidden(stats::NO_STATS))
    );
    assert_eq!(
        w.workspace_stats(Uuid::now_v7(), &asked).await,
        Err(Error::Forbidden(contract::NOT_A_MEMBER))
    );
    let channels: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM conversation.channels
         WHERE workspace_id = $1 AND archived_at IS NULL AND kind <> 'thread'",
    )
    .bind(ws)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    for (days_ago, n) in [(0, 5), (6, 2), (7, 40)] {
        sqlx::query(
            "INSERT INTO messaging.workspace_activity_daily (workspace_id, day, messages)
             VALUES ($1, (now() AT TIME ZONE 'UTC')::date - $2::int, $3)",
        )
        .bind(ws)
        .bind(days_ago)
        .bind(n)
        .execute(&world.pool)
        .await
        .unwrap();
    }
    let got = w.workspace_stats(ada, &asked).await.unwrap();
    assert_eq!(
        (
            got.messages_this_week,
            i64::from(got.channel_count),
            got.member_count
        ),
        (7, channels, 2),
        "a week is today and the 6 days before"
    );
    assert!(channels >= 1 && got.as_of_ms > 0);
    world.finish().await;
}
