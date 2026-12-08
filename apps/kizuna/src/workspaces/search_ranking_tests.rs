//! Search ranking (follow-up of 12.2) against a real PostgreSQL and
//! SpiceDB with the in-memory index: a search with words asks the index
//! to rank the caller's own channels (in a community, those they have
//! read; in a team, those they are in) and their DM contacts higher, only
//! among the channels searched; a search with filters only asks for
//! nothing.

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use kizuna_contract_messaging::search::SearchMessages;
use kizuna_contract_readstate as readstate;
use uuid::Uuid;

use super::super::Workspaces;
use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::tests::{say, with_keys};
use crate::search::memory::Memory;

async fn search(w: &Workspaces, who: Uuid, query: &str) {
    w.search_messages(
        who,
        &SearchMessages {
            query: query.into(),
            ..SearchMessages::default()
        },
    )
    .await
    .unwrap();
}

fn id(raw: &[u8]) -> Uuid {
    Uuid::from_slice(raw).unwrap()
}

fn channel(workspace: &[u8], name: &str) -> conv::CreateChannel {
    conv::CreateChannel {
        workspace_id: workspace.to_vec(),
        name: name.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn own_channels_and_dm_contacts_rank_higher() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    // A team: the channels she joined, read or not, its default channel
    // too (everyone's, with a membership row since the 12.2 follow-up).
    let team = w.create(ada, "Studio", Kind::Team).await.unwrap();
    relay_all(&access).await;
    let plans = w
        .create_channel(ada, &channel(&team.id, "plans"))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    // A community: every public channel is visible, none needs joining.
    let club = w.create(ada, "Club", Kind::Community).await.unwrap();
    join(&w, &access, &club, &[bo, cy]).await;
    let design = w
        .create_channel(ada, &channel(&club.id, "design"))
        .await
        .unwrap()
        .value;
    let lounge = w
        .create_channel(ada, &channel(&club.id, "lounge"))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    say(&w, cy, &design.id, "welcome").await;
    w.mark_read(
        ada,
        &readstate::MarkRead {
            marks: vec![readstate::ReadMark {
                channel_id: design.id.clone(),
                seq: 1_000, // clamped to the head
            }],
        },
    )
    .await
    .unwrap();
    w.open_dm(
        ada,
        &conv::OpenDm {
            principal_ids: vec![bytes(bo)],
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;

    search(&w, ada, "hello").await;
    let (own, contacts) = index.last_boosts();
    let own: HashSet<Uuid> = own.into_iter().collect();
    assert!(own.contains(&id(&design.id)), "a channel she has read");
    assert!(own.contains(&id(&plans.id)), "a channel she is in");
    assert!(
        own.contains(&id(&team.default_channel.as_ref().unwrap().id)),
        "the team's #general"
    );
    assert!(
        !own.contains(&id(&lounge.id)),
        "one she can see but hasn't read"
    );
    assert_eq!(contacts, [bo], "the people she has DMs with");

    // Only among the channels searched.
    search(&w, ada, "hello in:#lounge").await;
    assert!(index.last_boosts().0.is_empty());
    search(&w, ada, "hello in:#design").await;
    assert_eq!(index.last_boosts().0, [id(&design.id)]);

    // Filters only: newest first, nothing ranked.
    search(&w, ada, "has:file").await;
    assert_eq!(index.last_boosts(), (Vec::new(), Vec::new()));

    // A team's channel she is in, never read.
    search(&w, ada, &format!("hello in:#{}", plans.name)).await;
    assert!(index.last_boosts().0.contains(&id(&plans.id)));
    world.finish().await;
}
