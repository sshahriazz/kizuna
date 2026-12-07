//! Reactions (slice 7.3) against a real PostgreSQL: counts under
//! concurrency, the bound, resync, and who reacted.
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

mod common;

use common::{TestDb, post};
use kizuna_module_messaging::{
    Anchor, Cursor, Error, Messaging, Reacted, Reaction, Since, Stored, migrate,
};
use sqlx::PgPool;
use uuid::Uuid;

/// Adds or removes one reaction in a transaction of its own.
async fn react(
    pool: &PgPool,
    (channel, message): (Uuid, Uuid),
    emoji: &str,
    who: Uuid,
    add: bool,
) -> Result<Option<Reacted>, Error> {
    let mut tx = pool.begin().await.unwrap();
    let done = Messaging::react(
        &mut tx,
        Reaction {
            channel,
            message,
            emoji,
            principal: who,
        },
        add,
        3,
    )
    .await?;
    tx.commit().await.unwrap();
    Ok(done)
}

async fn stored(m: &Messaging, channel: Uuid, id: Uuid) -> Stored {
    let page = m.page(channel, Anchor::Latest, 50).await.unwrap().unwrap();
    page.messages.into_iter().find(|s| s.id == id).unwrap()
}

/// 100 people react at once: every one counts, each change takes its own
/// seq, and taking half away leaves the rest. Twice is nothing; a fourth
/// emoji past the bound (3 here) is refused; the bar keeps the order the
/// emoji first came in; and a message elsewhere isn't found.
#[tokio::test]
async fn concurrent_reactions_count_right_and_take_seqs() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (msg, seq) = post(&db.pool, channel, ws, b"hello").await;
    let at = (channel, msg);
    let people: Vec<Uuid> = (0..100).map(|_| Uuid::now_v7()).collect();
    let tasks: Vec<_> = people
        .iter()
        .map(|p| {
            let (pool, p) = (db.pool.clone(), *p);
            tokio::spawn(async move { react(&pool, at, "👍", p, true).await })
        })
        .collect();
    let mut seqs = Vec::new();
    for t in tasks {
        seqs.push(t.await.unwrap().unwrap().unwrap().seq);
    }
    seqs.sort_unstable();
    assert_eq!(seqs, ((seq + 1)..=(seq + 100)).collect::<Vec<_>>());

    let m = Messaging::new(db.pool.clone());
    assert_eq!(
        stored(&m, channel, msg).await.reactions,
        [("👍".into(), 100)]
    );
    let head = m.head(channel).await.unwrap().unwrap();
    assert_eq!(
        (head.last_seq, head.last_message_seq),
        (seq + 100, seq),
        "a reaction isn't a message"
    );

    // Half take theirs away, at once.
    let tasks: Vec<_> = people[..50]
        .iter()
        .map(|p| {
            let (pool, p) = (db.pool.clone(), *p);
            tokio::spawn(async move { react(&pool, at, "👍", p, false).await })
        })
        .collect();
    for t in tasks {
        assert!(t.await.unwrap().unwrap().is_some());
    }
    assert_eq!(
        stored(&m, channel, msg).await.reactions,
        [("👍".into(), 50)]
    );

    // Twice, or removing what isn't there: nothing, no seq.
    assert_eq!(
        react(&db.pool, at, "👍", people[99], true).await.unwrap(),
        None
    );
    assert_eq!(
        react(&db.pool, at, "👍", people[0], false).await.unwrap(),
        None
    );
    assert_eq!(m.head(channel).await.unwrap().unwrap().last_seq, seq + 150);

    // The order the emoji first came in, whatever their names; the last
    // one off takes the emoji away.
    let ada = Uuid::now_v7();
    react(&db.pool, at, "🎉", ada, true).await.unwrap().unwrap();
    // The order is kept to the millisecond (ties go by name), so the next
    // one comes in a later one.
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    let third = react(&db.pool, at, "❤️", ada, true).await.unwrap().unwrap();
    assert_eq!((third.count, third.workspace), (1, Some(ws)));
    assert_ne!(third.author, ada, "the message's author, not the reactor");
    assert!(matches!(
        react(&db.pool, at, "🔥", ada, true).await,
        Err(Error::TooManyReactions)
    ));
    // An emoji already there still takes another reactor.
    assert_eq!(
        react(&db.pool, at, "🎉", people[0], true)
            .await
            .unwrap()
            .unwrap()
            .count,
        2
    );
    assert_eq!(
        stored(&m, channel, msg).await.reactions,
        [("👍".into(), 50), ("🎉".into(), 2), ("❤️".into(), 1)]
    );
    let gone = react(&db.pool, at, "❤️", ada, false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(gone.count, 0);
    assert_eq!(stored(&m, channel, msg).await.reactions.len(), 2);

    // Mine: what Ada has on which messages, of any channel.
    assert_eq!(m.mine(ada, &[msg]).await.unwrap(), [(msg, "🎉".into())]);
    assert!(m.mine(Uuid::now_v7(), &[msg]).await.unwrap().is_empty());

    // Who reacted, in id order, a page at a time.
    let mut sorted: Vec<Uuid> = people[50..].to_vec();
    sorted.sort_unstable();
    let first = m.reactors(at, "👍", None, 20).await.unwrap();
    assert_eq!(first, sorted[..20]);
    let next = m.reactors(at, "👍", Some(first[19]), 100).await.unwrap();
    assert_eq!(next, sorted[20..]);

    // A message not in the channel.
    assert!(matches!(
        react(&db.pool, (Uuid::now_v7(), msg), "👍", ada, true).await,
        Err(Error::NoSuchMessage)
    ));
    db.drop().await;
}

/// Resync carries a reaction: an older message comes back in `updated`,
/// once however many reactions, as it is now; a message new since the
/// cursor comes only in `created`, with its reactions.
#[tokio::test]
async fn resync_carries_reactions_on_older_messages() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (old, cursor) = post(&db.pool, channel, ws, b"old").await;
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    react(&db.pool, (channel, old), "👍", ada, true)
        .await
        .unwrap();
    react(&db.pool, (channel, old), "👍", bo, true)
        .await
        .unwrap();
    let (new, _) = post(&db.pool, channel, ws, b"new").await;
    react(&db.pool, (channel, new), "🎉", ada, true)
        .await
        .unwrap();

    let m = Messaging::new(db.pool.clone());
    let open = Cursor {
        channel,
        after: cursor,
        open: true,
    };
    let deltas = m.deltas(&[open], 10).await.unwrap();
    let Some(Since::Messages { created, updated }) = &deltas[0].since else {
        panic!("messages: {:?}", deltas[0].since)
    };
    assert_eq!(created.iter().map(|s| s.id).collect::<Vec<_>>(), [new]);
    assert_eq!(created[0].reactions, [("🎉".into(), 1)]);
    assert_eq!(updated.iter().map(|s| s.id).collect::<Vec<_>>(), [old]);
    assert_eq!(updated[0].reactions, [("👍".into(), 2)]);
    assert_eq!(deltas[0].head.last_seq, cursor + 4);

    // Caught up past the reactions: nothing.
    let caught_up = Cursor {
        after: cursor + 4,
        ..open
    };
    assert!(m.deltas(&[caught_up], 10).await.unwrap().is_empty());
    db.drop().await;
}
