//! The inbox (slice 13.1) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate::{self as contract, NotificationKind as K};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use kizuna_module_readstate::{NotificationKind, ReadStates, notifications::New};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, service};
use super::super::{Error, Posted, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str, reply_to: &[u8]) -> Posted {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: reply_to.to_vec(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
}

async fn react(w: &Workspaces, who: Uuid, channel: &[u8], message: &[u8], add: bool) {
    let (channel_id, message_id) = (channel.to_vec(), message.to_vec());
    let emoji = "🎉".to_owned();
    if add {
        let asked = messaging::AddReaction {
            channel_id,
            message_id,
            emoji,
        };
        w.add_reaction(who, &asked).await.unwrap();
    } else {
        let asked = messaging::RemoveReaction {
            channel_id,
            message_id,
            emoji,
        };
        w.remove_reaction(who, &asked).await.unwrap();
    }
}

async fn inbox(w: &Workspaces, who: Uuid, kind: K) -> contract::Notifications {
    w.fetch_notifications(
        who,
        &contract::FetchNotifications {
            kind: kind.into(),
            ..contract::FetchNotifications::default()
        },
    )
    .await
    .unwrap()
}

fn counts(n: &contract::Notifications) -> (u32, u32, u32, u32) {
    let c = n.unread.unwrap_or_default();
    (c.all, c.mentions, c.replies, c.reactions)
}

async fn set_read(
    w: &Workspaces,
    who: Uuid,
    asked: contract::SetNotificationsRead,
) -> Result<(u32, u32, u32, u32), Error> {
    let updated = w.set_notifications_read(who, &asked).await?;
    let c = updated.unread.unwrap_or_default();
    Ok((c.all, c.mentions, c.replies, c.reactions))
}

/// A mention, a reply and a reaction each tell the person once (never the
/// author), with the message's text; a reaction taken back takes its
/// notification; the inbox lists by tab with counts, only for channels the
/// person can see; read and unread by id, conversation or all.
#[tokio::test]
async fn mentions_replies_and_reactions_reach_the_inbox() {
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
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at_ada = user_token(ada.as_bytes());

    // Ada writes; Bo mentions her; Cy replies to her; Bo replies to her
    // and mentions her too (one notification, a mention); Ada mentions
    // herself (none).
    let hers = say(&w, ada, &general, "Ship it?", &[]).await;
    assert!(hers.told.is_empty());
    let mention = say(&w, bo, &general, &format!("{at_ada} look"), &[]).await;
    assert_eq!(mention.told.len(), 1);
    let (who, told) = &mention.told[0];
    assert_eq!(
        (*who, told.kind(), told.text.as_str()),
        (
            ada,
            K::Mention,
            mention.message.body.as_ref().unwrap().text.as_str()
        )
    );
    let reply = say(&w, cy, &general, "Shipped.", &hers.message.id).await;
    assert_eq!(reply.told[0].1.kind(), K::Reply);
    let both = say(&w, bo, &general, &format!("{at_ada} yes"), &hers.message.id).await;
    assert_eq!(both.told.len(), 1);
    assert_eq!(both.told[0].1.kind(), K::Mention);
    assert!(
        say(&w, ada, &general, &format!("{at_ada} me"), &[])
            .await
            .told
            .is_empty()
    );

    // Bo reacts to her message: told; Ada's own reaction: not.
    react(&w, bo, &general, &hers.message.id, true).await;
    react(&w, ada, &general, &hers.message.id, true).await;
    let all = inbox(&w, ada, K::Unspecified).await;
    let kinds: Vec<K> = all.notifications.iter().map(|n| n.kind()).collect();
    assert_eq!(kinds, [K::Reaction, K::Mention, K::Reply, K::Mention]);
    let reaction = &all.notifications[0];
    assert_eq!(
        (
            reaction.emoji.as_str(),
            reaction.text.as_str(),
            reaction.actor_id.clone()
        ),
        ("🎉", "Ship it?", bytes(bo))
    );
    assert!(!reaction.unreadable && !reaction.read);
    assert_eq!(counts(&all), (4, 2, 1, 1));
    assert_eq!(inbox(&w, ada, K::Reply).await.notifications.len(), 1);

    // Taken back: gone, and counted no more.
    react(&w, bo, &general, &hers.message.id, false).await;
    let after = inbox(&w, ada, K::Unspecified).await;
    assert_eq!(counts(&after), (3, 2, 1, 0));

    // A page at a time.
    let first = w
        .fetch_notifications(
            ada,
            &contract::FetchNotifications {
                limit: 2,
                ..contract::FetchNotifications::default()
            },
        )
        .await
        .unwrap();
    assert!(first.more && first.notifications.len() == 2);
    let rest = w
        .fetch_notifications(
            ada,
            &contract::FetchNotifications {
                limit: 2,
                before_id: first.notifications[1].id.clone(),
                ..contract::FetchNotifications::default()
            },
        )
        .await
        .unwrap();
    assert!(!rest.more && rest.notifications.len() == 1);

    // One in a channel Ada can't see: neither listed nor counted.
    let mut tx = world.pool.begin().await.unwrap();
    ReadStates::notify_in(
        &mut tx,
        &[New {
            principal: ada,
            kind: NotificationKind::Mention,
            workspace: None,
            channel: Uuid::now_v7(),
            message: Uuid::now_v7(),
            actor: bo,
            emoji: None,
        }],
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let hidden = inbox(&w, ada, K::Unspecified).await;
    assert_eq!(
        (hidden.notifications.len(), counts(&hidden)),
        (3, (3, 2, 1, 0))
    );

    // Read: one; back to unread; the conversation; all. One target only.
    let one = after.notifications[0].id.clone();
    let read_one = contract::SetNotificationsRead {
        ids: vec![one.clone()],
        read: true,
        ..Default::default()
    };
    assert_eq!(set_read(&w, ada, read_one).await.unwrap(), (2, 1, 1, 0));
    let unread_one = contract::SetNotificationsRead {
        ids: vec![one],
        read: false,
        ..Default::default()
    };
    assert_eq!(set_read(&w, ada, unread_one).await.unwrap().0, 3);
    let conversation = contract::SetNotificationsRead {
        channel_id: general.clone(),
        read: true,
        ..Default::default()
    };
    assert_eq!(set_read(&w, ada, conversation).await.unwrap(), (0, 0, 0, 0));
    assert!(
        inbox(&w, ada, K::Unspecified)
            .await
            .notifications
            .iter()
            .all(|n| n.read)
    );
    let everything = contract::SetNotificationsRead {
        all: true,
        read: false,
        ..Default::default()
    };
    assert_eq!(set_read(&w, ada, everything).await.unwrap().0, 3);
    for bad in [
        contract::SetNotificationsRead::default(),
        contract::SetNotificationsRead {
            all: true,
            channel_id: general.clone(),
            ..Default::default()
        },
        contract::SetNotificationsRead {
            ids: vec![vec![1; 3]],
            ..Default::default()
        },
    ] {
        assert!(matches!(
            set_read(&w, ada, bad).await,
            Err(Error::Invalid(_))
        ));
    }
    world.finish().await;
}
