//! Message search in DMs and group DMs (follow-up 12.2) against a real
//! PostgreSQL and SpiceDB with the in-memory index: their messages are
//! found by those in them, never by anyone else; `from:` and `in:@name`
//! narrow to them.

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use uuid::Uuid;

use super::super::Workspaces;
use super::super::indexing::Indexer;
use super::super::members::members_tests::person;
use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::tests::{find, index_all, say, with_keys};
use crate::search::memory::Memory;

async fn texts(w: &Workspaces, who: Uuid, query: &str) -> Vec<String> {
    let mut out: Vec<String> = find(w, who, query)
        .await
        .unwrap()
        .hits
        .into_iter()
        .map(|h| h.message.unwrap().body.unwrap().text)
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn search_finds_dms_and_group_dms_for_those_in_them() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let indexer = Indexer::new(w.clone(), index.clone());
    let mut fed = HashSet::new();
    let ada = person(&w, &world, "ada", "Ada", Some("adalove")).await;
    let bo = person(&w, &world, "bo", "Bo", Some("bobross")).await;
    let cy = person(&w, &world, "cy", "Cy", Some("cyrusx")).await;
    let dee = person(&w, &world, "dee", "Dee", Some("deedee")).await;
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[bo, cy, dee]).await;
    let open = |with: Vec<Uuid>| conv::OpenDm {
        principal_ids: with.into_iter().map(bytes).collect(),
    };
    let dm = w.open_dm(ada, &open(vec![bo])).await.unwrap();
    let group = w.open_dm(ada, &open(vec![bo, cy])).await.unwrap();
    relay_all(&access).await;
    say(&w, ada, &dm.channel_id, "walrus in the dm").await;
    say(&w, bo, &dm.channel_id, "walrus reply from bo").await;
    say(&w, cy, &group.channel_id, "walrus in the group").await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    say(&w, dee, &general, "walrus in general").await;
    index_all(&world, &indexer, &mut fed).await;

    // Those in them find them; a DM hit says which DM.
    assert_eq!(
        texts(&w, ada, "walrus").await,
        [
            "walrus in general",
            "walrus in the dm",
            "walrus in the group",
            "walrus reply from bo"
        ]
    );
    let hit = find(&w, bo, "walrus reply").await.unwrap();
    assert_eq!(hit.hits[0].channel_id, dm.channel_id);
    assert_eq!(
        texts(&w, cy, "walrus").await,
        ["walrus in general", "walrus in the group"]
    );
    // Not in them: never.
    assert_eq!(texts(&w, dee, "walrus").await, ["walrus in general"]);

    // `from:` in DMs.
    assert_eq!(
        texts(&w, ada, "walrus from:@bobross").await,
        ["walrus reply from bo"]
    );
    assert_eq!(
        texts(&w, ada, "walrus from:@cyrusx").await,
        ["walrus in the group"]
    );
    // `in:@name`: the DM with that person.
    assert_eq!(
        texts(&w, ada, "walrus in:@bobross").await,
        ["walrus in the dm", "walrus reply from bo"]
    );
    assert_eq!(
        texts(&w, bo, "walrus in:@adalove").await,
        ["walrus in the dm", "walrus reply from bo"]
    );
    assert!(
        texts(&w, ada, "walrus in:@cyrusx").await.is_empty(),
        "no DM"
    );
    assert!(texts(&w, dee, "walrus in:@bobross").await.is_empty());

    // Leaving the group: its messages are gone from their search.
    w.leave_group_dm(
        cy,
        &conv::group_dms::LeaveGroupDm {
            channel_id: group.channel_id.clone(),
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    assert_eq!(texts(&w, cy, "walrus").await, ["walrus in general"]);
    world.finish().await;
}
