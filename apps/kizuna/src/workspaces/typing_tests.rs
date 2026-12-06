//! Typing (slice 8.2) against a real PostgreSQL and SpiceDB, as the
//! workspace tests.

use kizuna_contract_directory::Kind;
use kizuna_contract_messaging::CANNOT_POST;
use kizuna_contract_messaging::typing::{StartTyping, TYPING_EXPIRES_MS};
use uuid::Uuid;

use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, MALFORMED};

fn start(channel: &[u8]) -> StartTyping {
    StartTyping {
        channel_id: channel.to_vec(),
    }
}

/// Bo types in #general: passed on once per window, to those who can see
/// it but not to him; someone outside, a channel he can't post in and a
/// malformed id are refused.
#[tokio::test]
async fn typing_is_passed_on_once_per_window_to_those_who_see_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let (ada, bo, eve) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Club", Kind::Community).await.unwrap();
    join(&w, &access, &made, &[bo]).await;
    relay_all(&access).await;
    let channels = w.fetch_channels(ada, &made.id).await.unwrap().channels;
    let id_of = |name: &str| {
        channels
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.id.clone())
            .unwrap()
    };
    let general = id_of("general");

    let typing = w
        .start_typing(bo, &start(&general))
        .await
        .unwrap()
        .expect("the first is passed on");
    assert_eq!(typing.event.principal_id, bo.as_bytes().to_vec());
    assert_eq!(typing.event.expires_in_ms, TYPING_EXPIRES_MS);
    assert_eq!(
        w.start_typing(bo, &start(&general)).await,
        Ok(None),
        "again inside the window: dropped"
    );
    let heard = w.typing_listeners(&typing, vec![ada, bo, eve]).await;
    assert_eq!(heard, [ada], "not Bo himself, not Eve outside");

    // Refusals: outside, a channel only Admins post in, a bad id.
    assert_eq!(
        w.start_typing(eve, &start(&general)).await,
        Err(Error::Forbidden(CANNOT_POST))
    );
    assert_eq!(
        w.start_typing(bo, &start(&id_of("rules"))).await,
        Err(Error::Forbidden(CANNOT_POST))
    );
    assert_eq!(
        w.start_typing(bo, &start(Uuid::now_v7().as_bytes())).await,
        Err(Error::Forbidden(CANNOT_POST))
    );
    assert_eq!(
        w.start_typing(bo, &start(b"short")).await,
        Err(Error::Invalid(MALFORMED.into()))
    );
    world.finish().await;
}
