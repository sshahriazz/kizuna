//! Session places (slice 3.7) against a real PostgreSQL: set at sign-in
//! from the address, followed when a session connects from elsewhere,
//! unknown for private addresses, untouched without a place finder.

#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

mod common;

use std::net::IpAddr;
use std::sync::Arc;

use common::{TestDb, device};
use kizuna_module_identity::FakePlaces;
use uuid::Uuid;

async fn place(db: &TestDb, session: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT place FROM identity.sessions WHERE id = $1")
        .bind(session)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_session_is_where_it_signed_in_and_follows_its_connections() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let lagos: IpAddr = "102.89.1.1".parse().unwrap();
    let taipei: IpAddr = "1.160.0.1".parse().unwrap();
    let nowhere: IpAddr = "8.8.4.4".parse().unwrap();

    // Without a finder: no places, and connecting changes nothing.
    let before = id
        .exchange_from("fake:ada:ada@example.com", &device(None), Some(lagos))
        .await
        .unwrap();
    assert_eq!(place(&db, before.session_id).await, None);
    assert_eq!(id.place_of(lagos), None);
    assert!(!id.seen_at(before.session_id, lagos).await.unwrap());

    let places = Arc::new(FakePlaces::default());
    places.set(lagos, "Lagos, Nigeria");
    places.set(taipei, "Taipei, Taiwan");
    places.set("10.0.0.1".parse().unwrap(), "should never be asked");
    id.find_places_with(places);

    let s = id
        .exchange_from("fake:ada:ada@example.com", &device(None), Some(lagos))
        .await
        .unwrap();
    assert_eq!(
        place(&db, s.session_id).await.as_deref(),
        Some("Lagos, Nigeria")
    );
    let listed = id
        .store()
        .sessions(Uuid::parse_str(&s.principal.id).unwrap())
        .await
        .unwrap();
    let row = listed
        .iter()
        .find(|r| r.id == s.session_id.as_bytes())
        .unwrap();
    assert_eq!(row.place, "Lagos, Nigeria", "listed with the session");

    // The same place again: nothing written. Elsewhere: it follows.
    assert!(!id.seen_at(s.session_id, lagos).await.unwrap());
    assert!(id.seen_at(s.session_id, taipei).await.unwrap());
    assert_eq!(
        place(&db, s.session_id).await.as_deref(),
        Some("Taipei, Taiwan")
    );
    // An address no one knows, or a private one: unknown.
    assert!(id.seen_at(s.session_id, nowhere).await.unwrap());
    assert_eq!(place(&db, s.session_id).await, None);
    assert_eq!(
        id.place_of("10.0.0.1".parse().unwrap()),
        Some(None),
        "private: not asked"
    );

    // A signed-out session stays as it was.
    id.sign_out(s.session_id).await.unwrap();
    assert!(!id.seen_at(s.session_id, lagos).await.unwrap());
    db.drop().await;
}
