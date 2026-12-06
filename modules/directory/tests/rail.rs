//! The rail's order (slice 4.4) against a real PostgreSQL: each person's
//! own, placed workspaces first, the rest after them by when they joined.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use kizuna_contract_directory::Kind;
use kizuna_module_directory::{Directory, migrate};
use uuid::Uuid;

mod common;
use common::{TestDb, create};

/// Placing workspaces puts them first, as placed; the rest follow, oldest
/// membership first. The same order again writes nothing; workspaces the
/// person isn't in are ignored; someone else's order is their own. The
/// person's list (`my_workspaces`) reads in this order.
#[tokio::test]
async fn the_rail_keeps_each_persons_own_order() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let directory = Directory::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let a = create(&db.pool, "Alpha", Kind::Team, ada).await.id;
    let b = create(&db.pool, "Beta", Kind::Team, ada).await.id;
    let c = create(&db.pool, "Gamma", Kind::Community, ada).await.id;
    let theirs = create(&db.pool, "Bo's", Kind::Team, bo).await.id;
    let mine = |d: &Directory| {
        let d = d.clone();
        async move {
            d.my_workspaces(ada)
                .await
                .unwrap()
                .into_iter()
                .map(|w| w.id)
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(mine(&directory).await, [a, b, c], "by when they joined");

    // C dragged to the top; A and B unnamed follow by when they joined.
    let (order, changed) = directory.reorder(ada, &[c]).await.unwrap();
    assert_eq!((order.as_slice(), changed), (&[c, a, b][..], true));
    assert_eq!(mine(&directory).await, [c, a, b]);

    // The whole order; one Ada isn't in and an unknown id are ignored.
    let (order, changed) = directory
        .reorder(ada, &[b, theirs, c, Uuid::now_v7(), a])
        .await
        .unwrap();
    assert_eq!((order.as_slice(), changed), (&[b, c, a][..], true));

    // The same order again, however it is said, changes nothing.
    let (order, changed) = directory.reorder(ada, &[b, c, a]).await.unwrap();
    assert_eq!((order.as_slice(), changed), (&[b, c, a][..], false));

    // Nothing named: back to when they joined.
    let (order, changed) = directory.reorder(ada, &[]).await.unwrap();
    assert_eq!((order.as_slice(), changed), (&[a, b, c][..], true));

    // Bo's order is his own.
    let (order, changed) = directory.reorder(bo, &[theirs, a]).await.unwrap();
    assert_eq!((order.as_slice(), changed), (&[theirs][..], true));
    assert_eq!(mine(&directory).await, [a, b, c]);
    db.drop().await;
}
