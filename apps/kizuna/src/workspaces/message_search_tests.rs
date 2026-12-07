//! Message search (slice 12.2) against a real PostgreSQL and SpiceDB, as
//! the workspace tests, with the in-memory index (no OpenSearch here):
//! sends, edits, deletes and pins write events in their transaction; the
//! indexer turns them into documents; search finds them with typos and
//! filters, and never returns a message the caller can't read, even from
//! an index that ignores the channel filter (the 12.2 property test).

use std::collections::HashSet;
use std::sync::Arc;

use bytes::Bytes;
use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, pins as p, search};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::indexing::{Indexer, doc_of};
use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};
use crate::events::{Delivered, Handler as _};
use crate::search::memory::Memory;

pub(super) fn with_keys(world: &World, w: Workspaces, index: Arc<Memory>) -> Workspaces {
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    w.with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )))
    .with_search(Some(index))
}

/// Feeds every outbox event not fed yet to the indexer (read straight
/// from the table: no relay or NATS here).
pub(super) async fn index_all(world: &World, indexer: &Indexer, fed: &mut HashSet<Uuid>) {
    let rows: Vec<(Uuid, String, Vec<u8>)> =
        sqlx::query_as("SELECT id, subject, payload FROM infra.outbox ORDER BY created_at, id")
            .fetch_all(&world.pool)
            .await
            .unwrap();
    for (id, subject, payload) in rows {
        if fed.insert(id) {
            let event = Delivered {
                subject,
                payload: Bytes::from(payload),
            };
            indexer.handle(&event).await.unwrap();
        }
    }
}

pub(super) async fn say(
    w: &Workspaces,
    who: Uuid,
    channel: &[u8],
    text: &str,
) -> contract::ChatMessage {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
            ..contract::SendMessage::default()
        },
    )
    .await
    .unwrap()
    .message
}

pub(super) async fn find(
    w: &Workspaces,
    who: Uuid,
    query: &str,
) -> Result<search::MessageMatches, Error> {
    w.search_messages(
        who,
        &search::SearchMessages {
            query: query.into(),
            ..search::SearchMessages::default()
        },
    )
    .await
}

fn texts(found: &search::MessageMatches) -> Vec<String> {
    found
        .hits
        .iter()
        .map(|h| {
            h.message
                .as_ref()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .text
                .clone()
        })
        .collect()
}

async fn channel(w: &Workspaces, by: Uuid, ws: &[u8], name: &str, private: bool) -> Vec<u8> {
    w.create_channel(
        by,
        &conv::CreateChannel {
            workspace_id: ws.to_vec(),
            name: name.into(),
            private,
            ..conv::CreateChannel::default()
        },
    )
    .await
    .unwrap()
    .value
    .id
}

