//! The quick switcher's channels (slice 12.1) against a real PostgreSQL
//! and SpiceDB, as the workspace tests.

use kizuna_contract_conversation::search::{ChannelMatches, SEARCH_TOO_LONG, SearchChannels};
use kizuna_contract_conversation::{self as conv, NOT_A_MEMBER};
use kizuna_contract_directory as directory;
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

fn names(found: &ChannelMatches) -> Vec<&str> {
    found.channels.iter().map(|c| c.name.as_str()).collect()
}

async fn find(
    w: &Workspaces,
    who: Uuid,
    query: &str,
    workspace: Option<Uuid>,
    limit: u32,
) -> Result<ChannelMatches, Error> {
    w.search_channels(
        who,
        &SearchChannels {
            query: query.into(),
            workspace_id: workspace.map(bytes).unwrap_or_default(),
            limit,
        },
    )
    .await
}

async fn channel(w: &Workspaces, by: Uuid, ws: &[u8], name: &str, topic: &str, private: bool) {
    w.create_channel(
        by,
        &conv::CreateChannel {
            workspace_id: ws.to_vec(),
            name: name.into(),
            topic: topic.into(),
            private,
            ..conv::CreateChannel::default()
        },
    )
    .await
    .unwrap();
}

/// Names match by prefix, word, topic, anywhere and letters in order,
/// across the caller's workspaces or in one; only channels the caller can
/// see come back, as their channel list carries them.
#[tokio::test]
async fn the_switcher_finds_channels_the_caller_can_see() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let [ada, bo, stranger] = [(); 3].map(|()| Uuid::now_v7());
    let studio = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let lab = w.create(ada, "Lab", directory::Kind::Team).await.unwrap();
    relay_all(&access).await;
    for (name, topic, private) in [
        ("dev-ops", "Deploys and pagers", false),
        ("devrel", "", false),
        ("design", "", false),
        ("secret-dev", "", true),
    ] {
        channel(&w, ada, &studio.id, name, topic, private).await;
    }
    channel(&w, ada, &lab.id, "dev-lab", "", false).await;
    join(&w, &access, &studio, &[bo]).await;
    join(&w, &access, &lab, &[bo]).await;
    relay_all(&access).await;

    // Prefix first, shorter names first; never a private channel Bo can't
    // see; every workspace of Bo's.
    let all = find(&w, bo, "#Dev", None, 0).await.unwrap();
    assert_eq!(names(&all), ["devrel", "dev-lab", "dev-ops"]);
    let ops = all.channels.iter().find(|c| c.name == "dev-ops").unwrap();
    assert!(
        !ops.joined && !ops.is_private,
        "a team's channel not joined"
    );
    // Ada sees it, by a word of its name.
    let ada_sees = find(&w, ada, "dev", None, 0).await.unwrap();
    assert_eq!(names(&ada_sees).last(), Some(&"secret-dev"));
    assert!(ada_sees.channels.last().unwrap().is_private);

    // A word, the topic, letters in order; one workspace; the limit.
    let studio_id = Uuid::from_slice(&studio.id).unwrap();
    assert_eq!(
        names(&find(&w, bo, "ops", Some(studio_id), 0).await.unwrap()),
        ["dev-ops"]
    );
    assert_eq!(
        names(&find(&w, bo, "pager", None, 0).await.unwrap()),
        ["dev-ops"]
    );
    assert_eq!(
        names(&find(&w, bo, "dvops", None, 0).await.unwrap()),
        ["dev-ops"]
    );
    assert_eq!(
        names(&find(&w, bo, "dev", Some(studio_id), 1).await.unwrap()),
        ["devrel"]
    );
    assert!(
        find(&w, bo, "  ", None, 0)
            .await
            .unwrap()
            .channels
            .is_empty()
    );
    assert!(
        find(&w, bo, "%", None, 0)
            .await
            .unwrap()
            .channels
            .is_empty()
    );

    // Refusals.
    assert_eq!(
        find(&w, stranger, "dev", Some(studio_id), 0).await,
        Err(Error::Forbidden(NOT_A_MEMBER))
    );
    assert!(
        find(&w, stranger, "dev", None, 0)
            .await
            .unwrap()
            .channels
            .is_empty()
    );
    assert_eq!(
        find(&w, bo, &"d".repeat(65), None, 0).await,
        Err(Error::Invalid(SEARCH_TOO_LONG.into()))
    );
    world.finish().await;
}
