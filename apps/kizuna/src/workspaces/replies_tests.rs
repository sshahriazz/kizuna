//! Replies (slice 7.2) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging as contract;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use kizuna_module_messaging::{Kind, Messaging, body_aad};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, service};
use super::super::{Error, Workspaces};
use super::Posted;

fn uuid(b: &[u8]) -> Uuid {
    Uuid::from_slice(b).unwrap()
}

async fn say(
    w: &Workspaces,
    who: Uuid,
    channel: Uuid,
    text: &str,
    reply_to: Vec<u8>,
) -> Result<Posted, Error> {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: bytes(channel),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: reply_to,
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
}

fn text(m: &contract::ChatMessage) -> &str {
    m.body.as_ref().map_or("", |b| b.text.as_str())
}

async fn last_seq(world: &World, channel: Uuid) -> i64 {
    Messaging::new(world.pool.clone())
        .head(channel)
        .await
        .unwrap()
        .map_or(0, |h| h.last_seq)
}

/// A reply is stored as one (kind and AAD), goes out with its original
/// opened, and may answer a system message too; one to a message of
/// another channel, to none, or with a malformed id writes nothing.
#[tokio::test]
async fn a_reply_goes_out_with_its_original_and_only_within_its_channel() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let keys = Keys::new(world.pool.clone(), kek, KeyCacheConfig::default());
    let w = service(&world, &access).with_keys(Some(keys.clone()));
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    let general = uuid(&made.default_channel.as_ref().unwrap().id);
    let list = w.fetch_channels(ada, &made.id).await.unwrap();
    let random = uuid(
        &list
            .channels
            .iter()
            .find(|c| c.name == "random")
            .unwrap()
            .id,
    );

    let question = say(&w, ada, general, "Lunch at noon?", Vec::new())
        .await
        .unwrap();
    assert_eq!(question.message.kind(), contract::MessageKind::Default);
    assert!(question.quoted.is_none() && question.message.reply_to_id.is_empty());

    let answer = say(&w, bo, general, "Yes!", question.message.id.clone())
        .await
        .unwrap();
    assert_eq!(answer.message.kind(), contract::MessageKind::Reply);
    assert_eq!(answer.message.reply_to_id, question.message.id);
    assert_eq!(text(&answer.message), "Yes!");
    let quoted = answer.quoted.as_ref().expect("the original, opened");
    assert_eq!(
        (quoted.id.as_slice(), quoted.seq, text(quoted)),
        (
            question.message.id.as_slice(),
            question.message.seq,
            "Lunch at noon?"
        )
    );

    // Stored as a reply: sealed with the reply kind in its AAD.
    let page = Messaging::new(world.pool.clone())
        .page(general, kizuna_module_messaging::Anchor::Latest, 1)
        .await
        .unwrap()
        .unwrap();
    let row = &page.messages[0];
    assert_eq!(
        (row.kind, row.reply_to),
        (Kind::Reply, Some(uuid(&question.message.id)))
    );
    let key = keys
        .load(&[row.key_id])
        .await
        .unwrap()
        .remove(&row.key_id)
        .unwrap();
    let aad = |kind| body_aad(row.channel_id, row.id, row.author_id, kind, row.key_id);
    assert!(
        key.open(&row.body_ct, &row.body_nonce, &aad(Kind::Reply))
            .is_ok()
    );
    assert!(
        key.open(&row.body_ct, &row.body_nonce, &aad(Kind::Default))
            .is_err(),
        "a reply's kind can't be changed in the row"
    );

    // "Bo joined" (a system message) can be replied to.
    let joined = Messaging::new(world.pool.clone())
        .page(general, kizuna_module_messaging::Anchor::After(0), 1)
        .await
        .unwrap()
        .unwrap()
        .messages
        .remove(0);
    assert_eq!(joined.kind, Kind::System);
    let welcome = say(&w, ada, general, "Welcome, Bo", bytes(joined.id))
        .await
        .unwrap();
    let quoted = welcome.quoted.unwrap();
    assert_eq!(quoted.kind(), contract::MessageKind::System);
    assert!(quoted.system.is_some());

    // Not in the channel, not anywhere, or malformed: nothing written.
    let in_random = say(&w, ada, random, "elsewhere", Vec::new()).await.unwrap();
    let before = last_seq(&world, general).await;
    for missing in [in_random.message.id.clone(), bytes(Uuid::now_v7())] {
        assert_eq!(
            say(&w, bo, general, "lost", missing).await,
            Err(Error::NotFound(contract::NO_SUCH_MESSAGE.into()))
        );
    }
    assert!(matches!(
        say(&w, bo, general, "bad", vec![1, 2, 3]).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(last_seq(&world, general).await, before, "nothing written");
}

/// History and resync carry the originals their replies quote when they
/// fall outside what is returned, each once; an original inside the page
/// isn't repeated.
#[tokio::test]
async fn pages_and_deltas_carry_the_originals_outside_them() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    super::super::tests::relay_all(&access).await;
    let general = uuid(&made.default_channel.as_ref().unwrap().id);

    // seq 1 "old", 2 "filler", 3 reply to 1, 4 "near", 5 reply to 4, 6
    // reply to 1 again.
    let old = say(&w, ada, general, "old", Vec::new()).await.unwrap();
    say(&w, ada, general, "filler", Vec::new()).await.unwrap();
    say(&w, ada, general, "re old", old.message.id.clone())
        .await
        .unwrap();
    let near = say(&w, ada, general, "near", Vec::new()).await.unwrap();
    say(&w, ada, general, "re near", near.message.id.clone())
        .await
        .unwrap();
    say(&w, ada, general, "re old again", old.message.id.clone())
        .await
        .unwrap();

    let page = w
        .fetch_history(
            ada,
            &contract::FetchHistory {
                channel_id: bytes(general),
                anchor: None,
                limit: 3,
            },
        )
        .await
        .unwrap();
    let seqs: Vec<u64> = page.messages.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [4, 5, 6]);
    let quoted: Vec<(u64, &str)> = page.quoted.iter().map(|m| (m.seq, text(m))).collect();
    assert_eq!(quoted, [(1, "old")], "once, and not \"near\" (in the page)");

    let deltas = w
        .fetch_channel_deltas(
            ada,
            &contract::FetchChannelDeltas {
                cursors: vec![contract::ChannelCursor {
                    channel_id: bytes(general),
                    last_seq: 2,
                    open: true,
                }],
            },
        )
        .await
        .unwrap();
    let delta = &deltas.channels[0];
    let seqs: Vec<u64> = delta.messages.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [3, 4, 5, 6]);
    assert_eq!(delta.messages[0].reply_to_id, old.message.id);
    let quoted: Vec<u64> = delta.quoted.iter().map(|m| m.seq).collect();
    assert_eq!(
        quoted,
        [1],
        "\"old\" is outside the delta; \"near\" is in it"
    );
}
