//! Drafts (slice 6.4) against a real PostgreSQL: numbering under
//! concurrency, snapshots, clearing, and the byte budget.
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

mod common;

use common::TestDb;
use kizuna_module_messaging::{DraftPut, DraftSaved, Messaging, migrate};
use sqlx::PgPool;
use uuid::Uuid;

const MAX: i64 = 1_000;

/// Puts `ct` into `(principal, channel)`'s draft in a transaction of its
/// own; `None`: refused (rolled back).
async fn put(
    pool: &PgPool,
    (principal, channel): (Uuid, Uuid),
    ct: &[u8],
    replaces: Option<i64>,
) -> Option<DraftSaved> {
    let mut tx = pool.begin().await.unwrap();
    let saved = Messaging::put_draft(
        &mut tx,
        &DraftPut {
            principal,
            channel,
            workspace: None,
            key_id: Uuid::now_v7(),
            update_ct: ct,
            update_nonce: &[1; 12],
            replaces,
            max_bytes: MAX,
        },
    )
    .await
    .unwrap();
    if saved.is_some() {
        tx.commit().await.unwrap();
    }
    saved
}

async fn clear(pool: &PgPool, (principal, channel): (Uuid, Uuid)) -> Option<i64> {
    let mut tx = pool.begin().await.unwrap();
    let cleared = Messaging::clear_draft(&mut tx, principal, channel)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    cleared
}

/// The seqs and bodies held, in order.
async fn held(m: &Messaging, (principal, channel): (Uuid, Uuid)) -> Vec<(i64, Vec<u8>)> {
    let (_, rows) = m.draft(principal, channel, 0).await.unwrap().unwrap();
    rows.into_iter().map(|r| (r.seq, r.update_ct)).collect()
}

/// Updates number 1, 2, …; a snapshot replaces those up to its number and
/// keeps the later ones; the counts follow; clearing empties it, keeps the
/// numbering and records where; a person's drafts are theirs alone.
#[tokio::test]
async fn updates_snapshots_and_clearing() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let m = Messaging::new(db.pool.clone());
    let at = (Uuid::now_v7(), Uuid::now_v7());

    assert_eq!(m.draft(at.0, at.1, 0).await.unwrap(), None);
    assert_eq!(clear(&db.pool, at).await, None, "nothing to clear");
    for (i, ct) in [b"aa", b"bb", b"cc"].iter().enumerate() {
        let saved = put(&db.pool, at, *ct, None).await.unwrap();
        let n = i64::try_from(i).unwrap() + 1;
        assert_eq!(
            saved,
            DraftSaved {
                seq: n,
                updates: i32::try_from(n).unwrap(),
                bytes: 2 * n
            }
        );
    }
    // A snapshot of 1 and 2: 3 stays.
    let snap = put(&db.pool, at, b"AABB!", Some(2)).await.unwrap();
    assert_eq!(
        snap,
        DraftSaved {
            seq: 4,
            updates: 2,
            bytes: 7
        }
    );
    assert_eq!(
        held(&m, at).await,
        [(3, b"cc".to_vec()), (4, b"AABB!".to_vec())]
    );
    let (head, after) = m.draft(at.0, at.1, 3).await.unwrap().unwrap();
    assert_eq!((head.last_seq, head.updates, after.len()), (4, 2, 1));

    // Somebody else's draft of the same conversation is apart.
    let other = (Uuid::now_v7(), at.1);
    assert_eq!(put(&db.pool, other, b"x", None).await.unwrap().seq, 1);
    assert_eq!(m.draft_heads(at.0, 10).await.unwrap().len(), 1);

    assert_eq!(clear(&db.pool, at).await, Some(4));
    let (head, rows) = m.draft(at.0, at.1, 0).await.unwrap().unwrap();
    assert!(rows.is_empty());
    assert_eq!((head.last_seq, head.cleared_seq, head.updates), (4, 4, 0));
    assert_eq!(clear(&db.pool, at).await, None, "already empty");
    // Listed still, empty, so a device holding words learns it was cleared.
    let heads = m.draft_heads(at.0, 10).await.unwrap();
    assert_eq!(
        (heads.len(), heads[0].updates, heads[0].cleared_seq),
        (1, 0, 4)
    );
    // Numbers go on.
    assert_eq!(put(&db.pool, at, b"dd", None).await.unwrap().seq, 5);
    assert_eq!(held(&m, other).await, [(1, b"x".to_vec())]);
    db.drop().await;
}

