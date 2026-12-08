//! A team's default channel as a joined channel (follow-up 12.2) against a
//! real PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_conversation as conv;
use kizuna_contract_directory::{self as directory, Kind};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};
use super::backfill_default_joined;

fn id(raw: &[u8]) -> Uuid {
    Uuid::from_slice(raw).unwrap()
}

async fn names(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<String> {
    w.fetch_channels(who, ws)
        .await
        .unwrap()
        .channels
        .into_iter()
        .map(|c| c.name)
        .collect()
}

async fn rows_in(world: &World, channel: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM conversation.channel_members WHERE channel_id = $1")
        .bind(channel)
        .fetch_one(&world.pool)
        .await
        .unwrap()
}

/// Its creator and everyone who joins have #general's row (search ranks
/// it as theirs). Before, a new default channel took #general out of the
/// sidebar (and the unread counts) of everyone who hadn't joined it by
/// hand; now they stay in it and are put in the new one.
#[tokio::test]
async fn a_teams_default_channel_is_joined_and_stays_joined() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[bo]).await;
    let general = id(&made.default_channel.as_ref().unwrap().id);
    assert_eq!(rows_in(&world, general).await, 2);
    for who in [ada, bo] {
        assert!(
            w.conversation
                .member_of(who, 50)
                .await
                .unwrap()
                .contains(&general)
        );
    }

    // Another channel becomes the default.
    let plans = w
        .create_channel(
            ada,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "plans".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    assert_eq!(names(&w, bo, &made.id).await, ["general", "random"]);
    w.update_workspace(
        ada,
        &directory::UpdateWorkspace {
            workspace_id: made.id.clone(),
            default_channel_id: plans.id.clone(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(rows_in(&world, id(&plans.id)).await, 2);
    assert_eq!(
        names(&w, bo, &made.id).await,
        ["general", "random", "plans"]
    );
    let view = w
        .directory
        .membership(id(&made.id), bo)
        .await
        .unwrap()
        .unwrap();
    let mut counted: Vec<String> = w
        .unread_channels(bo, &view)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    counted.sort();
    assert_eq!(counted, ["general", "plans", "random"]);
    // #general is an ordinary channel now: Bo may leave it.
    w.leave_channel(
        bo,
        &conv::joining::LeaveChannel {
            channel_id: general.as_bytes().to_vec(),
        },
    )
    .await
    .unwrap();
    assert_eq!(names(&w, bo, &made.id).await, ["random", "plans"]);
    // Nobody leaves the default.
    assert_eq!(
        w.leave_channel(
            bo,
            &conv::joining::LeaveChannel {
                channel_id: plans.id.clone(),
            },
        )
        .await
        .map(|_| ()),
        Err(Error::Invalid(conv::joining::DEFAULT_STAYS.into()))
    );
    world.finish().await;
}

/// `kizuna migrate` gives the members of teams made before their default
/// channel's row, once (a community's default needs none).
#[tokio::test]
async fn older_teams_get_their_default_channel_rows_once() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let team = w.create(ada, "Old", Kind::Team).await.unwrap();
    let club = w.create(ada, "Club", Kind::Community).await.unwrap();
    join(&w, &access, &team, &[bo]).await;
    join(&w, &access, &club, &[bo]).await;
    let general = id(&team.default_channel.as_ref().unwrap().id);
    // As before 12.2: nobody had #general's row.
    sqlx::query("DELETE FROM conversation.channel_members WHERE channel_id = $1")
        .bind(general)
        .execute(&world.pool)
        .await
        .unwrap();

    assert_eq!(backfill_default_joined(&world.pool).await.unwrap(), 2);
    assert_eq!(rows_in(&world, general).await, 2);
    let club_general = id(&club.default_channel.as_ref().unwrap().id);
    assert_eq!(rows_in(&world, club_general).await, 0, "a community's");
    sqlx::query("DELETE FROM conversation.channel_members WHERE channel_id = $1")
        .bind(general)
        .execute(&world.pool)
        .await
        .unwrap();
    assert_eq!(
        backfill_default_joined(&world.pool).await.unwrap(),
        0,
        "once"
    );
    world.finish().await;
}