/// Sends, edits, pins and deletes reach the index through their events;
/// search finds words with a typo and by phrase, filters by `from:`,
/// `in:`, `has:` and dates, pages, and highlights the snippet; a private
/// channel's messages never reach someone outside it, even through an
/// index that ignores the channel filter.
#[tokio::test]
async fn search_finds_what_the_caller_can_read() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let index = Arc::new(Memory::leaky());
    let w = with_keys(&world, service(&world, &access), index.clone());
    let indexer = Indexer::new(w.clone(), index.clone());
    let mut fed = HashSet::new();
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let secret = channel(&w, ada, &made.id, "secret", true).await;
    relay_all(&access).await;

    let first = say(&w, bo, &general, "The deploy is on Friday").await;
    say(
        &w,
        ada,
        &general,
        "Release notes are ready, see https://x.io",
    )
    .await;
    say(&w, ada, &secret, "deploy the secret thing").await;
    index_all(&world, &indexer, &mut fed).await;
    assert_eq!(index.len(), 3);

    // A typo, the first letter right; a private channel never leaks.
    let found = find(&w, bo, "delpoy").await.unwrap();
    assert_eq!(texts(&found), ["The deploy is on Friday"]);
    let hit = &found.hits[0];
    assert_eq!(hit.channel_id, general);
    let marked: String = hit
        .snippet
        .chars()
        .skip(hit.highlights[0].start as usize)
        .take((hit.highlights[0].end - hit.highlights[0].start) as usize)
        .collect();
    assert_eq!(marked, "deploy");
    assert_eq!(find(&w, ada, "deploy").await.unwrap().hits.len(), 2);

    // Phrases and filters.
    assert_eq!(
        texts(&find(&w, bo, "\"release notes\"").await.unwrap()).len(),
        1
    );
    assert!(
        find(&w, bo, "\"notes release\"")
            .await
            .unwrap()
            .hits
            .is_empty()
    );
    assert_eq!(find(&w, bo, "from:me").await.unwrap().hits.len(), 1);
    assert_eq!(find(&w, bo, "has:link").await.unwrap().hits.len(), 1);
    assert_eq!(
        find(&w, ada, "deploy in:#secret").await.unwrap().hits.len(),
        1
    );
    assert!(
        find(&w, bo, "deploy in:#secret")
            .await
            .unwrap()
            .hits
            .is_empty()
    );
    assert!(
        find(&w, bo, "deploy before:2000-01-01")
            .await
            .unwrap()
            .hits
            .is_empty()
    );
    assert!(matches!(
        find(&w, bo, "has:gif").await,
        Err(Error::Invalid(_))
    ));

    // Pages.
    let page = w
        .search_messages(
            ada,
            &search::SearchMessages {
                query: "deploy".into(),
                limit: 1,
                ..search::SearchMessages::default()
            },
        )
        .await
        .unwrap();
    assert_eq!((page.hits.len(), page.next_cursor.as_str()), (1, "1"));

    // A pin, an edit and a delete reach the index too.
    w.pin_message(
        ada,
        &p::PinMessage {
            channel_id: general.clone(),
            message_id: first.id.clone(),
        },
    )
    .await
    .unwrap();
    index_all(&world, &indexer, &mut fed).await;
    assert_eq!(
        texts(&find(&w, bo, "has:pin").await.unwrap()),
        ["The deploy is on Friday"]
    );
    w.edit_message(
        bo,
        &contract::EditMessage {
            channel_id: general.clone(),
            message_id: first.id.clone(),
            body: Some(contract::Body {
                text: "The launch is on Friday".into(),
                rich: None,
            }),
        },
    )
    .await
    .unwrap();
    index_all(&world, &indexer, &mut fed).await;
    assert!(find(&w, bo, "deploy").await.unwrap().hits.is_empty());
    assert_eq!(find(&w, bo, "launch").await.unwrap().hits.len(), 1);
    w.delete_message(
        bo,
        &contract::DeleteMessage {
            channel_id: general.clone(),
            message_id: first.id.clone(),
        },
    )
    .await
    .unwrap();
    index_all(&world, &indexer, &mut fed).await;
    assert!(find(&w, bo, "launch").await.unwrap().hits.is_empty());
    assert!(index.doc(Uuid::from_slice(&first.id).unwrap()).is_none());
    // An event read again does no harm.
    fed.clear();
    index_all(&world, &indexer, &mut fed).await;
    assert!(index.doc(Uuid::from_slice(&first.id).unwrap()).is_none());
    assert_eq!(index.len(), 2);

    // Gone from the workspace: nothing, at once, though the channels they
    // could view are still cached (each result is checked again).
    assert_eq!(find(&w, bo, "release").await.unwrap().hits.len(), 1);
    w.leave(
        bo,
        &directory::LeaveWorkspace {
            workspace_id: made.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(find(&w, bo, "release").await.unwrap().hits.is_empty());
    world.finish().await;
}

/// Search with no index set up says so.
#[tokio::test]
async fn search_without_an_index_is_down() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    assert!(matches!(
        find(&w, Uuid::now_v7(), "x").await,
        Err(Error::Down(search::SEARCH_DOWN, _))
    ));
    world.finish().await;
}

