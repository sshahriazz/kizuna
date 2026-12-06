//! The read state store against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it). Each test makes its
//! own database and drops it.

use kizuna_module_readstate::{Mark, Muted, ReadStates, Scope};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::TestDb;

fn mark(channel: Uuid, seq: i64) -> Mark {
    Mark {
        channel,
        workspace: None,
        seq,
        message_id: Some(Uuid::now_v7()),
    }
}

async fn mention(pool: &PgPool, people: &[Uuid], channel: Uuid, seq: i64) -> Vec<Uuid> {
    let mut tx = pool.begin().await.expect("begin");
    let changed = ReadStates::count_mentions(&mut tx, people, (channel, None), seq)
        .await
        .expect("count");
    tx.commit().await.expect("commit");
    changed.into_iter().map(|(p, _)| p).collect()
}

/// Marks only move forward, the furthest of a batch wins, and the answer
/// is what moved. A mention counts only while unread; a mark clears the
/// count unless a newer mention was counted after it.
#[tokio::test]
async fn marks_move_forward_and_mentions_count_only_while_unread() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (general, random) = (Uuid::now_v7(), Uuid::now_v7());

    // Nothing stored: as joined.
    assert!(r.states(ada, &[general]).await.unwrap().is_empty());

    let moved = r
        .mark(ada, &[mark(general, 3), mark(general, 5), mark(random, 1)])
        .await
        .unwrap();
    assert_eq!(moved.len(), 2, "one per channel");
    let g = moved.iter().find(|s| s.channel_id == general).unwrap();
    assert_eq!(g.last_read_seq, Some(5), "the furthest");
    assert!(
        r.mark(ada, &[mark(general, 4), mark(general, 5)])
            .await
            .unwrap()
            .is_empty(),
        "never back"
    );

    // Mentions: counted while unread, for anyone without a row too.
    assert_eq!(mention(&db.pool, &[ada, bo], general, 7).await.len(), 2);
    assert_eq!(
        mention(&db.pool, &[ada], general, 4).await,
        Vec::<Uuid>::new(),
        "read already"
    );
    mention(&db.pool, &[ada], general, 9).await;
    let s = &r.states(ada, &[general]).await.unwrap()[0];
    assert_eq!(
        (s.mention_count, s.last_mention_seq, s.last_read_seq),
        (2, 9, Some(5))
    );
    let b = &r.states(bo, &[general]).await.unwrap()[0];
    assert_eq!(
        (b.mention_count, b.last_read_seq),
        (1, None),
        "read up to the join"
    );

    // A mark before the newest mention keeps the count; past it clears it.
    let s = r.mark(ada, &[mark(general, 8)]).await.unwrap().remove(0);
    assert_eq!(s.mention_count, 2);
    let s = r.mark(ada, &[mark(general, 9)]).await.unwrap().remove(0);
    assert_eq!((s.mention_count, s.last_read_seq), (0, Some(9)));
    assert!(r.mark(ada, &[]).await.unwrap().is_empty());
    db.drop().await;
}

/// Mutes per channel, workspace or everywhere, until a time or for good;
/// unmuting and expiry end them.
#[tokio::test]
async fn mutes_last_until_unmuted_or_their_time() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, channel, workspace) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    assert!(r.mutes(ada).await.unwrap().is_empty());
    r.set_muted(ada, Scope::Channel(channel), Muted::Forever)
        .await
        .unwrap();
    r.set_muted(ada, Scope::Workspace(workspace), Muted::Until(now + 60_000))
        .await
        .unwrap();
    r.set_muted(ada, Scope::Global, Muted::Until(now - 1))
        .await
        .unwrap();
    let mut mutes = r.mutes(ada).await.unwrap();
    mutes.sort_by_key(|p| matches!(p.scope, Scope::Workspace(_)));
    assert_eq!(mutes.len(), 2, "the expired one isn't in force");
    assert_eq!(
        (mutes[0].scope, mutes[0].muted),
        (Scope::Channel(channel), Muted::Forever)
    );
    assert_eq!(mutes[1].scope, Scope::Workspace(workspace));
    assert!(matches!(mutes[1].muted, Muted::Until(ms) if (ms - (now + 60_000)).abs() < 2));

    // For alerts (13.2): muted by the channel, or by its workspace; not
    // elsewhere, nor by the expired global mute; everywhere once global.
    let (bo, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
    let both = [ada, bo];
    let among = |c, w| r.muted_among(&both, c, w);
    assert_eq!(among(channel, None).await.unwrap(), [ada]);
    assert_eq!(among(Uuid::now_v7(), Some(workspace)).await.unwrap(), [ada]);
    assert!(among(elsewhere, None).await.unwrap().is_empty());
    r.set_muted(bo, Scope::Global, Muted::Forever)
        .await
        .unwrap();
    assert_eq!(among(elsewhere, None).await.unwrap(), [bo]);
    r.set_muted(bo, Scope::Global, Muted::No).await.unwrap();

    r.set_muted(ada, Scope::Channel(channel), Muted::No)
        .await
        .unwrap();
    assert_eq!(r.mutes(ada).await.unwrap().len(), 1);
    assert!(
        r.mutes(Uuid::now_v7()).await.unwrap().is_empty(),
        "per person"
    );
    db.drop().await;
}

/// A deleted message (7.1) takes back the count it added, only from those
/// who hadn't read it, never below zero.
#[tokio::test]
async fn a_deleted_mention_is_counted_out_only_while_unread() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let r = ReadStates::new(db.pool.clone());
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let general = Uuid::now_v7();
    mention(&db.pool, &[ada, bo], general, 4).await;
    mention(&db.pool, &[ada], general, 6).await;
    // Bo read past it; Cy was never counted.
    r.mark(bo, &[mark(general, 5)]).await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    let changed = ReadStates::uncount_mentions(&mut tx, &[ada, bo, cy], general, 4)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!((changed[0].0, changed[0].1.mention_count), (ada, 1));
    // Again for the other: down to none, and no further.
    for left in [0, 0] {
        let mut tx = db.pool.begin().await.unwrap();
        ReadStates::uncount_mentions(&mut tx, &[ada], general, 6)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let s = r.states(ada, &[general]).await.unwrap();
        assert_eq!(s[0].mention_count, left);
    }
    db.drop().await;
}