/// A draft never holds more than its budget: an update past it is refused
/// and nothing changes; a snapshot that frees room is let in; one that
/// would still be too big is refused and deletes nothing.
#[tokio::test]
async fn the_byte_budget_holds() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let m = Messaging::new(db.pool.clone());
    let at = (Uuid::now_v7(), Uuid::now_v7());
    let big = vec![7u8; 400];
    assert!(put(&db.pool, at, &vec![0u8; 1_001], None).await.is_none());
    assert_eq!(
        m.draft(at.0, at.1, 0).await.unwrap(),
        None,
        "not even a head"
    );
    put(&db.pool, at, &big, None).await.unwrap();
    put(&db.pool, at, &big, None).await.unwrap();
    assert!(put(&db.pool, at, &big, None).await.is_none());
    // Replacing only the first still leaves too much.
    assert!(put(&db.pool, at, &vec![1u8; 700], Some(1)).await.is_none());
    assert_eq!(
        held(&m, at).await.len(),
        2,
        "a refused snapshot deletes nothing"
    );
    let snap = put(&db.pool, at, &big, Some(2)).await.unwrap();
    assert_eq!(
        snap,
        DraftSaved {
            seq: 3,
            updates: 1,
            bytes: 400
        }
    );
    db.drop().await;
}

/// Forty updates, snapshots and clears of one draft at once (several
/// devices): every update takes its own number, from 1 on; what is held
/// matches the head's counts; nothing numbered at or below the last clear
/// is left.
#[tokio::test]
async fn concurrent_changes_keep_the_head_true() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let m = Messaging::new(db.pool.clone());
    let at = (Uuid::now_v7(), Uuid::now_v7());
    let tasks: Vec<_> = (0..40)
        .map(|i| {
            let pool = db.pool.clone();
            tokio::spawn(async move {
                match i % 4 {
                    3 if i % 8 == 7 => clear(&pool, at).await.map(|_| None),
                    3 => put(&pool, at, b"snap", Some(i / 2))
                        .await
                        .map(|s| Some(s.seq)),
                    _ => put(&pool, at, b"u", None).await.map(|s| Some(s.seq)),
                }
            })
        })
        .collect();
    let mut seqs = Vec::new();
    for t in tasks {
        if let Some(Some(seq)) = t.await.unwrap() {
            seqs.push(seq);
        }
    }
    seqs.sort_unstable();
    let n = i64::try_from(seqs.len()).unwrap();
    assert_eq!(seqs, (1..=n).collect::<Vec<_>>(), "no gaps, no repeats");
    let (head, rows) = m.draft(at.0, at.1, 0).await.unwrap().unwrap();
    assert_eq!(head.last_seq, n);
    assert_eq!(usize::try_from(head.updates).unwrap(), rows.len());
    let bytes: usize = rows.iter().map(|r| r.update_ct.len()).sum();
    assert_eq!(
        i64::try_from(bytes).unwrap(),
        stored_bytes(&db.pool, at).await
    );
    assert!(rows.iter().all(|r| r.seq > head.cleared_seq));
    db.drop().await;
}

async fn stored_bytes(pool: &PgPool, (principal, channel): (Uuid, Uuid)) -> i64 {
    sqlx::query_scalar(
        "SELECT bytes FROM messaging.drafts WHERE principal_id = $1 AND channel_id = $2",
    )
    .bind(principal)
    .bind(channel)
    .fetch_one(pool)
    .await
    .unwrap()
}
