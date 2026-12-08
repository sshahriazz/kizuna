//! The search backfills (follow-up of 12.2) against a real PostgreSQL and
//! SpiceDB with the in-memory index: the reindex indexes what came before
//! the indexer (as it is now, never over a newer change, resuming where it
//! stopped), the catch-up what the event log says changed; stale steps do
//! nothing.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging as contract;
use kizuna_module_infra::Backfills;
use kizuna_module_jobs::Kind;
use uuid::Uuid;

use super::super::search_backfill::{
    CATCH_UP, REINDEX, SEARCH_CATCH_UP, SEARCH_REINDEX, Stepped, begin_catch_up, begin_reindex,
};
use super::super::tests::{World, relay_all, service};
use super::super::{Indexer, Workspaces};
use super::tests::{find, index_all, say, with_keys};
use crate::search::memory::Memory;
use crate::search::{Change, Doc, MessageIndex as _};

/// The arguments of the newest waiting job of `kind`.
async fn next_args(world: &World, kind: &str) -> Option<String> {
    sqlx::query_scalar(
        "SELECT args::text FROM jobs.jobs WHERE kind = $1 AND state = 'available'
         ORDER BY id DESC LIMIT 1",
    )
    .bind(kind)
    .fetch_optional(&world.pool)
    .await
    .unwrap()
}

/// Runs `kind`'s steps as its jobs would, until the pass finishes.
async fn run_all(world: &World, w: &Workspaces, kind: Kind) {
    for _ in 0..20 {
        let args = next_args(world, kind.name).await.unwrap();
        // Done with this job (as the worker would mark it).
        sqlx::query(
            "UPDATE jobs.jobs SET state = 'completed', finished_at = now() WHERE kind = $1",
        )
        .bind(kind.name)
        .execute(&world.pool)
        .await
        .unwrap();
        if w.backfill_step(kind, &args).await.unwrap() == Stepped::Finished {
            // A step run again (a retry) finds it done.
            assert_eq!(w.backfill_step(kind, &args).await.unwrap(), Stepped::Stale);
            return;
        }
    }
    panic!("{} didn't finish", kind.name);
}

fn id(m: &contract::ChatMessage) -> Uuid {
    Uuid::from_slice(&m.id).unwrap()
}

