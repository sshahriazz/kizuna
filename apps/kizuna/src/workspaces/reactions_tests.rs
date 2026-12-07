//! Reactions (slice 7.3) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, reactions as r};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};
use super::ReactionChanged;

type Done = Result<(contract::Reacted, Option<ReactionChanged>), Error>;

async fn add(w: &Workspaces, who: Uuid, (channel, message): (&[u8], &[u8]), emoji: &str) -> Done {
    w.add_reaction(
        who,
        &contract::AddReaction {
            channel_id: channel.to_vec(),
            message_id: message.to_vec(),
            emoji: emoji.into(),
        },
    )
    .await
}

async fn remove(
    w: &Workspaces,
    who: Uuid,
    (channel, message): (&[u8], &[u8]),
    emoji: &str,
) -> Done {
    w.remove_reaction(
        who,
        &contract::RemoveReaction {
            channel_id: channel.to_vec(),
            message_id: message.to_vec(),
            emoji: emoji.into(),
        },
    )
    .await
}

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> contract::ChatMessage {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
    .message
}

/// The message `id` in `who`'s newest page of `channel`.
async fn read(w: &Workspaces, who: Uuid, channel: &[u8], id: &[u8]) -> contract::ChatMessage {
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: channel.to_vec(),
            ..contract::FetchHistory::default()
        },
    )
    .await
    .unwrap()
    .messages
    .into_iter()
    .find(|m| m.id == id)
    .unwrap()
}

fn counts(m: &contract::ChatMessage) -> Vec<(&str, u32, bool)> {
    m.reactions
        .iter()
        .map(|c| (c.emoji.as_str(), c.count, c.me))
        .collect()
}

/// A member reacts and it's counted, theirs when they read it and not the
/// author's; twice is nothing; resync brings the older message back with
/// its counts; who reacted is listed to those who see the channel; taking
/// it back empties it. Someone outside can't react or list, and a DM's
/// two people can.
#[tokio::test]
async fn reactions_count_show_whose_and_resync() {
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
    let (ada, bo, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let hi = say(&w, ada, &general, "hi").await;
    let at = (general.as_slice(), hi.id.as_slice());

    // Bo reacts: counted, a seq of the channel's, delivered as a change.
    let (reacted, changed) = add(&w, bo, at, "👍").await.unwrap();
    assert!(reacted.changed && reacted.count == 1 && reacted.seq > hi.seq);
    let changed = changed.unwrap();
    assert_eq!(
        (changed.workspace, changed.seq, changed.added),
        (Some(Uuid::from_slice(&made.id).unwrap()), reacted.seq, true)
    );
    assert_eq!(changed.event.principal_id, bytes(bo));
    // Twice: unchanged, nothing to deliver.
    let (again, none) = add(&w, bo, at, "👍").await.unwrap();
    assert_eq!((again.changed, again.seq, none), (false, 0, None));

    // Refused: not an emoji, a message not here, someone outside.
    assert!(matches!(
        add(&w, bo, at, "ok").await,
        Err(Error::Invalid(_))
    ));
    let nowhere = bytes(Uuid::now_v7());
    assert!(matches!(
        add(&w, bo, (&general, &nowhere), "👍").await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        add(&w, stranger, at, "👍").await,
        Err(Error::Forbidden(r::CANNOT_REACT))
    ));
    assert!(matches!(
        remove(&w, stranger, at, "👍").await,
        Err(Error::Forbidden(r::CANNOT_REACT))
    ));

    // Read: the counts for everyone, `me` for Bo only.
    add(&w, ada, at, "🎉").await.unwrap();
    assert_eq!(
        counts(&read(&w, bo, &general, &hi.id).await),
        [("👍", 1, true), ("🎉", 1, false)]
    );
    assert_eq!(
        counts(&read(&w, ada, &general, &hi.id).await),
        [("👍", 1, false), ("🎉", 1, true)]
    );

    // Resync from the message: it comes back as updated, with its counts.
    let deltas = w
        .fetch_channel_deltas(
            bo,
            &contract::FetchChannelDeltas {
                cursors: vec![contract::ChannelCursor {
                    channel_id: general.clone(),
                    last_seq: hi.seq,
                    open: true,
                }],
            },
        )
        .await
        .unwrap();
    let delta = &deltas.channels[0];
    assert!(delta.messages.is_empty() && !delta.reload);
    assert_eq!(delta.updated.len(), 1);
    assert_eq!(
        counts(&delta.updated[0]),
        [("👍", 1, true), ("🎉", 1, false)]
    );
    assert_eq!(delta.updated[0].body.as_ref().unwrap().text, "hi");

    // Who reacted: to those who see the channel.
    let ask = contract::FetchReactions {
        channel_id: general.clone(),
        message_id: hi.id.clone(),
        emoji: "👍".into(),
        ..contract::FetchReactions::default()
    };
    let who = w.fetch_reactions(ada, &ask).await.unwrap();
    assert_eq!((who.principal_ids, who.more), (vec![bytes(bo)], false));
    assert!(matches!(
        w.fetch_reactions(stranger, &ask).await,
        Err(Error::Forbidden(contract::CANNOT_READ))
    ));

    // Taken back: gone from the message once the last is off.
    let (off, changed) = remove(&w, bo, at, "👍").await.unwrap();
    assert!(off.changed && off.count == 0);
    assert!(!changed.unwrap().added);
    assert_eq!(
        counts(&read(&w, bo, &general, &hi.id).await),
        [("🎉", 1, false)]
    );

    // A DM: its two people react; the change has no workspace.
    let dm = w
        .open_dm(
            ada,
            &conv::OpenDm {
                principal_ids: vec![bytes(bo)],
            },
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let there = say(&w, ada, &dm.channel_id, "psst").await;
    let (_, changed) = add(&w, bo, (&dm.channel_id, &there.id), "❤️")
        .await
        .unwrap();
    assert_eq!(changed.unwrap().workspace, None);
    assert!(matches!(
        add(&w, stranger, (&dm.channel_id, &there.id), "❤️").await,
        Err(Error::Forbidden(_))
    ));
    world.finish().await;
}
