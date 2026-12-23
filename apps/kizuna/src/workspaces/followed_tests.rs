//! The threads inbox (slice 9.4) against a real PostgreSQL and SpiceDB,
//! as the workspace tests, with an in-memory KEK standing in for OpenBao
//! Transit.

use std::sync::Arc;

use kizuna_contract_conversation::threads::{
    CreateThread, FetchFollowedThreads, FollowedThreads, SetThreadFollowing,
};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_contract_readstate as readstate;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, MALFORMED, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: Uuid, text: &str) -> messaging::ChatMessage {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: bytes(channel),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            ..messaging::SendMessage::default()
        },
    )
    .await
    .unwrap()
    .message
}

async fn thread(w: &Workspaces, who: Uuid, channel: Uuid, root: &messaging::ChatMessage) -> Uuid {
    let (t, _) = w
        .create_thread(
            who,
            &CreateThread {
                channel_id: bytes(channel),
                message_id: root.id.clone(),
            },
        )
        .await
        .unwrap();
    Uuid::from_slice(&t.id).unwrap()
}

async fn inbox(w: &Workspaces, who: Uuid, asked: FetchFollowedThreads) -> FollowedThreads {
    w.fetch_followed_threads(who, &asked).await.unwrap()
}

async fn all(w: &Workspaces, who: Uuid) -> FollowedThreads {
    inbox(w, who, FetchFollowedThreads::default()).await
}

fn ids(page: &FollowedThreads) -> Vec<Uuid> {
    page.threads
        .iter()
        .map(|t| Uuid::from_slice(&t.thread.as_ref().unwrap().id).unwrap())
        .collect()
}

async fn follow(w: &Workspaces, who: Uuid, thread: Uuid, on: bool) {
    w.set_thread_following(
        who,
        &SetThreadFollowing {
            thread_id: bytes(thread),
            following: on,
        },
    )
    .await
    .unwrap();
}

