//! Announcement channels against a real PostgreSQL and SpiceDB, as the
//! workspace tests: who may post is the server's to say.

use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use uuid::Uuid;

use super::super::moderation::tests::{keyed, say};
use super::super::tests::{World, join, relay_all, role};
use super::super::{Error, Workspaces};

async fn sent(w: &Workspaces, who: Uuid, channel: Uuid) -> Result<(), Error> {
    w.send_message_once(who, &say(channel, "News"), None)
        .await
        .map(|_| ())
}

async fn may_post(w: &Workspaces, who: Uuid, ws: &[u8], name: &str) -> Option<bool> {
    let list = w.fetch_channels(who, ws).await.unwrap().channels;
    list.iter().find(|c| c.name == name).map(|c| c.can_post)
}

/// Bo makes #news: he, a moderator and the owner post in it; Dee, a
/// member, sees it and is refused by the server, not only by her app. The
/// event each of them hears says the same.
#[tokio::test]
async fn only_moderators_and_its_maker_post_in_an_announcement_channel() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let [ada, bo, mei, dee] = [(); 4].map(|()| Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo, mei, dee]).await;
    let moderators = role(&world, ws, "Moderator").await;
    access
        .store()
        .assign_role(ws, mei, moderators, None, Some(ada))
        .await
        .unwrap();
    relay_all(&access).await;

    let news = w
        .create_channel(
            bo,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "news".into(),
                kind: conv::ChannelKind::Announcement.into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(news.value.kind(), conv::ChannelKind::Announcement);
    assert!(news.value.can_post && !news.value.is_private);
    let mut told = w.posts_in(bo, &news.value, &news.audience).await;
    told.sort();
    let mut posters = vec![ada, bo, mei];
    posters.sort();
    assert_eq!(told, posters, "the event tells Dee she can't post");
    relay_all(&access).await;

    let channel = Uuid::from_slice(&news.value.id).unwrap();
    for who in [mei, dee] {
        let join_it = conv::joining::JoinChannel {
            channel_id: news.value.id.clone(),
        };
        w.join_channel(who, &join_it).await.expect("it is public");
    }
    assert_eq!(may_post(&w, mei, &made.id, "news").await, Some(true));
    assert_eq!(may_post(&w, dee, &made.id, "news").await, Some(false));
    for who in [ada, bo, mei] {
        assert_eq!(sent(&w, who, channel).await, Ok(()));
    }
    assert!(matches!(
        sent(&w, dee, channel).await,
        Err(Error::Forbidden(_))
    ));
    world.finish().await;
}

/// A private one: its people read it, and only its maker posts until they
/// say otherwise.
#[tokio::test]
async fn a_private_announcement_channels_people_only_read_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let [ada, bo, dee, eve] = [(); 4].map(|()| Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    join(&w, &access, &made, &[bo, dee, eve]).await;
    let news = w
        .create_channel(
            bo,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "leads".into(),
                kind: conv::ChannelKind::Announcement.into(),
                private: true,
                member_ids: vec![dee.as_bytes().to_vec()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!((news.value.is_private, news.value.member_count), (true, 2));
    assert_eq!(w.posts_in(bo, &news.value, &news.audience).await, [bo]);
    relay_all(&access).await;
    assert_eq!(may_post(&w, dee, &made.id, "leads").await, Some(false));
    assert_eq!(may_post(&w, eve, &made.id, "leads").await, None, "unseen");
    let channel = Uuid::from_slice(&news.value.id).unwrap();
    assert_eq!(sent(&w, bo, channel).await, Ok(()));
    assert!(matches!(
        sent(&w, dee, channel).await,
        Err(Error::Forbidden(_))
    ));
    world.finish().await;
}
