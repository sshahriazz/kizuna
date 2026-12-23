//! Threads by their ids (G86) against a real PostgreSQL and SpiceDB, as
//! the workspace tests: who is answered, and that everyone else gets one
//! answer.

use std::sync::Arc;

use kizuna_contract_conversation::group_dms::LeaveGroupDm;
use kizuna_contract_conversation::settings::ArchiveChannel;
use kizuna_contract_conversation::threads::{
    CreateThread, FETCH_THREADS_MAX, FetchThreads, TOO_MANY_THREADS, Thread,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, MALFORMED, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> Vec<u8> {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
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
    .id
}

/// A thread by `who` under a message of theirs in `channel`.
async fn thread(w: &Workspaces, who: Uuid, channel: &[u8]) -> Thread {
    let root = say(w, who, channel, "a root").await;
    let asked = CreateThread {
        channel_id: channel.to_vec(),
        message_id: root,
    };
    w.create_thread(who, &asked).await.unwrap().0
}

async fn find(w: &Workspaces, who: Uuid, ids: &[&[u8]]) -> Vec<Thread> {
    let asked = FetchThreads {
        thread_ids: ids.iter().map(|id| id.to_vec()).collect(),
    };
    let mut found = w.fetch_threads(who, &asked).await.unwrap().threads;
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// Someone who sees a thread's channel finds the thread whether they
/// follow it or not, a deleted root included; anyone else, and anyone
/// asking for what is no thread, is told nothing at all.
#[tokio::test]
async fn a_thread_is_found_only_by_who_sees_its_channel() {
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
    let [ada, bo, cy, stranger] = [(); 4].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    join(&w, &access, &made, &[bo, cy]).await;
    let secret = w
        .create_channel(
            bo,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "secret".into(),
                private: true,
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    let group = w
        .open_dm(
            ada,
            &conv::OpenDm {
                principal_ids: vec![bytes(bo), bytes(cy)],
            },
        )
        .await
        .unwrap()
        .channel_id;
    relay_all(&access).await;

    let open = thread(&w, bo, &general).await;
    let hidden = thread(&w, bo, &secret.id).await;
    let in_group = thread(&w, bo, &group).await;
    let all: [&[u8]; 3] = [&open.id, &hidden.id, &in_group.id];
    let nothing = bytes(Uuid::now_v7());

    // Its maker: every one, as made (they follow them).
    let mut theirs = vec![open.clone(), hidden.clone(), in_group.clone()];
    theirs.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(find(&w, bo, &all).await, theirs);
    // Cy follows none of them: what she may see, said not followed. The
    // private channel's is left out just as an id that is nothing.
    let not_followed = |t: &Thread| Thread {
        following: false,
        ..t.clone()
    };
    let mut seen = vec![not_followed(&open), not_followed(&in_group)];
    seen.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(find(&w, cy, &all).await, seen);
    assert_eq!(find(&w, cy, &[&hidden.id]).await, []);
    assert_eq!(find(&w, cy, &[&nothing]).await, []);
    // A channel's own id is no thread, though she sees the channel.
    assert_eq!(find(&w, cy, &[&general, &group]).await, []);
    assert_eq!(find(&w, stranger, &all).await, []);
    // The same id twice: once.
    assert_eq!(find(&w, cy, &[&open.id, &open.id]).await.len(), 1);
    assert_eq!(find(&w, cy, &[]).await, []);

    // Its root deleted: still found, by its root's id.
    w.delete_message(
        bo,
        &messaging::DeleteMessage {
            channel_id: general.clone(),
            message_id: open.root_message_id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(find(&w, cy, &[&open.id]).await, [not_followed(&open)]);

    // Cy leaves the group DM: its thread is gone for her at once, before
    // any relay.
    w.leave_group_dm(cy, &LeaveGroupDm { channel_id: group })
        .await
        .unwrap();
    assert_eq!(find(&w, cy, &[&in_group.id]).await, []);
    assert_eq!(find(&w, bo, &[&in_group.id]).await.len(), 1);

    // The channel archived: its threads go with it, for its maker too.
    w.archive_channel(
        ada,
        &ArchiveChannel {
            channel_id: secret.id,
        },
    )
    .await
    .unwrap();
    assert_eq!(find(&w, bo, &[&hidden.id]).await, []);

    // What can't be asked.
    let ask = |thread_ids| {
        let asked = FetchThreads { thread_ids };
        let w = w.clone();
        async move { w.fetch_threads(ada, &asked).await }
    };
    assert_eq!(
        ask(vec![b"short".to_vec()]).await,
        Err(Error::Invalid(MALFORMED.into()))
    );
    assert!(ask(vec![nothing.clone(); FETCH_THREADS_MAX]).await.is_ok());
    assert_eq!(
        ask(vec![nothing; FETCH_THREADS_MAX + 1]).await,
        Err(Error::Invalid(TOO_MANY_THREADS.into()))
    );
    world.finish().await;
}
