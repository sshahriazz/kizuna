//! Edit and delete (slice 7.1) against a real PostgreSQL: revisions under
//! concurrency, tombstones, and resync.
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

mod common;

use common::{TestDb, post};
use kizuna_module_messaging::{
    Anchor, Cursor, Edit, Edited, Error, Mentions, Messaging, Reaction, Since, Stored, migrate,
};
use sqlx::PgPool;
use uuid::Uuid;

/// Edits `(channel, message)` as `editor` to `body` in a transaction of
/// its own.
async fn edit(
    pool: &PgPool,
    (channel, message): (Uuid, Uuid),
    editor: Uuid,
    body: &[u8],
    mentions: &Mentions,
) -> Result<Edited, Error> {
    let mut tx = pool.begin().await.unwrap();
    let done = Messaging::edit(
        &mut tx,
        &Edit {
            channel,
            message,
            editor,
            mentions,
            key_id: Uuid::now_v7(),
            body_ct: body,
            body_nonce: &[1; 12],
        },
    )
    .await?;
    tx.commit().await.unwrap();
    Ok(done)
}

async fn stored(m: &Messaging, channel: Uuid, id: Uuid) -> Stored {
    m.quoted(&[(channel, id)]).await.unwrap().pop().unwrap()
}

/// Twenty edits of one message at once: each takes its own seq, the
/// revisions are numbered 1 to 20 with no gaps, the first holds the words
/// as sent, and every body written is either a revision or the current
/// one. An edit is never unread. Only the author edits; a message not
/// there isn't edited. Revisions come newest first, a page at a time.
#[tokio::test]
async fn concurrent_edits_number_revisions_without_gaps() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (msg, seq) = post(&db.pool, channel, ws, b"hello").await;
    let m = Messaging::new(db.pool.clone());
    let author = stored(&m, channel, msg).await.author_id;
    let at = (channel, msg);
    let tasks: Vec<_> = (0..20)
        .map(|i| {
            let pool = db.pool.clone();
            tokio::spawn(async move {
                let body = format!("v{i}").into_bytes();
                edit(&pool, at, author, &body, &Mentions::default()).await
            })
        })
        .collect();
    let mut seqs = Vec::new();
    for t in tasks {
        let done = t.await.unwrap().unwrap();
        assert_eq!(done.workspace, Some(ws));
        seqs.push(done.seq);
    }
    seqs.sort_unstable();
    assert_eq!(seqs, ((seq + 1)..=(seq + 20)).collect::<Vec<_>>());

    let all = m.revisions(at, None, 100).await.unwrap();
    let numbers: Vec<i32> = all.iter().map(|r| r.revision).collect();
    assert_eq!(numbers, (1..=20).rev().collect::<Vec<_>>());
    assert_eq!(all.last().unwrap().body_ct, b"hello");
    assert!(all.iter().all(|r| r.editor == author));
    let now = stored(&m, channel, msg).await;
    let mut bodies: Vec<Vec<u8>> = all.iter().map(|r| r.body_ct.clone()).collect();
    bodies.push(now.body_ct.clone());
    bodies.sort();
    let mut want: Vec<Vec<u8>> = (0..20).map(|i| format!("v{i}").into_bytes()).collect();
    want.push(b"hello".to_vec());
    want.sort();
    assert_eq!(bodies, want);
    assert!(now.edited_at_ms.is_some() && !now.deleted);
    let head = m.head(channel).await.unwrap().unwrap();
    assert_eq!(
        (head.last_seq, head.last_message_seq, head.message_count),
        (seq + 20, seq, 1),
        "an edit isn't a message"
    );

    // A page at a time, newest first.
    let first = m.revisions(at, None, 5).await.unwrap();
    assert_eq!(first.first().unwrap().revision, 20);
    let next = m.revisions(at, Some(first[4].revision), 100).await.unwrap();
    assert_eq!(next.len(), 15);
    assert_eq!(next[0].revision, 15);

    // Someone else, or a message not there.
    assert_eq!(
        edit(&db.pool, at, Uuid::now_v7(), b"x", &Mentions::default()).await,
        Err(Error::NotTheAuthor)
    );
    assert_eq!(
        edit(
            &db.pool,
            (channel, Uuid::now_v7()),
            author,
            b"x",
            &Mentions::default()
        )
        .await,
        Err(Error::NoSuchMessage)
    );
    db.drop().await;
}

