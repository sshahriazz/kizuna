//! The inbox store (slice 13.1) against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

mod common;

use common::TestDb;
use kizuna_module_readstate::notifications::{self, New};
use kizuna_module_readstate::{Notification, NotificationKind as Kind, ReadStates, Which};
use sqlx::PgPool;
use uuid::Uuid;

fn new(principal: Uuid, kind: Kind, channel: Uuid, message: Uuid, actor: Uuid) -> New {
    New {
        principal,
        kind,
        workspace: None,
        channel,
        message,
        actor,
        emoji: (kind == Kind::Reaction).then(|| "👍".to_owned()),
    }
}

async fn notify(pool: &PgPool, rows: &[New]) -> Vec<Notification> {
    let mut tx = pool.begin().await.expect("begin");
    let done = ReadStates::notify_in(&mut tx, rows).await.expect("notify");
    tx.commit().await.expect("commit");
    done
}

async fn react(pool: &PgPool, n: &New, add: bool) -> (Option<Notification>, Option<Uuid>) {
    let mut tx = pool.begin().await.expect("begin");
    let out = if add {
        (
            ReadStates::notify_reaction_in(&mut tx, n)
                .await
                .expect("told"),
            None,
        )
    } else {
        let emoji = n.emoji.as_deref().expect("an emoji");
        (
            None,
            ReadStates::unnotify_reaction_in(&mut tx, n.principal, (n.message, n.actor, emoji))
                .await
                .expect("untold"),
        )
    };
    tx.commit().await.expect("commit");
    out
}

/// Written once per person and message; reactions once per reactor and
/// emoji, and gone when taken back; listed newest first by kind with a
/// cursor; counted unread per channel and kind; read and unread by ids,
/// conversation or all.
#[tokio::test]
async fn the_inbox_tells_once_lists_counts_and_reads() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let s = ReadStates::new(db.pool.clone());
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (general, dm) = (Uuid::now_v7(), Uuid::now_v7());
    let (m1, m2, m3) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

    // Bo mentions Ada and Cy; told again for the same message, nobody is.
    let told = notify(
        &db.pool,
        &[
            new(ada, Kind::Mention, general, m1, bo),
            new(cy, Kind::Mention, general, m1, bo),
        ],
    )
    .await;
    assert_eq!(told.len(), 2);
    assert!(told.iter().all(|n| !n.read && n.actor == bo));
    assert!(
        notify(&db.pool, &[new(ada, Kind::Reply, general, m1, bo)])
            .await
            .is_empty()
    );
    // A reply in the DM.
    notify(&db.pool, &[new(ada, Kind::Reply, dm, m2, cy)]).await;

    // Reactions: once per reactor and emoji; taken back, gone.
    let thumbs = new(ada, Kind::Reaction, general, m3, bo);
    let (first, _) = react(&db.pool, &thumbs, true).await;
    let first = first.expect("told");
    assert_eq!(first.emoji.as_deref(), Some("👍"));
    assert_eq!(react(&db.pool, &thumbs, true).await.0, None, "once");
    let by_cy = new(ada, Kind::Reaction, general, m3, cy);
    let cys = react(&db.pool, &by_cy, true)
        .await
        .0
        .expect("another reactor");
    assert_eq!(react(&db.pool, &by_cy, false).await.1, Some(cys.id));
    assert_eq!(react(&db.pool, &by_cy, false).await.1, None, "already gone");

    // Ada's inbox: newest first; by kind; a page and the next.
    let all = s.notifications(ada, None, None, 10).await.unwrap();
    let kinds: Vec<Kind> = all.iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [Kind::Reaction, Kind::Reply, Kind::Mention]);
    let replies = s
        .notifications(ada, Some(Kind::Reply), None, 10)
        .await
        .unwrap();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].workspace, None);
    let page = s.notifications(ada, None, None, 2).await.unwrap();
    let rest = s
        .notifications(ada, None, Some(page[1].id), 2)
        .await
        .unwrap();
    assert_eq!(rest.iter().map(|n| n.id).collect::<Vec<_>>(), [all[2].id]);

    // Unread per channel and kind.
    let mut counts = s.unread_counts(ada).await.unwrap();
    counts.sort_unstable_by_key(|(c, k, _)| (*c, k.as_db()));
    let mut expected = vec![
        (general, Kind::Mention, 1),
        (general, Kind::Reaction, 1),
        (dm, Kind::Reply, 1),
    ];
    expected.sort_unstable_by_key(|(c, k, _)| (*c, k.as_db()));
    assert_eq!(counts, expected);

    // Read: one by id (twice changes nothing), a conversation, all; and
    // back to unread.
    assert_eq!(
        s.set_read(ada, Which::Ids(&[all[0].id]), true)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        s.set_read(ada, Which::Ids(&[all[0].id]), true)
            .await
            .unwrap(),
        0
    );
    assert_eq!(s.set_read(ada, Which::Channel(dm), true).await.unwrap(), 1);
    assert_eq!(
        s.unread_counts(ada).await.unwrap(),
        [(general, Kind::Mention, 1)]
    );
    assert_eq!(s.set_read(ada, Which::All, true).await.unwrap(), 1);
    assert!(s.unread_counts(ada).await.unwrap().is_empty());
    assert_eq!(
        s.set_read(ada, Which::Ids(&[all[2].id]), false)
            .await
            .unwrap(),
        1
    );
    assert_eq!(s.unread_counts(ada).await.unwrap().len(), 1);
    // Cy's are Cy's.
    assert_eq!(s.notifications(cy, None, None, 10).await.unwrap().len(), 1);
    db.drop().await;
}