/// The 12.2 done-check: seeded random workspaces (public and private
/// channels made by different members, people joining) with a word in
/// every message; searched by everyone through an index that ignores the
/// channel filter, no result is ever in a channel the searcher can't
/// view (the decision cache's answer); through one that keeps it, every
/// message they can view is found.
#[tokio::test]
async fn search_never_returns_a_channel_the_caller_cannot_view() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    for seed in 1..=3_u64 {
        let mut rng = fastrand::Rng::with_seed(seed);
        for leaky in [true, false] {
            let index = Arc::new(if leaky {
                Memory::leaky()
            } else {
                Memory::default()
            });
            let w = with_keys(&world, service(&world, &access), index.clone());
            let indexer = Indexer::new(w.clone(), index.clone());
            let mut fed = HashSet::new();
            let people: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
            let made = w
                .create(people[0], "Prop", directory::Kind::Team)
                .await
                .unwrap();
            join(&w, &access, &made, &people[1..3]).await;
            let mut channels = vec![made.default_channel.as_ref().unwrap().id.clone()];
            for i in 0..4 {
                let by = people[rng.usize(0..3)];
                let private = rng.bool();
                channels.push(channel(&w, by, &made.id, &format!("c{seed}-{i}"), private).await);
            }
            relay_all(&access).await;
            let mut sent: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
            for c in &channels {
                for by in &people[..3] {
                    if w.may_in(
                        *by,
                        Uuid::from_slice(c).unwrap(),
                        kizuna_contract_authz::ChannelPermission::Post,
                    )
                    .await
                    .unwrap()
                    .is_some()
                        && rng.bool()
                    {
                        let m = say(&w, *by, c, &format!("zebra {}", rng.u32(..))).await;
                        sent.push((c.clone(), m.id));
                    }
                }
            }
            index_all(&world, &indexer, &mut fed).await;
            for who in &people {
                let found = find(&w, *who, "zebra").await.unwrap();
                let mut got = HashSet::new();
                for hit in &found.hits {
                    let ch = Uuid::from_slice(&hit.channel_id).unwrap();
                    let can = w
                        .may_in(*who, ch, kizuna_contract_authz::ChannelPermission::View)
                        .await
                        .unwrap()
                        .is_some();
                    assert!(can, "seed {seed}: a result in a channel they can't view");
                    got.insert(hit.message.as_ref().unwrap().id.clone());
                }
                if !leaky {
                    let mut want = HashSet::new();
                    for (c, m) in &sent {
                        let ch = Uuid::from_slice(c).unwrap();
                        if w.may_in(*who, ch, kizuna_contract_authz::ChannelPermission::View)
                            .await
                            .unwrap()
                            .is_some()
                        {
                            want.insert(m.clone());
                        }
                    }
                    assert_eq!(got, want, "seed {seed}: everything they can view");
                }
            }
        }
    }
    world.finish().await;
}

#[test]
fn a_thread_message_is_indexed_under_its_channel() {
    let (channel, thread, id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let m = contract::ChatMessage {
        id: bytes(id),
        channel_id: bytes(thread),
        author_id: bytes(Uuid::nil()),
        body: Some(contract::Body {
            text: "see http://a.io".into(),
            rich: None,
        }),
        attachments: vec![contract::Attachment {
            content_type: "image/png".into(),
            ..contract::Attachment::default()
        }],
        pinned: true,
        ..contract::ChatMessage::default()
    };
    let doc = doc_of(&m, (channel, Some(thread), None), 7).unwrap();
    assert_eq!(
        (doc.channel, doc.thread, doc.version),
        (channel, Some(thread), 7)
    );
    assert_eq!(
        doc.has,
        [
            search::Has::File,
            search::Has::Image,
            search::Has::Link,
            search::Has::Pin
        ]
    );
}