/// The threads you started or replied in, newest activity first, a page
/// at a time; unread until read; unfollowed ones leave the list; their
/// read states come with the others'.
#[tokio::test]
async fn the_inbox_lists_followed_threads_with_unread() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let [ada, bo, cy] = [(); 3].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;

    // Bo starts a thread under Ada's message: both follow it, nothing
    // is unread yet.
    let first = say(&w, ada, general, "ship it friday?").await;
    let t1 = thread(&w, bo, general, &first).await;
    let page = all(&w, ada).await;
    assert_eq!(ids(&page), vec![t1]);
    assert_eq!(page.unread_count, 0);
    let row = &page.threads[0];
    assert!(!row.unread);
    let root = row.root.as_ref().expect("its root, opened");
    assert_eq!(
        (root.text.as_str(), root.id.clone()),
        ("ship it friday?", first.id.clone())
    );
    assert!(all(&w, cy).await.threads.is_empty(), "Cy follows none");

    // Bo replies: unread for Ada, not for Bo (his own reply is read).
    say(&w, bo, t1, "after QA").await;
    let page = all(&w, ada).await;
    assert_eq!(page.unread_count, 1);
    let row = &page.threads[0];
    assert!(row.unread);
    assert_eq!(
        (row.reply_count, row.recent_author_ids.clone()),
        (1, vec![bytes(bo)])
    );
    assert_eq!(all(&w, bo).await.unread_count, 0);

    // Read state: the thread is among Ada's states, in its workspace.
    let states = w
        .fetch_read_states(ada, &readstate::FetchReadStates::default())
        .await
        .unwrap();
    let s = states
        .states
        .iter()
        .find(|s| s.channel_id == bytes(t1))
        .expect("the thread's state");
    assert_eq!(s.workspace_id, made.id);
    assert!(row.last_message_seq > s.last_read_seq);

    // A second thread, newer: first in the list; a page at a time.
    let second = say(&w, cy, general, "and the notes?").await;
    let t2 = thread(&w, cy, general, &second).await;
    say(&w, ada, t2, "here").await;
    assert_eq!(ids(&all(&w, ada).await), vec![t2, t1]);
    let one = inbox(
        &w,
        ada,
        FetchFollowedThreads {
            limit: 1,
            ..FetchFollowedThreads::default()
        },
    )
    .await;
    assert_eq!((ids(&one), one.more, one.unread_count), (vec![t2], true, 1));
    let next = inbox(
        &w,
        ada,
        FetchFollowedThreads {
            limit: 1,
            before_activity_ms: one.threads[0].activity_ms,
            before_thread_id: bytes(t2),
            ..FetchFollowedThreads::default()
        },
    )
    .await;
    assert_eq!((ids(&next), next.more), (vec![t1], false));

    // Mark all read: the threads' heads.
    let marks = all(&w, ada)
        .await
        .threads
        .iter()
        .map(|t| readstate::ReadMark {
            channel_id: t.thread.as_ref().unwrap().id.clone(),
            seq: t.last_message_seq,
        })
        .collect();
    w.mark_read(ada, &readstate::MarkRead { marks })
        .await
        .unwrap();
    let page = all(&w, ada).await;
    assert_eq!(page.unread_count, 0);
    assert!(page.threads.iter().all(|t| !t.unread));

    // Unfollowing takes it off the list; following brings it back.
    follow(&w, ada, t1, false).await;
    assert_eq!(ids(&all(&w, ada).await), vec![t2]);
    follow(&w, ada, t1, true).await;
    assert_eq!(ids(&all(&w, ada).await), vec![t2, t1]);

    // Another workspace's: none (DMs' threads would be listed).
    let elsewhere = inbox(
        &w,
        ada,
        FetchFollowedThreads {
            workspace_id: bytes(Uuid::now_v7()),
            ..FetchFollowedThreads::default()
        },
    )
    .await;
    assert!(elsewhere.threads.is_empty());
    assert_eq!(
        w.fetch_followed_threads(
            ada,
            &FetchFollowedThreads {
                workspace_id: vec![1, 2, 3],
                ..FetchFollowedThreads::default()
            },
        )
        .await,
        Err(Error::Invalid(MALFORMED.into()))
    );

    // Leaving the workspace empties Cy's inbox.
    assert_eq!(ids(&all(&w, cy).await), vec![t2]);
    w.leave(
        cy,
        &directory::LeaveWorkspace {
            workspace_id: made.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(all(&w, cy).await.threads.is_empty());
    world.finish().await;
}

/// The newest page of `channel` as `who` reads it.
async fn page(w: &Workspaces, who: Uuid, channel: Uuid) -> messaging::History {
    w.fetch_history(
        who,
        &messaging::FetchHistory {
            channel_id: bytes(channel),
            anchor: None,
            limit: 0,
        },
    )
    .await
    .unwrap()
}

/// G107: a page of history and a resync's delta say which of their
/// threads the reader follows, by their roots, and only the reader's: so
/// a thread opened from its summary knows whether you follow it.
#[tokio::test]
async fn history_and_deltas_carry_the_threads_the_reader_follows() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let [ada, bo, cy] = [(); 3].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;

    // No thread yet: nothing followed.
    let first = say(&w, ada, general, "ship it friday?").await;
    assert!(page(&w, ada, general).await.followed.is_empty());

    // Bo starts a thread under Ada's message: both follow it, Cy doesn't.
    let t1 = thread(&w, bo, general, &first).await;
    say(&w, ada, general, "no thread here").await;
    let read = page(&w, ada, general).await;
    assert_eq!(read.threads.len(), 1);
    assert_eq!(
        read.followed,
        std::slice::from_ref(&first.id),
        "by its root"
    );
    assert_eq!(
        page(&w, bo, general).await.followed,
        std::slice::from_ref(&first.id)
    );
    assert!(
        page(&w, cy, general).await.followed.is_empty(),
        "only the reader's"
    );

    // Cy follows it, then stops.
    follow(&w, cy, t1, true).await;
    assert_eq!(
        page(&w, cy, general).await.followed,
        std::slice::from_ref(&first.id)
    );
    follow(&w, cy, t1, false).await;
    assert!(page(&w, cy, general).await.followed.is_empty());

    // A resync since before the root: the same.
    let deltas = w
        .fetch_channel_deltas(
            ada,
            &messaging::FetchChannelDeltas {
                cursors: vec![messaging::ChannelCursor {
                    channel_id: bytes(general),
                    last_seq: first.seq - 1,
                    open: true,
                }],
            },
        )
        .await
        .unwrap();
    let delta = &deltas.channels[0];
    assert!(!delta.reload);
    assert_eq!(delta.followed, std::slice::from_ref(&first.id));
    world.finish().await;
}
