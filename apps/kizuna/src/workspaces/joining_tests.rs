//! Joined, left and hidden channels (slice 5.2) against a real PostgreSQL
//! and SpiceDB, as the workspace tests.

use kizuna_contract_conversation::joining::{
    self as contract, BAD_DEFAULT_CHANNELS, DEFAULT_STAYS, EVERY_CHANNEL_LISTED, LEAVE_INSTEAD,
    NO_SUCH_CHANNEL,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory::{self as directory, ChannelIds, Kind};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};
use super::backfill_joined;

/// The sidebar: (name, joined, hidden, member count), in order.
async fn sidebar(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<(String, bool, bool, u32)> {
    w.fetch_channels(who, ws)
        .await
        .unwrap()
        .channels
        .into_iter()
        .map(|c| (c.name, c.joined, c.hidden, c.member_count))
        .collect()
}

async fn names(w: &Workspaces, who: Uuid, ws: &[u8]) -> Vec<String> {
    sidebar(w, who, ws).await.into_iter().map(|c| c.0).collect()
}

async fn id_of(w: &Workspaces, ws: &[u8], name: &str) -> Vec<u8> {
    let owner = Uuid::from_slice(&w.mine_owner(ws).await).unwrap();
    w.browse_channels(
        owner,
        &contract::BrowseChannels {
            workspace_id: ws.to_vec(),
            query: name.into(),
        },
    )
    .await
    .unwrap()
    .channels
    .into_iter()
    .find(|c| c.name == name)
    .unwrap()
    .id
}

fn joining(channel: &[u8]) -> contract::JoinChannel {
    contract::JoinChannel {
        channel_id: channel.to_vec(),
    }
}

fn leaving(channel: &[u8]) -> contract::LeaveChannel {
    contract::LeaveChannel {
        channel_id: channel.to_vec(),
    }
}

fn hiding(channel: &[u8], hidden: bool) -> contract::HideChannel {
    contract::HideChannel {
        channel_id: channel.to_vec(),
        hidden,
    }
}

fn defaults(ws: &[u8], ids: &[Vec<u8>]) -> directory::UpdateWorkspace {
    directory::UpdateWorkspace {
        workspace_id: ws.to_vec(),
        default_channel_ids: Some(ChannelIds { ids: ids.to_vec() }),
        ..Default::default()
    }
}

impl Workspaces {
    /// The owner of `ws` (tests only).
    async fn mine_owner(&self, ws: &[u8]) -> Vec<u8> {
        let id = Uuid::from_slice(ws).unwrap();
        let owner: Uuid =
            sqlx::query_scalar("SELECT owner_id FROM directory.workspaces WHERE id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        owner.as_bytes().to_vec()
    }
}

/// A team: its creator is in #general and #random; newcomers land in
/// #general and the default channels (#random to start). A new channel
/// has its creator only; others find it in the browser and join it, or
/// leave it again. Nobody leaves #general; teams don't hide. Admins change
/// the default channels; leaving the workspace drops the joined channels.
#[tokio::test]
async fn a_team_lists_the_channels_each_person_joined() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    relay_all(&access).await;
    let ws = made.id.clone();
    let random = id_of(&w, &ws, "random").await;
    assert_eq!(made.default_channel_ids, std::slice::from_ref(&random));
    join(&w, &access, &made, &[bo]).await;
    assert_eq!(
        sidebar(&w, bo, &ws).await,
        [
            ("general".into(), true, false, 2),
            ("random".into(), true, false, 2)
        ]
    );

    // A new channel: its creator's, until others join.
    let design = w
        .create_channel(
            ada,
            &conv::CreateChannel {
                workspace_id: ws.clone(),
                name: "design".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    assert!(design.joined);
    assert_eq!(design.member_count, 1);
    assert!(names(&w, ada, &ws).await.contains(&"design".to_owned()));
    assert!(!names(&w, bo, &ws).await.contains(&"design".to_owned()));
    let browsed = w
        .browse_channels(
            bo,
            &contract::BrowseChannels {
                workspace_id: ws.clone(),
                query: String::new(),
            },
        )
        .await
        .unwrap();
    let seen: Vec<(String, bool)> = browsed
        .channels
        .into_iter()
        .map(|c| (c.name, c.joined))
        .collect();
    assert_eq!(
        seen,
        [
            ("design".into(), false),
            ("general".into(), true),
            ("random".into(), true)
        ]
    );

    // Bo joins, once; then leaves, once.
    let joined = w.join_channel(bo, &joining(&design.id)).await.unwrap();
    assert!(joined.changed && joined.channel.joined);
    assert_eq!(joined.channel.member_count, 2);
    assert!(
        !w.join_channel(bo, &joining(&design.id))
            .await
            .unwrap()
            .changed
    );
    assert!(names(&w, bo, &ws).await.contains(&"design".to_owned()));
    let left = w.leave_channel(bo, &leaving(&design.id)).await.unwrap();
    assert!(left.changed && !left.channel.joined);
    assert_eq!(left.channel.member_count, 1);
    assert!(
        !w.leave_channel(bo, &leaving(&design.id))
            .await
            .unwrap()
            .changed
    );

    // #general stays; a team leaves rather than hides.
    let general = id_of(&w, &ws, "general").await;
    assert_eq!(
        w.leave_channel(bo, &leaving(&general)).await,
        Err(Error::Invalid(DEFAULT_STAYS.into()))
    );
    assert_eq!(
        w.hide_channel(bo, &hiding(&random, true)).await,
        Err(Error::Invalid(LEAVE_INSTEAD.into()))
    );
    // Someone outside can't tell a channel exists.
    assert_eq!(
        w.join_channel(cy, &joining(&design.id)).await,
        Err(Error::NotFound(NO_SUCH_CHANNEL.into()))
    );

    // Unread counts follow the sidebar.
    let view = w
        .directory
        .membership(made_id(&ws), bo)
        .await
        .unwrap()
        .unwrap();
    let counted: Vec<String> = w
        .unread_channels(bo, &view)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(counted, ["general", "random"]);

    // New default channels: Cy lands in #general and #design.
    assert_eq!(
        w.update_workspace(ada, &defaults(&ws, &[Uuid::now_v7().as_bytes().to_vec()]))
            .await,
        Err(Error::Invalid(BAD_DEFAULT_CHANNELS.into()))
    );
    let updated = w
        .update_workspace(ada, &defaults(&ws, std::slice::from_ref(&design.id)))
        .await
        .unwrap();
    assert_eq!(
        updated.workspace.default_channel_ids,
        std::slice::from_ref(&design.id)
    );
    join(&w, &access, &made, &[cy]).await;
    assert_eq!(names(&w, cy, &ws).await, ["general", "design"]);

    // Leaving the workspace drops Cy's joined channels.
    w.leave(
        cy,
        &directory::LeaveWorkspace {
            workspace_id: ws.clone(),
        },
    )
    .await
    .unwrap();
    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM conversation.channel_members WHERE principal_id = $1",
    )
    .bind(cy)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(kept, 0);
    world.finish().await;
}

fn made_id(ws: &[u8]) -> Uuid {
    Uuid::from_slice(ws).unwrap()
}

/// A community lists every channel each person can see; they hide some
/// (not #general) and show them again. Joining and leaving don't apply;
/// hidden channels don't count as unread.
#[tokio::test]
async fn a_community_lists_every_channel_and_hides_some() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Club", Kind::Community).await.unwrap();
    let ws = made.id.clone();
    join(&w, &access, &made, &[bo]).await;
    relay_all(&access).await;
    assert_eq!(
        names(&w, bo, &ws).await,
        ["rules", "announcements", "general"]
    );
    let news = id_of(&w, &ws, "announcements").await;

    let hidden = w.hide_channel(bo, &hiding(&news, true)).await.unwrap();
    assert!(hidden.changed && hidden.channel.hidden);
    assert!(
        !w.hide_channel(bo, &hiding(&news, true))
            .await
            .unwrap()
            .changed
    );
    let listed = sidebar(&w, bo, &ws).await;
    assert_eq!(listed[1], ("announcements".into(), false, true, 2));
    let view = w
        .directory
        .membership(made_id(&ws), bo)
        .await
        .unwrap()
        .unwrap();
    let counted: Vec<String> = w
        .unread_channels(bo, &view)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(counted, ["rules", "general"]);
    assert!(!sidebar(&w, ada, &ws).await[1].2, "Ada's is her own");

    let general = id_of(&w, &ws, "general").await;
    assert_eq!(
        w.hide_channel(bo, &hiding(&general, true)).await,
        Err(Error::Invalid(DEFAULT_STAYS.into()))
    );
    assert_eq!(
        w.join_channel(bo, &joining(&news)).await,
        Err(Error::Invalid(EVERY_CHANNEL_LISTED.into()))
    );
    let shown = w.hide_channel(bo, &hiding(&news, false)).await.unwrap();
    assert!(shown.changed && !shown.channel.hidden);
    world.finish().await;
}

/// Teams made before joined channels were kept: their members join every
/// public channel, once (what they leave later isn't put back); teams made
/// since aren't touched.
#[tokio::test]
async fn older_teams_keep_their_sidebars() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let old = w.create(ada, "Old", Kind::Team).await.unwrap();
    join(&w, &access, &old, &[bo]).await;
    // As before 5.2: nobody joined anything.
    sqlx::query("DELETE FROM conversation.channel_members")
        .execute(&world.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE conversation.joining_began SET at = now()")
        .execute(&world.pool)
        .await
        .unwrap();
    let new = w.create(ada, "New", Kind::Team).await.unwrap();
    join(&w, &access, &new, &[bo]).await;

    // #general and #random for two people.
    assert_eq!(backfill_joined(&world.pool).await.unwrap(), 4);
    assert_eq!(names(&w, bo, &old.id).await, ["general", "random"]);
    let random = id_of(&w, &old.id, "random").await;
    w.leave_channel(bo, &leaving(&random)).await.unwrap();
    assert_eq!(backfill_joined(&world.pool).await.unwrap(), 0, "once");
    assert_eq!(names(&w, bo, &old.id).await, ["general"]);
    world.finish().await;
}