async fn edit(w: &Workspaces, who: Uuid, channel: &[u8], m: &contract::ChatMessage, text: &str) {
    w.edit_message(
        who,
        &contract::EditMessage {
            channel_id: channel.to_vec(),
            message_id: m.id.clone(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
        },
    )
    .await
    .unwrap();
}

/// Messages sent before the indexer ran are indexed by the reindex as
/// they are now (edited words, deleted ones left out, system messages
/// never); a document with a newer version stays; a later change
/// overwrites the reindex's; a reindex stopped part way resumes after
/// what it saved; one at a time.
#[tokio::test]
async fn a_reindex_indexes_what_came_before_the_indexer() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    relay_all(&access).await;
    let first = say(&w, ada, &general, "the first draft").await;
    let second = say(&w, ada, &general, "a typo in teh plan").await;
    let third = say(&w, ada, &general, "the third one").await;
    edit(&w, ada, &general, &second, "the quarterly plan").await;
    w.delete_message(
        ada,
        &contract::DeleteMessage {
            channel_id: general.clone(),
            message_id: third.id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(index.len(), 0, "no indexer ran");
    // A newer change to the first is in the index already.
    let newer = Doc {
        version: i64::MAX / 2,
        body: "newer words".into(),
        ..super::super::indexing::doc_of(
            &first,
            (Uuid::from_slice(&general).unwrap(), None, None),
            1,
        )
        .unwrap()
    };
    index
        .write_all(&[Change::Put(newer.clone())])
        .await
        .unwrap();

    let pass = begin_reindex(&world.pool, 1_000, false).await.unwrap();
    assert!(pass.is_some());
    assert_eq!(
        begin_reindex(&world.pool, 1_000, false).await.unwrap(),
        None,
        "one at a time"
    );
    run_all(&world, &w, SEARCH_REINDEX).await;
    assert_eq!(index.len(), 2);
    assert_eq!(index.doc(id(&first)), Some(newer), "a newer change stays");
    assert_eq!(index.doc(id(&second)).unwrap().body, "the quarterly plan");
    assert!(index.doc(id(&third)).is_none(), "deleted");
    assert_eq!(find(&w, ada, "quarterly").await.unwrap().hits.len(), 1);
    let done = Backfills::new(world.pool.clone())
        .get(REINDEX)
        .await
        .unwrap()
        .unwrap();
    assert!(done.finished_at_ms.is_some());
    assert_eq!(done.done, 3);

    // A later change overwrites what the reindex wrote.
    edit(&w, ada, &general, &second, "the yearly plan").await;
    let indexer = Indexer::new(w.clone(), index.clone());
    index_all(&world, &indexer, &mut std::collections::HashSet::new()).await;
    assert_eq!(index.doc(id(&second)).unwrap().body, "the yearly plan");

    // Started again, then stopped after its first message: the next step
    // carries on after it.
    let fresh = Arc::new(Memory::default());
    let w = w.with_search(Some(fresh.clone()));
    let pass = begin_reindex(&world.pool, 1_000, false)
        .await
        .unwrap()
        .unwrap();
    let state = serde_json::json!({
        "rate": 1000, "channel": Uuid::from_slice(&general).unwrap().to_string(), "seq": first.seq
    });
    assert!(
        Backfills::new(world.pool.clone())
            .save(REINDEX, (pass, 0), &state.to_string(), 1)
            .await
            .unwrap()
    );
    run_all(&world, &w, SEARCH_REINDEX).await;
    assert!(fresh.doc(id(&first)).is_none(), "done before it stopped");
    assert!(fresh.doc(id(&second)).is_some());
    world.finish().await;
}

/// The catch-up indexes the messages the event log says changed in its
/// range (as they are now), and nothing before it.
#[tokio::test]
async fn a_catch_up_indexes_what_the_event_log_says_changed() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    relay_all(&access).await;
    let before = say(&w, ada, &general, "before the range").await;
    let since = crate::search::watch::now_ms() + 5;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let sent = say(&w, ada, &general, "sent in the range").await;
    edit(&w, ada, &general, &before, "edited in the range").await;
    let gone = say(&w, ada, &general, "deleted in the range").await;
    w.delete_message(
        ada,
        &contract::DeleteMessage {
            channel_id: general.clone(),
            message_id: gone.id.clone(),
        },
    )
    .await
    .unwrap();
    // A range spanning windows of the log (two days back).
    let now = crate::search::watch::now_ms();
    assert!(
        begin_catch_up(&world.pool, (since, now + 1_000))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        begin_catch_up(&world.pool, (since, now))
            .await
            .unwrap()
            .is_none()
    );
    run_all(&world, &w, SEARCH_CATCH_UP).await;
    assert_eq!(index.doc(id(&sent)).unwrap().body, "sent in the range");
    assert_eq!(index.doc(id(&before)).unwrap().body, "edited in the range");
    assert!(index.doc(id(&gone)).is_none());
    assert_eq!(index.len(), 2);

    let wide = Arc::new(Memory::default());
    let w = w.with_search(Some(wide.clone()));
    let two_days = 2 * 86_400_000;
    begin_catch_up(&world.pool, (now - two_days, now + 1_000))
        .await
        .unwrap()
        .unwrap();
    run_all(&world, &w, SEARCH_CATCH_UP).await;
    assert_eq!(wide.len(), 2);
    let row = Backfills::new(world.pool.clone())
        .get(CATCH_UP)
        .await
        .unwrap()
        .unwrap();
    assert!(row.finished_at_ms.is_some());
    world.finish().await;
}
