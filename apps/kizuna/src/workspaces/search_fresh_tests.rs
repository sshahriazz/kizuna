//! A new channel in search at once (follow-up 12.2) against a real
//! PostgreSQL and SpiceDB with the in-memory index: the per-person list of
//! viewable channels (kept 30 s) is read again after the person makes a
//! channel, is given one, or joins a workspace. No Watch runs here, so
//! nothing else drops the list: without that, each search below would
//! miss the new channel.

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_access::{AccessLevel, SetChannelAccess};
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use uuid::Uuid;

use super::super::indexing::Indexer;
use super::super::tests::{World, join, relay_all, service};
use super::tests::{find, index_all, say, with_keys};
use crate::search::memory::Memory;

fn new_channel(ws: &[u8], name: &str, private: bool) -> conv::CreateChannel {
    conv::CreateChannel {
        workspace_id: ws.to_vec(),
        name: name.into(),
        private,
        ..Default::default()
    }
}

#[tokio::test]
async fn a_new_channel_is_searched_at_once() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let indexer = Indexer::new(w.clone(), index.clone());
    let mut fed = HashSet::new();
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[bo]).await;
    let hits = |who| {
        let w = w.clone();
        async move { find(&w, who, "otter").await.unwrap().hits.len() }
    };
    // Their lists are read (and kept) before anything below.
    for who in [ada, bo, cy] {
        assert_eq!(hits(who).await, 0);
    }

    // Ada makes a channel and says something there.
    let plans = w
        .create_channel(ada, &new_channel(&made.id, "plans", false))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    say(&w, ada, &plans.id, "otter plans").await;
    index_all(&world, &indexer, &mut fed).await;
    assert_eq!(hits(ada).await, 1, "the maker finds it at once");

    // A private one Bo is given.
    let secret = w
        .create_channel(ada, &new_channel(&made.id, "secret", true))
        .await
        .unwrap()
        .value;
    relay_all(&access).await;
    say(&w, ada, &secret.id, "otter secret").await;
    index_all(&world, &indexer, &mut fed).await;
    w.set_channel_access(
        ada,
        &SetChannelAccess {
            channel_id: secret.id.clone(),
            principal_id: bo.as_bytes().to_vec(),
            level: AccessLevel::Post.into(),
            ..SetChannelAccess::default()
        },
    )
    .await
    .unwrap();
    relay_all(&access).await;
    // Read again: #plans (public, which Watch would have dropped his list
    // for) and #secret.
    assert_eq!(hits(bo).await, 2, "given it: found at once");

    // Cy joins the workspace: its channels at once.
    join(&w, &access, &made, &[cy]).await;
    assert_eq!(hits(cy).await, 1, "#plans");
    world.finish().await;
}
