//! Read state (slice 8.3) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, mentions::role_token, mentions::user_token};
use kizuna_contract_readstate as contract;
use kizuna_module_access::NewRole;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::Workspaces;
use super::super::messages::bytes;
use super::super::send::Posted;
use super::super::tests::{World, join, relay_all, service};

async fn say(w: &Workspaces, who: Uuid, channel: Uuid, text: &str, reply_to: Vec<u8>) -> Posted {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: bytes(channel),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: reply_to,
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
}

/// `who`'s state of `channel` as a fetch gives it: (read, mentions).
async fn state(w: &Workspaces, who: Uuid, channel: Uuid) -> (u64, u32) {
    let all = w
        .fetch_read_states(who, &contract::FetchReadStates::default())
        .await
        .unwrap();
    let s = all
        .states
        .iter()
        .find(|s| s.channel_id == bytes(channel))
        .expect("a state for every channel seen");
    (s.last_read_seq, s.mention_count)
}

async fn mark(w: &Workspaces, who: Uuid, channel: Uuid, seq: u64) -> contract::ReadStates {
    w.mark_read(
        who,
        &contract::MarkRead {
            marks: vec![contract::ReadMark {
                channel_id: bytes(channel),
                seq,
            }],
        },
    )
    .await
    .unwrap()
}

/// A member's positions start at their join (their own "joined" read),
/// direct mentions and replies count when sent, @channel and role
/// mentions when read, and a mark clears them; marks only move forward,
/// stop at the head, and ignore channels the person can't see.
#[tokio::test]
async fn unread_starts_at_the_join_and_mentions_count_until_read() {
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
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let random = {
        let list = w.fetch_channels(ada, &made.id).await.unwrap();
        Uuid::from_slice(
            &list
                .channels
                .iter()
                .find(|c| c.name == "random")
                .unwrap()
                .id,
        )
        .unwrap()
    };
    say(&w, ada, general, "before you came", Vec::new()).await; // seq 1
    join(&w, &access, &made, &[bo]).await; // "bo joined": seq 2

    // Bo: read up to their join, nothing to count; #random has nothing.
    assert_eq!(state(&w, bo, general).await, (2, 0));
    assert_eq!(state(&w, bo, random).await, (0, 0));

    // A direct mention and a reply to bo count at once, for bo only.
    let hi = say(
        &w,
        ada,
        general,
        &format!("hi {}", user_token(bo.as_bytes())),
        Vec::new(),
    )
    .await; // 3
    assert_eq!(hi.mentioned.len(), 1);
    assert_eq!(
        (hi.mentioned[0].0, hi.mentioned[0].1.mention_count),
        (bo, 1)
    );
    let bo_says = say(&w, bo, general, "hello", Vec::new()).await; // 4
    let answer = say(&w, ada, general, "welcome", bo_says.message.id.clone()).await; // 5
    assert_eq!(answer.mentioned[0].1.mention_count, 2);
    assert!(
        say(
            &w,
            bo,
            general,
            &format!("me {}", user_token(bo.as_bytes())),
            Vec::new()
        )
        .await
        .mentioned
        .is_empty(),
        "mentioning yourself counts nothing"
    ); // 6
    assert_eq!(state(&w, bo, general).await, (2, 2));
    assert_eq!(state(&w, ada, general).await.1, 0);

    // @channel and a role bo holds count on read; ada's own don't count for ada.
    let store = access.store();
    let design = store
        .create_role(
            ws,
            &NewRole {
                name: "Design".into(),
                color: None,
                position: 3,
                hoist: false,
                mentionable: true,
            },
        )
        .await
        .unwrap();
    store.assign_role(ws, bo, design, None, None).await.unwrap();
    relay_all(&access).await;
    say(&w, ada, general, "<!channel> standup", Vec::new()).await; // 7
    say(
        &w,
        ada,
        general,
        &format!("{} review", role_token(design.as_bytes())),
        Vec::new(),
    )
    .await; // 8
    assert_eq!(state(&w, bo, general).await, (2, 4));
    assert_eq!(state(&w, ada, general).await.1, 0, "not for their author");

    // Marking: forward only, the count clears, the head is the limit.
    let moved = mark(&w, bo, general, 5).await;
    assert_eq!(moved.states.len(), 1);
    assert_eq!(
        state(&w, bo, general).await,
        (5, 2),
        "@channel and the role are after 5"
    );
    assert!(
        mark(&w, bo, general, 4).await.states.is_empty(),
        "never back"
    );
    let moved = mark(&w, bo, general, 99).await;
    assert_eq!(moved.states[0].last_read_seq, 8, "stopped at the head");
    assert!(!moved.states[0].last_read_message_id.is_empty());
    assert_eq!(state(&w, bo, general).await, (8, 0));
    // A channel bo can't see (unknown) is left out.
    assert!(mark(&w, bo, Uuid::now_v7(), 3).await.states.is_empty());

    // Cy joins later: read up to their own join, no old unread.
    join(&w, &access, &made, &[cy]).await; // "cy joined": 9
    assert_eq!(state(&w, cy, general).await, (9, 0));
    // Mentions before the join never count.
    assert_eq!(state(&w, cy, random).await, (0, 0));

    // Only the asked workspaces.
    let other = w
        .create(ada, "Elsewhere", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let only = w
        .fetch_read_states(
            ada,
            &contract::FetchReadStates {
                workspace_ids: vec![other.id.clone()],
            },
        )
        .await
        .unwrap();
    assert!(!only.states.is_empty());
    assert!(only.states.iter().all(|s| s.workspace_id == other.id));
}
