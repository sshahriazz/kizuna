//! Mentions (slice 7.4) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, mentions::role_token, mentions::user_token};
use kizuna_module_access::NewRole;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use kizuna_module_messaging::{Mentions, Messaging};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::send::Posted;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: Uuid, text: &str) -> Result<Posted, Error> {
    w.send_message(
        who,
        &contract::SendMessage {
            channel_id: bytes(channel),
            body: Some(contract::Body {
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
}

fn ids(v: &[Vec<u8>]) -> Vec<Uuid> {
    v.iter().map(|b| Uuid::from_slice(b).unwrap()).collect()
}

fn u(id: Uuid) -> String {
    user_token(id.as_bytes())
}

fn r(id: Uuid) -> String {
    role_token(id.as_bytes())
}

fn role(name: &str, position: i32, mentionable: bool) -> NewRole {
    NewRole {
        name: name.into(),
        color: None,
        position,
        hoist: false,
        mentionable,
    }
}

/// In a community, where members lack `mention_everyone`: a member pings
/// people of the workspace and mentionable roles; the owner also pings
/// every role, @here and @channel. The rest is dropped, the message sent.
/// What was kept is stored, delivered and read back the same, and only
/// @channel and roles move the head's `last_broad_mention_seq`.
#[tokio::test]
async fn only_the_mentions_the_sender_may_ping_are_kept() {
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
    let (ada, bo, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Book club", directory::Kind::Community)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    let store = access.store();
    let readers = store
        .create_role(ws, &role("Readers", 1, true))
        .await
        .unwrap();
    let staff = store
        .create_role(ws, &role("Staff", 2, false))
        .await
        .unwrap();
    let base = store.base_role(ws).await.unwrap();
    let elsewhere = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    let foreign = store
        .create_role(
            Uuid::from_slice(&elsewhere.id).unwrap(),
            &role("Theirs", 1, true),
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let heads = Messaging::new(world.pool.clone());
    let broad = || async { heads.last_broad_mention(general).await.unwrap().unwrap() };

    let everything = format!(
        "{} {} {} {} {} {} {} <!here> <!channel> {}",
        u(ada),
        u(stranger),
        r(readers),
        r(staff),
        r(base),
        r(foreign),
        u(ada),
        r(readers),
    );

    // The picker offers @here, @channel and every role only where they
    // ping: the owner everywhere, not a community's member.
    for (who, may) in [(ada, true), (bo, false)] {
        let list = w.fetch_channels(who, &made.id).await.unwrap();
        let general = list.channels.iter().find(|c| c.name == "general").unwrap();
        assert_eq!(general.can_mention_everyone, may);
    }

    // Bo, a member: people of the workspace and mentionable roles only.
    let before = broad().await;
    let by_bo = say(&w, bo, general, &everything).await.unwrap();
    let m = &by_bo.message;
    assert_eq!(ids(&m.mention_user_ids), [ada], "each once; not a stranger");
    assert_eq!(ids(&m.mention_role_ids), [readers]);
    assert!(!m.mention_everyone && !m.mention_here);
    assert_eq!(
        m.body.as_ref().unwrap().text,
        everything,
        "the text is kept as written"
    );
    assert!(broad().await > before, "a role is counted on read");
    assert_eq!(broad().await, i64::try_from(m.seq).unwrap());

    // Ada, the owner: every role of the workspace, @here and @channel.
    let by_ada = say(&w, ada, general, &everything).await.unwrap();
    let m = &by_ada.message;
    assert_eq!(ids(&m.mention_user_ids), [ada]);
    assert_eq!(ids(&m.mention_role_ids), [readers, staff, base]);
    assert!(m.mention_everyone && m.mention_here);

    // People and @here alone aren't counted on read.
    let before = broad().await;
    let here = say(&w, ada, general, &format!("{} <!here>", u(bo)))
        .await
        .unwrap();
    assert_eq!(ids(&here.message.mention_user_ids), [bo]);
    assert!(here.message.mention_here);
    assert_eq!(broad().await, before);

    // No mentions: nothing to read or check.
    let plain = say(&w, bo, general, "a < b > c").await.unwrap();
    assert!(plain.message.mention_user_ids.is_empty() && plain.message.mention_role_ids.is_empty());

    // Too many: refused, nothing written.
    let seq = heads.head(general).await.unwrap().unwrap().last_seq;
    let many: String = (0..=contract::MENTIONS_MAX)
        .map(|_| u(Uuid::now_v7()))
        .collect();
    assert_eq!(
        say(&w, ada, general, &many).await,
        Err(Error::Invalid(contract::TOO_MANY_MENTIONS.into()))
    );
    assert_eq!(heads.head(general).await.unwrap().unwrap().last_seq, seq);

    // Read back as delivered: history and the stored row agree.
    let page = w
        .fetch_history(
            bo,
            &contract::FetchHistory {
                channel_id: bytes(general),
                anchor: None,
                limit: 4,
            },
        )
        .await
        .unwrap();
    let read: Vec<&contract::ChatMessage> = page.messages.iter().collect();
    assert_eq!(*read[0], by_bo.message);
    assert_eq!(*read[1], by_ada.message);
    assert_eq!(*read[2], here.message);
    let row = Messaging::new(world.pool.clone())
        .page(
            general,
            kizuna_module_messaging::Anchor::Around(i64::try_from(by_ada.message.seq).unwrap()),
            1,
        )
        .await
        .unwrap()
        .unwrap()
        .messages
        .remove(0);
    assert_eq!(
        row.mentions,
        Mentions {
            users: vec![ada],
            roles: vec![readers, staff, base],
            everyone: true,
            here: true,
        }
    );
}
