//! DMs (slice 9.1) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate as readstate;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::Workspaces;
use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::Error;

async fn open(w: &Workspaces, me: Uuid, other: Uuid) -> Result<conv::Dm, Error> {
    w.open_dm(
        me,
        &conv::OpenDm {
            principal_ids: vec![bytes(other)],
        },
    )
    .await
}

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> super::super::Posted {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
}

async fn list(w: &Workspaces, who: Uuid, query: &str) -> Vec<conv::Dm> {
    w.fetch_dms(
        who,
        &conv::FetchDms {
            query: query.into(),
            ..conv::FetchDms::default()
        },
    )
    .await
    .unwrap()
    .dms
}

/// A DM opens once per pair with someone you share a workspace with; its
/// messages are the two people's alone, every one counts for the other,
/// and the list shows it newest first (to the other person once it has a
/// message).
#[tokio::test]
async fn a_dm_is_two_peoples_and_opens_once() {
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
    let (ada, bo, cy, stranger) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    join(&w, &access, &made, &[bo, cy]).await;

    // Who: someone you share a workspace with, one person, not yourself.
    assert!(matches!(
        open(&w, ada, stranger).await,
        Err(Error::Forbidden(conv::CANT_DM))
    ));
    assert!(matches!(open(&w, ada, ada).await, Err(Error::Invalid(_))));
    assert!(matches!(
        w.open_dm(ada, &conv::OpenDm::default()).await,
        Err(Error::Invalid(_))
    ));

    // Opened once: from either side, the same channel.
    let dm = open(&w, ada, bo).await.unwrap();
    assert_eq!(dm.participant_ids, [bytes(bo)]);
    assert_eq!((dm.last_seq, dm.last_message.is_none()), (0, true));
    relay_all(&access).await;
    let again = open(&w, bo, ada).await.unwrap();
    assert_eq!(again.channel_id, dm.channel_id);
    assert_eq!(again.participant_ids, [bytes(ada)]);

    // Bo doesn't list it until it has a message; Ada, who opened it, does.
    assert_eq!(list(&w, ada, "").await.len(), 1);
    assert!(list(&w, bo, "").await.is_empty());

    // Sent with the personal key; delivered to the two of them; every
    // message counts for the other person.
    let hi = say(&w, ada, &dm.channel_id, "hi bo").await;
    assert_eq!(hi.workspace, None);
    assert_eq!(hi.head.workspace_id, Vec::<u8>::new());
    let personal: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crypto.data_keys
         WHERE scope = 2 AND principal_id = $1 AND workspace_id IS NULL",
    )
    .bind(ada)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(personal, 1, "Ada's personal key");
    assert_eq!(hi.mentioned.len(), 1);
    assert_eq!(
        (hi.mentioned[0].0, hi.mentioned[0].1.mention_count),
        (bo, 1)
    );
    let channel = Uuid::from_slice(&dm.channel_id).unwrap();
    let mut heard = w.listeners(None, channel, &[ada, bo, cy]).await;
    heard.sort_unstable();
    let mut both = vec![ada, bo];
    both.sort_unstable();
    assert_eq!(heard, both, "Cy isn't in it");
    // A mention of someone not in it isn't kept.
    let named = say(
        &w,
        bo,
        &dm.channel_id,
        &format!("ask {}", user_token(cy.as_bytes())),
    )
    .await;
    assert!(named.message.mention_user_ids.is_empty());

    // Cy can neither read nor post.
    let history = w
        .fetch_history(
            cy,
            &messaging::FetchHistory {
                channel_id: dm.channel_id.clone(),
                ..messaging::FetchHistory::default()
            },
        )
        .await;
    assert!(matches!(history, Err(Error::Forbidden(_))));
    let posted = w
        .send_message(
            cy,
            &messaging::SendMessage {
                channel_id: dm.channel_id.clone(),
                body: Some(messaging::Body {
                    text: "me too".into(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            },
        )
        .await;
    assert!(matches!(posted, Err(Error::Forbidden(_))));

    // Bo reads it: the text, in the list with its preview.
    let page = w
        .fetch_history(
            bo,
            &messaging::FetchHistory {
                channel_id: dm.channel_id.clone(),
                ..messaging::FetchHistory::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 2);
    assert_eq!(page.messages[0].body.as_ref().unwrap().text, "hi bo");
    let bos = list(&w, bo, "").await;
    assert_eq!(bos.len(), 1);
    let last = bos[0].last_message.as_ref().unwrap();
    assert!(last.text.starts_with("ask ") && last.author_id == bytes(bo));
    assert_eq!(bos[0].last_seq, 2);

    // Read state: the DM is in the person's states, counted for Ada (Bo's
    // message), and a mark clears it.
    let states = w
        .fetch_read_states(ada, &readstate::FetchReadStates::default())
        .await
        .unwrap();
    let s = states
        .states
        .iter()
        .find(|s| s.channel_id == dm.channel_id)
        .unwrap();
    assert!(s.workspace_id.is_empty());
    assert_eq!(s.mention_count, 1);
    let moved = w
        .mark_read(
            ada,
            &readstate::MarkRead {
                marks: vec![readstate::ReadMark {
                    channel_id: dm.channel_id.clone(),
                    seq: 2,
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(moved.states[0].mention_count, 0);

    // A second DM, newer: first in the list; paged with a cursor; filtered
    // by name.
    let with_cy = open(&w, ada, cy).await.unwrap();
    relay_all(&access).await;
    say(&w, cy, &with_cy.channel_id, "hello").await;
    let all = list(&w, ada, "").await;
    assert_eq!(
        all.iter().map(|d| d.channel_id.clone()).collect::<Vec<_>>(),
        [with_cy.channel_id.clone(), dm.channel_id.clone()]
    );
    let first = w
        .fetch_dms(
            ada,
            &conv::FetchDms {
                limit: 1,
                ..conv::FetchDms::default()
            },
        )
        .await
        .unwrap();
    assert!(first.more);
    let rest = w
        .fetch_dms(
            ada,
            &conv::FetchDms {
                limit: 1,
                after_channel_id: first.dms[0].channel_id.clone(),
                after_activity_ms: first.dms[0].activity_ms,
                ..conv::FetchDms::default()
            },
        )
        .await
        .unwrap();
    assert!(!rest.more);
    assert_eq!(rest.dms[0].channel_id, dm.channel_id);
    assert!(list(&w, ada, "zz").await.is_empty());

    // The reconcile knows DM participants: nothing to repair, nothing
    // taken out.
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert!(report.compared >= 3, "the workspace and both DMs");
    assert_eq!((report.touched, report.deleted), (0, 0));
}
