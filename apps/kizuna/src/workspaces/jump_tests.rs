//! Jump to a message in context (slice 12.3): a search result opens in
//! its conversation with `messaging.fetch_history` around its id, the
//! message centred, however old it is and whether it is in a channel or a
//! thread. Against a real PostgreSQL and SpiceDB with the in-memory index.

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_conversation::threads::CreateThread;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, fetch_history::Anchor, search};
use kizuna_module_crypto::Owner;
use kizuna_module_messaging::Mentions;
use sqlx::Connection as _;
use uuid::Uuid;

use super::super::send::{Content, write};
use super::super::tests::{World, join, relay_all, service};
use super::super::{Indexer, Workspaces};
use super::tests::{find, index_all, say, with_keys};
use crate::search::memory::Memory;

/// Five years ago, in seconds since the epoch.
fn years_ago() -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    now - 5 * 365 * 86_400
}

/// A message sent by `author` five years ago (its id says so: UUIDv7).
async fn old_message(
    w: &Workspaces,
    (ws, channel): (Uuid, Uuid),
    author: Uuid,
    text: &str,
) -> Uuid {
    let id = Uuid::new_v7(uuid::Timestamp::from_unix(uuid::NoContext, years_ago(), 0));
    let keys = w.keys.as_ref().unwrap();
    let key = keys
        .prepare(Owner::Author {
            workspace: ws,
            principal: author,
        })
        .await
        .unwrap();
    let mut tx = w.pool.begin().await.unwrap();
    write(
        keys,
        &mut tx,
        key,
        (Some(ws), channel, id),
        author,
        Content::Body {
            body: contract::Body {
                text: text.into(),
                rich: None,
            },
            reply_to: None,
            mentions: Mentions::default(),
            attachments: Vec::new(),
            from_thread: None,
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id
}

async fn around(w: &Workspaces, who: Uuid, hit: &search::MessageHit) -> contract::History {
    let m = hit.message.as_ref().unwrap();
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: m.channel_id.clone(),
            anchor: Some(Anchor::AroundId(m.id.clone())),
            limit: 21,
        },
    )
    .await
    .unwrap()
}

fn position(page: &contract::History, id: &[u8]) -> Option<usize> {
    page.messages.iter().position(|m| m.id == id)
}

/// The 12.3 done-check: a result five years old opens at once in its
/// channel, at the start of its page (nothing before it to load); one in the middle of
/// the channel opens centred; one in a thread opens in the thread; and
/// the id is found through an index on one partition, whatever the
/// channel's age.
#[tokio::test]
async fn a_result_opens_in_context_however_old() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::default());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let indexer = Indexer::new(w.clone(), index.clone());
    let mut fed = HashSet::new();
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let (ws, channel) = (
        Uuid::from_slice(&made.id).unwrap(),
        Uuid::from_slice(&general).unwrap(),
    );

    let old = old_message(&w, (ws, channel), ada, "the aurora launch plan").await;
    let mut middle = Vec::new();
    for i in 0..60 {
        let text = if i == 30 {
            "nebula review".to_owned()
        } else {
            format!("chatter {i}")
        };
        let m = say(&w, bo, &general, &text).await;
        if i == 30 {
            middle = m.id;
        }
    }
    index_all(&world, &indexer, &mut fed).await;

    // Five years old: found, dated by its id, at the start of the channel
    // (after only the system message of Bo joining).
    let found = find(&w, bo, "aurora").await.unwrap();
    let hit = &found.hits[0];
    let m = hit.message.as_ref().unwrap();
    assert_eq!(m.id, old.as_bytes().to_vec());
    assert!(m.created_at_ms < i64::try_from(years_ago() + 86_400).unwrap() * 1_000);
    let page = around(&w, bo, hit).await;
    let at = position(&page, &m.id).unwrap();
    assert!(page.messages[..at].iter().all(|m| m.system.is_some()));
    assert!(!page.more_before && page.more_after);

    // In the middle: centred, more either side.
    let found = find(&w, bo, "nebula").await.unwrap();
    let page = around(&w, bo, &found.hits[0]).await;
    assert_eq!(position(&page, &middle), Some(10));
    assert!(page.more_before && page.more_after);

    // In a thread: listed under the channel, opened in the thread.
    let (thread, _) = w
        .create_thread(
            ada,
            &CreateThread {
                channel_id: general.clone(),
                message_id: middle.clone(),
            },
        )
        .await
        .unwrap();
    let reply = say(&w, ada, &thread.id, "the comet follow-up").await;
    index_all(&world, &indexer, &mut fed).await;
    let found = find(&w, bo, "comet").await.unwrap();
    let hit = &found.hits[0];
    assert_eq!(hit.channel_id, general);
    assert_eq!(hit.message.as_ref().unwrap().channel_id, thread.id);
    let page = around(&w, bo, hit).await;
    assert_eq!(position(&page, &reply.id), Some(0));

    // The id is looked up in one partition, through an index.
    let mut conn = sqlx::postgres::PgConnection::connect_with(&world.pool.connect_options())
        .await
        .unwrap();
    sqlx::query("SET enable_seqscan = off")
        .execute(&mut conn)
        .await
        .unwrap();
    let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN SELECT seq FROM messaging.messages WHERE channel_id = '{channel}' AND id = '{old}'"
    )))
    .fetch_all(&mut conn)
    .await
    .unwrap();
    let plan = plan.join("\n");
    assert!(plan.contains("Index"), "{plan}");
    assert_eq!(plan.matches(" on messages_p").count(), 1, "{plan}");
    world.finish().await;
}
