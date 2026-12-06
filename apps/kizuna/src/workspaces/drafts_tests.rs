//! Drafts (slice 6.4) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK for OpenBao Transit.

use kizuna_contract_messaging::{self as contract, drafts as d};
use uuid::Uuid;

use super::super::files::tests::Team;
use super::super::messages::bytes;
use super::super::{Error, Workspaces};
use super::DraftChanged;

type Saved = Result<(contract::DraftSaved, Option<DraftChanged>), Error>;

async fn update(w: &Workspaces, who: Uuid, channel: &[u8], update: &[u8], replaces: u64) -> Saved {
    w.update_draft(
        who,
        &contract::UpdateDraft {
            channel_id: channel.to_vec(),
            update: update.to_vec(),
            replaces_seq: replaces,
            clear: false,
        },
    )
    .await
}

async fn clear(w: &Workspaces, who: Uuid, channel: &[u8]) -> Saved {
    w.update_draft(
        who,
        &contract::UpdateDraft {
            channel_id: channel.to_vec(),
            clear: true,
            ..contract::UpdateDraft::default()
        },
    )
    .await
}

/// `who`'s draft of `channel` after `after`: its head, and the updates as
/// (seq, bytes).
async fn fetch(
    w: &Workspaces,
    who: Uuid,
    channel: &[u8],
    after: u64,
) -> (contract::DraftHead, Vec<(u64, Vec<u8>)>) {
    let got = w
        .fetch_draft(
            who,
            &contract::FetchDraft {
                channel_id: channel.to_vec(),
                after_seq: after,
            },
        )
        .await
        .unwrap();
    let updates = got.updates.into_iter().map(|u| (u.seq, u.update)).collect();
    (got.head.unwrap(), updates)
}

/// Ada's draft of #general: updates are kept sealed and come back opened,
/// in order, after a number; each is relayed to her other devices as sent;
/// a snapshot replaces what it covers; clearing empties it, is relayed,
/// and is listed so a device holding words drops them. Bo sees none of
/// it. Refused: a stranger, an empty or oversized update, words with a
/// clear.
#[tokio::test]
async fn a_draft_syncs_across_devices() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, g) = (&t.w, t.general.as_slice());

    let (saved, changed) = update(w, t.ada, g, b"loro-1", 0).await.unwrap();
    assert_eq!((saved.seq, saved.compact), (1, false));
    assert_eq!(
        changed.unwrap(),
        contract::DraftUpdated {
            channel_id: g.to_vec(),
            seq: 1,
            update: b"loro-1".to_vec(),
            replaces_seq: 0,
            cleared: false,
        }
    );
    update(w, t.ada, g, b"loro-2", 0).await.unwrap();
    let (head, updates) = fetch(w, t.ada, g, 0).await;
    assert_eq!(updates, [(1, b"loro-1".to_vec()), (2, b"loro-2".to_vec())]);
    assert_eq!((head.last_seq, head.cleared_seq, head.empty), (2, 0, false));
    assert_eq!(fetch(w, t.ada, g, 1).await.1.len(), 1);

    // Stored sealed: the words aren't in the table.
    let raw: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT update_ct FROM messaging.draft_updates WHERE principal_id = $1")
            .bind(t.ada)
            .fetch_all(&t.world.pool)
            .await
            .unwrap();
    assert!(raw.iter().all(|ct| !ct.windows(6).any(|w| w == b"loro-1")));

    // A snapshot of both.
    let (snap, changed) = update(w, t.ada, g, b"snapshot", 2).await.unwrap();
    assert_eq!(snap.seq, 3);
    assert_eq!(changed.unwrap().replaces_seq, 2);
    assert_eq!(fetch(w, t.ada, g, 0).await.1, [(3, b"snapshot".to_vec())]);

    // Listed for her; Bo has none, and his read of #general is empty.
    let mine = w.fetch_drafts(t.ada).await.unwrap().drafts;
    assert_eq!(mine.len(), 1);
    assert_eq!((mine[0].channel_id.as_slice(), mine[0].last_seq), (g, 3));
    assert!(!mine[0].workspace_id.is_empty());
    assert!(w.fetch_drafts(t.bo).await.unwrap().drafts.is_empty());
    let (his, none) = fetch(w, t.bo, g, 0).await;
    assert!(none.is_empty() && his.empty && his.last_seq == 0);

    // Cleared (sent): relayed, listed empty with where it was cleared.
    let (cleared, changed) = clear(w, t.ada, g).await.unwrap();
    assert_eq!(cleared.seq, 3);
    let changed = changed.unwrap();
    assert!(changed.cleared && changed.update.is_empty() && changed.seq == 3);
    let (head, updates) = fetch(w, t.ada, g, 2).await;
    assert!(updates.is_empty() && head.empty && head.cleared_seq == 3);
    let mine = w.fetch_drafts(t.ada).await.unwrap().drafts;
    assert!(mine[0].empty);
    // Clearing nothing tells nobody.
    let (again, none) = clear(w, t.ada, g).await.unwrap();
    assert_eq!((again.seq, none), (0, None));
    assert_eq!(update(w, t.ada, g, b"next", 0).await.unwrap().0.seq, 4);

    // Refused.
    assert!(matches!(
        update(w, Uuid::now_v7(), g, b"x", 0).await,
        Err(Error::Forbidden(d::CANNOT_DRAFT))
    ));
    let nowhere = bytes(Uuid::now_v7());
    assert!(matches!(
        update(w, t.ada, &nowhere, b"x", 0).await,
        Err(Error::Forbidden(d::CANNOT_DRAFT))
    ));
    assert!(matches!(
        update(w, t.ada, g, b"", 0).await,
        Err(Error::Invalid(_))
    ));
    let too_big = vec![0u8; d::DRAFT_UPDATE_MAX + 1];
    assert!(matches!(
        update(w, t.ada, g, &too_big, 0).await,
        Err(Error::Invalid(_))
    ));
    let both = contract::UpdateDraft {
        channel_id: g.to_vec(),
        update: b"x".to_vec(),
        clear: true,
        ..contract::UpdateDraft::default()
    };
    assert!(matches!(
        w.update_draft(t.ada, &both).await,
        Err(Error::Invalid(_))
    ));
    t.world.finish().await;
}

/// Many updates or many bytes ask for a snapshot; a full draft refuses the
/// next update until one comes.
#[tokio::test]
async fn a_big_draft_asks_to_be_compacted() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, g) = (&t.w, t.general.as_slice());
    for i in 1..=d::DRAFT_COMPACT_AFTER + 1 {
        let (saved, _) = update(w, t.ada, g, b"k", 0).await.unwrap();
        assert_eq!(saved.compact, i > d::DRAFT_COMPACT_AFTER, "{i}");
    }
    let compacted = update(w, t.ada, g, b"all of it", 65).await.unwrap().0;
    assert!(!compacted.compact);

    let big = vec![9u8; d::DRAFT_UPDATE_MAX];
    let mut last = 0;
    let full = loop {
        match update(w, t.ada, g, &big, 0).await {
            Ok((saved, _)) => last = saved.seq,
            Err(err) => break err,
        }
    };
    assert_eq!(full, Error::Invalid(d::DRAFT_FULL.into()));
    let (head, _) = fetch(w, t.ada, g, 0).await;
    assert_eq!(head.last_seq, last, "the refused one took no number");
    // A snapshot replacing it all is let in.
    let (snap, _) = update(w, t.ada, g, b"short now", last).await.unwrap();
    assert_eq!(snap.seq, last + 1);
    assert_eq!(fetch(w, t.ada, g, 0).await.1.len(), 1);
    t.world.finish().await;
}
