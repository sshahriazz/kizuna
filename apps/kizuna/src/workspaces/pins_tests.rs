//! Pins (slice 7.5) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, pins as p};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};
use super::PinUpdate;

type Done = Result<(p::Pinned, Option<PinUpdate>), Error>;

async fn pin(w: &Workspaces, who: Uuid, (channel, message): (&[u8], &[u8]), on: bool) -> Done {
    if on {
        let asked = p::PinMessage {
            channel_id: channel.to_vec(),
            message_id: message.to_vec(),
        };
        w.pin_message(who, &asked).await
    } else {
        let asked = p::UnpinMessage {
            channel_id: channel.to_vec(),
            message_id: message.to_vec(),
        };
        w.unpin_message(who, &asked).await
    }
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

async fn pins(w: &Workspaces, who: Uuid, channel: &[u8]) -> Result<p::Pins, Error> {
    w.fetch_pins(
        who,
        &p::FetchPins {
            channel_id: channel.to_vec(),
        },
    )
    .await
}

async fn page(w: &Workspaces, who: Uuid, channel: &[u8]) -> Vec<contract::ChatMessage> {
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
}

/// A member pins: the message is flagged, the channel counts it, and
/// "pinned a message" follows in the channel, read by the pinner; twice
/// is nothing; the pins panel lists it; resync brings it back flagged;
/// unpinning and deleting take it off; someone outside can't pin or list.
#[tokio::test]
async fn pins_flag_count_post_and_come_off() {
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

    // Bo (a member) pins: a seq, the count, the system message after it.
    let (pinned, update) = pin(&w, bo, at, true).await.unwrap();
    assert!(pinned.changed && pinned.pin_count == 1 && pinned.seq > hi.seq);
    let update = update.unwrap();
    assert!(update.pinned);
    assert_eq!(update.event.principal_id, bytes(bo));
    assert_eq!(update.workspace, Some(Uuid::from_slice(&made.id).unwrap()));
    let posted = update.posted.unwrap();
    assert_eq!(posted.message.seq, pinned.seq + 1);
    assert_eq!(posted.message.kind(), contract::MessageKind::System);
    assert_eq!(posted.head.pin_count, 1);
    let Some(contract::system_event::Event::Pinned(what)) =
        posted.message.system.as_ref().and_then(|e| e.event.clone())
    else {
        panic!("not a pin: {:?}", posted.message.system);
    };
    assert_eq!(what.message_id, hi.id);
    // Twice: unchanged, nothing to deliver.
    let (again, none) = pin(&w, bo, at, true).await.unwrap();
    assert_eq!((again.changed, again.seq, none), (false, 0, None));

    // Read: flagged in the page; the system message opens for others.
    let now = page(&w, ada, &general).await;
    assert!(now.iter().find(|m| m.id == hi.id).unwrap().pinned);
    let note = now.iter().find(|m| m.id == posted.message.id).unwrap();
    assert!(!note.unreadable && note.system.is_some());
    // The pins panel.
    let listed = pins(&w, ada, &general).await.unwrap().pins;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].pinned_by, bytes(bo));
    assert_eq!(
        listed[0]
            .message
            .as_ref()
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .text,
        "hi"
    );
    assert!(listed[0].message.as_ref().unwrap().pinned);

    // Resync from the message: it comes back flagged, then the note.
    let deltas = w
        .fetch_channel_deltas(
            ada,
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
    assert_eq!(delta.head.as_ref().unwrap().pin_count, 1);
    assert_eq!(delta.updated.len(), 1);
    assert!(delta.updated[0].pinned);
    assert_eq!(delta.messages.len(), 1, "the note");

    // Refused: someone outside pins or lists; a message not here.
    assert!(matches!(
        pin(&w, stranger, at, true).await,
        Err(Error::Forbidden(p::CANNOT_PIN))
    ));
    assert!(matches!(
        pins(&w, stranger, &general).await,
        Err(Error::Forbidden(contract::CANNOT_READ))
    ));
    let nowhere = bytes(Uuid::now_v7());
    assert!(matches!(
        pin(&w, bo, (&general, &nowhere), true).await,
        Err(Error::NotFound(_))
    ));

    // Unpinned: the count goes down, no note; twice is nothing.
    let (off, update) = pin(&w, ada, at, false).await.unwrap();
    assert!(off.changed && off.pin_count == 0);
    let update = update.unwrap();
    assert!(!update.pinned && update.posted.is_none());
    assert!(!pin(&w, ada, at, false).await.unwrap().0.changed);
    assert!(pins(&w, ada, &general).await.unwrap().pins.is_empty());

    // A deleted message's pin goes with it.
    pin(&w, ada, at, true).await.unwrap();
    w.delete_message(
        ada,
        &contract::DeleteMessage {
            channel_id: general.clone(),
            message_id: hi.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(pins(&w, ada, &general).await.unwrap().pins.is_empty());
    let head = w.messaging.head(Uuid::from_slice(&general).unwrap()).await;
    assert_eq!(head.unwrap().unwrap().pin_count, 0);
    world.finish().await;
}

/// A channel holds `PINS_MAX` pins; one more is refused and nothing of it
/// is kept.
#[tokio::test]
async fn a_channel_holds_so_many_pins() {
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
    let ada = Uuid::now_v7();
    let made = w.create(ada, "Pins", directory::Kind::Team).await.unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    for n in 0..p::PINS_MAX {
        let m = say(&w, ada, &general, &format!("m{n}")).await;
        pin(&w, ada, (&general, &m.id), true).await.unwrap();
    }
    let extra = say(&w, ada, &general, "one more").await;
    let channel = Uuid::from_slice(&general).unwrap();
    let before = w.messaging.head(channel).await.unwrap().unwrap();
    assert!(matches!(
        pin(&w, ada, (&general, &extra.id), true).await,
        Err(Error::Invalid(why)) if why == p::TOO_MANY_PINS
    ));
    let after = w.messaging.head(channel).await.unwrap().unwrap();
    assert_eq!(after, before, "no pin, no note");
    let listed = pins(&w, ada, &general).await.unwrap().pins;
    assert_eq!(listed.len(), usize::try_from(p::PINS_MAX).unwrap());
    // Newest pin first.
    let first = listed[0].message.as_ref().unwrap().body.as_ref().unwrap();
    assert_eq!(first.text, format!("m{}", p::PINS_MAX - 1));
    world.finish().await;
}