/// An edit that mentions @channel moves the head's broad mention seq to
/// the message (counted on read), never past it.
#[tokio::test]
async fn an_edit_with_a_broad_mention_is_counted_where_it_is() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (msg, seq) = post(&db.pool, channel, ws, b"hello").await;
    post(&db.pool, channel, ws, b"later").await;
    let m = Messaging::new(db.pool.clone());
    let author = stored(&m, channel, msg).await.author_id;
    let everyone = Mentions {
        everyone: true,
        ..Mentions::default()
    };
    edit(&db.pool, (channel, msg), author, b"@channel", &everyone)
        .await
        .unwrap();
    assert_eq!(m.last_broad_mention(channel).await.unwrap(), Some(seq));
    assert!(stored(&m, channel, msg).await.mentions.everyone);
    db.drop().await;
}

/// A delete empties the message to a tombstone in its place: no words,
/// reactions or files, no revisions left; the head counts it out without
/// moving unread. Again is nothing; it can't be edited, reacted to or
/// replied to after. Resync carries the tombstone once.
#[tokio::test]
async fn a_delete_leaves_a_tombstone_and_resync_carries_it() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (msg, seq) = post(&db.pool, channel, ws, b"hello").await;
    let (_, later) = post(&db.pool, channel, ws, b"later").await;
    let m = Messaging::new(db.pool.clone());
    let author = stored(&m, channel, msg).await.author_id;
    let at = (channel, msg);
    edit(&db.pool, at, author, b"hello!", &Mentions::default())
        .await
        .unwrap();
    let ada = Uuid::now_v7();
    let mut tx = db.pool.begin().await.unwrap();
    Messaging::react(
        &mut tx,
        Reaction {
            channel,
            message: msg,
            emoji: "👍",
            principal: ada,
        },
        true,
        20,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let before = m.head(channel).await.unwrap().unwrap();

    let mut tx = db.pool.begin().await.unwrap();
    let gone = Messaging::delete(&mut tx, at).await.unwrap().unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        (gone.seq, gone.message_seq, gone.author, gone.workspace),
        (before.last_seq + 1, seq, author, Some(ws))
    );
    let head = m.head(channel).await.unwrap().unwrap();
    assert_eq!(
        (head.last_message_seq, head.message_count),
        (later, before.message_count - 1)
    );

    let tomb = stored(&m, channel, msg).await;
    assert!(tomb.deleted && tomb.body_ct.is_empty());
    assert!(tomb.reactions.is_empty() && tomb.attachments.is_empty());
    assert_eq!(tomb.seq, seq, "in its place");
    assert!(m.revisions(at, None, 10).await.unwrap().is_empty());
    assert!(m.mine(ada, &[msg]).await.unwrap().is_empty());

    // Again: nothing, no seq.
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(Messaging::delete(&mut tx, at).await.unwrap(), None);
    tx.commit().await.unwrap();
    assert_eq!(m.head(channel).await.unwrap().unwrap().last_seq, gone.seq);
    // Nothing more to do with it.
    assert_eq!(
        edit(&db.pool, at, author, b"back", &Mentions::default()).await,
        Err(Error::NoSuchMessage)
    );
    let mut tx = db.pool.begin().await.unwrap();
    let reacted = Messaging::react(
        &mut tx,
        Reaction {
            channel,
            message: msg,
            emoji: "🎉",
            principal: ada,
        },
        true,
        20,
    )
    .await;
    assert_eq!(reacted, Err(Error::NoSuchMessage));
    drop(tx);

    // Resync from after the second message: the tombstone, once, as it
    // is now (edited, reacted and deleted since).
    let deltas = m
        .deltas(
            &[Cursor {
                channel,
                after: later,
                open: true,
            }],
            100,
        )
        .await
        .unwrap();
    let Some(Since::Messages { created, updated }) = &deltas[0].since else {
        panic!("a delta")
    };
    assert!(created.is_empty());
    assert_eq!(updated.len(), 1);
    assert!(updated[0].deleted && updated[0].id == msg);
    // A page shows it in its place.
    let page = m.page(channel, Anchor::Latest, 10).await.unwrap().unwrap();
    assert_eq!(page.messages.len(), 2);
    assert!(page.messages[0].deleted);
    db.drop().await;
}