/// Monthly partitions are made ahead, so nothing lands in the default
/// partition; old months go; upkeep is idempotent.
/// A deleted message (7.1) takes every notification about it, whoever
/// had it, and nothing else.
#[tokio::test]
async fn a_deleted_message_takes_its_notifications() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (general, msg, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    notify(
        &db.pool,
        &[
            new(bo, Kind::Mention, general, msg, ada),
            new(cy, Kind::Reply, general, msg, ada),
            new(bo, Kind::Mention, general, other, ada),
        ],
    )
    .await;
    react(&db.pool, &new(ada, Kind::Reaction, general, msg, bo), true).await;
    let mut tx = db.pool.begin().await.expect("begin");
    let mut gone = ReadStates::unnotify_message_in(&mut tx, msg)
        .await
        .expect("untold");
    tx.commit().await.expect("commit");
    gone.sort_by_key(|(p, _, _)| *p);
    let mut want = vec![
        (ada, Kind::Reaction),
        (bo, Kind::Mention),
        (cy, Kind::Reply),
    ];
    want.sort_by_key(|(p, _)| *p);
    assert_eq!(
        gone.iter().map(|(p, _, k)| (*p, *k)).collect::<Vec<_>>(),
        want
    );
    let r = ReadStates::new(db.pool.clone());
    let left = r.notifications(bo, None, None, 10).await.expect("listed");
    assert_eq!(left.len(), 1, "the other message's stays");
    db.drop().await;
}

#[tokio::test]
async fn monthly_partitions_are_kept_up() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let first = notifications::maintain(&db.pool, 90, 2).await.unwrap();
    assert_eq!((first.made, first.dropped, first.in_default), (1, 0, 0));
    let again = notifications::maintain(&db.pool, 90, 2).await.unwrap();
    assert_eq!((again.made, again.dropped), (0, 0));
    let p = Uuid::now_v7();
    notify(
        &db.pool,
        &[new(
            p,
            Kind::Mention,
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        )],
    )
    .await;
    assert_eq!(
        notifications::maintain(&db.pool, 90, 2)
            .await
            .unwrap()
            .in_default,
        0
    );
    // An old month (made by hand) is dropped.
    sqlx::query(
        "CREATE TABLE readstate.notifications_200001 PARTITION OF readstate.notifications
         FOR VALUES FROM (readstate.uuidv7_floor('2000-01-01Z'))
                     TO (readstate.uuidv7_floor('2000-02-01Z'))",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        notifications::maintain(&db.pool, 90, 2)
            .await
            .unwrap()
            .dropped,
        1
    );
    assert!(
        notifications::maintain(&db.pool, 0, 2).await.is_err(),
        "out of range"
    );
    db.drop().await;
}
