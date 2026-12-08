//! The event relay is woken after each commit that wrote events (follow-up
//! of 12.2), against a real PostgreSQL and SpiceDB: a join's "joined", a
//! send, an edit, a pin and a delete each wake it once committed; a change
//! that writes no event doesn't.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, pins as p};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, service};
use super::tests::{say, with_keys};
use crate::events::Wake;
use crate::search::memory::Memory;

/// Events in the outbox now.
async fn outbox_len(world: &World) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM infra.outbox")
        .fetch_one(&world.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn each_commit_with_events_wakes_the_relay() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let wake = Wake::default();
    let w = with_keys(
        &world,
        service(&world, &access),
        Arc::new(Memory::default()),
    )
    .with_relay_wake(wake.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let general = made.default_channel.as_ref().unwrap().id.clone();
    // Making a workspace writes no message event: no wake.
    assert_eq!(outbox_len(&world).await, 0);
    assert!(!wake.was_woken().await, "nothing to relay");

    join(&w, &access, &made, &[bo]).await;
    assert!(wake.was_woken().await, "bo's \"joined\"");
    let before = outbox_len(&world).await;
    assert!(before > 0);

    let m = say(&w, bo, &general, "hello").await;
    assert!(wake.was_woken().await, "a send");
    w.edit_message(
        bo,
        &contract::EditMessage {
            channel_id: general.clone(),
            message_id: m.id.clone(),
            body: Some(contract::Body {
                text: "hello again".into(),
                rich: None,
            }),
        },
    )
    .await
    .unwrap();
    assert!(wake.was_woken().await, "an edit");
    w.pin_message(
        ada,
        &p::PinMessage {
            channel_id: general.clone(),
            message_id: m.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(wake.was_woken().await, "a pin");
    w.delete_message(
        bo,
        &contract::DeleteMessage {
            channel_id: general.clone(),
            message_id: m.id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(wake.was_woken().await, "a delete");
    // Each of them wrote its event (the wake isn't a guess).
    assert!(outbox_len(&world).await >= before + 4);

    // A change with no event: no wake.
    let quiet = outbox_len(&world).await;
    w.create_invite(ada, &made.id, 3_600, 0).await.unwrap();
    assert_eq!(outbox_len(&world).await, quiet);
    assert!(!wake.was_woken().await, "an invite tells the relay nothing");
    relay_all(&access).await;
    world.finish().await;
}
