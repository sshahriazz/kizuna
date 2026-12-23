//! Announcement channels against a real PostgreSQL and SpiceDB, as the
//! workspace tests: who may post is the server's to say.

use std::time::{Duration, Instant};

use kizuna_contract_authz::{Capability, Rule};
use kizuna_contract_conversation as conv;
use kizuna_contract_directory::Kind;
use kizuna_contract_media::CANNOT_ATTACH;
use kizuna_contract_messaging::{self as messaging, scheduled as sch};
use kizuna_module_access::{Level, Who};
use uuid::Uuid;

use super::super::files::tests::Team;
use super::super::moderation::tests::{keyed, say};
use super::super::scheduled::now_ms;
use super::super::tests::{World, join, relay_all, role};
use super::super::{Error, Workspaces};
use super::split;

/// `by` makes public #news in `ws`; its id.
async fn news(w: &Workspaces, by: Uuid, ws: &[u8]) -> Uuid {
    let asked = conv::CreateChannel {
        workspace_id: ws.to_vec(),
        name: "news".into(),
        kind: conv::ChannelKind::Announcement.into(),
        ..Default::default()
    };
    let made = w.create_channel(by, &asked).await.unwrap();
    Uuid::from_slice(&made.value.id).unwrap()
}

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
    let (mut told, reading) = w.posts_in(bo, &news.value, &news.audience).await;
    told.sort();
    let mut posters = vec![ada, bo, mei];
    posters.sort();
    assert_eq!(told, posters);
    assert_eq!(reading, [dee], "the event tells her she can't post");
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
    assert_eq!(
        w.posts_in(bo, &news.value, &news.audience).await,
        (vec![bo], vec![dee])
    );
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

/// Someone trusted with everyone's messages until a time posts in a new
/// announcement channel until then, not for good; someone whose time is
/// over doesn't. Nor does managing every channel once let them.
#[tokio::test]
async fn a_right_that_ends_gives_no_right_to_post_after_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let [ada, bo, soon, over, managed] = [(); 5].map(|()| Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    join(&w, &access, &made, &[bo, soon, over, managed]).await;
    let store = access.store();
    let ends = now_ms() + 3_600_000;
    for (who, capability) in [
        (soon, Capability::ManageMessages),
        (over, Capability::ManageMessages),
        (managed, Capability::ManageChannels),
    ] {
        store
            .grant(ws, capability, Who::Person(who), Some(ends), Some(ada))
            .await
            .unwrap();
    }
    sqlx::query(
        "UPDATE access.workspace_grants SET until = now() - interval '1 minute'
         WHERE subject_id = ANY($1)",
    )
    .bind(vec![over, managed])
    .execute(&world.pool)
    .await
    .unwrap();

    let channel = news(&w, bo, &made.id).await;
    let list = store.access_list(channel).await.unwrap();
    let of = |who: Uuid| {
        let entry = list.iter().find(|e| e.who == Who::Person(who));
        entry.map(|e| (e.level, e.until_ms))
    };
    let posting = store
        .posting_among(ws, channel, &[bo, soon, over, managed])
        .await
        .unwrap();
    let mut told: Vec<&str> = [
        (bo, "bo"),
        (soon, "soon"),
        (over, "over"),
        (managed, "managed"),
    ]
    .into_iter()
    .filter_map(|(who, name)| posting.contains(&who).then_some(name))
    .collect();
    told.sort_unstable();
    assert_eq!(
        (of(soon), of(over), told),
        (Some((Level::Post, Some(ends))), None, vec!["bo", "soon"]),
        "(until the same end, not on the list, who hears they may post)"
    );
    world.finish().await;
}

/// Everything that would put words or files there is refused, not only a
/// plain message: a thread under a post, a reply in one, a scheduled
/// message, an upload, and an edit of what they said while they could.
#[tokio::test]
async fn a_reader_can_t_get_words_in_by_another_way() {
    let Some(mut t) = Team::new(2).await else {
        return;
    };
    let ws = Uuid::from_slice(&t.workspace).unwrap();
    let channel = news(&t.w, t.ada, &t.workspace).await;
    let store = t.access.store();
    let bo = Who::Person(t.bo);
    store
        .set_access(ws, channel, Rule::Poster, bo, None, Some(t.ada))
        .await
        .unwrap();
    relay_all(&t.access).await;
    let bos = t.w.send_message(t.bo, &say(channel, "Mine")).await.unwrap();
    let adas =
        t.w.send_message(t.ada, &say(channel, "News"))
            .await
            .unwrap();
    let raw = channel.as_bytes().to_vec();
    let thread_of = |id: &[u8]| conv::threads::CreateThread {
        channel_id: raw.clone(),
        message_id: id.to_vec(),
    };
    let (thread, _) =
        t.w.create_thread(t.ada, &thread_of(&adas.message.id))
            .await
            .unwrap();
    let thread = Uuid::from_slice(&thread.id).unwrap();

    // From here on he reads it.
    store
        .remove_access(ws, channel, Rule::Poster, bo)
        .await
        .unwrap();
    relay_all(&t.access).await;
    let refused = |e: Option<Error>| matches!(e, Some(Error::Forbidden(_)));
    assert!(refused(
        t.w.send_message(t.bo, &say(channel, "Hi")).await.err()
    ));
    assert!(refused(
        t.w.send_message(t.bo, &say(thread, "Hi")).await.err()
    ));
    let under = thread_of(&bos.message.id);
    assert!(refused(t.w.create_thread(t.bo, &under).await.err()));
    let words = Some(messaging::Body {
        text: "Later".into(),
        rich: None,
    });
    let later = sch::ScheduleMessage {
        channel_id: raw.clone(),
        body: words.clone(),
        send_at_ms: now_ms() + 120_000,
    };
    assert!(refused(t.w.schedule_message(t.bo, &later).await.err()));
    let edit = messaging::EditMessage {
        channel_id: raw.clone(),
        message_id: bos.message.id.clone(),
        body: words,
    };
    assert!(refused(t.w.edit_message(t.bo, &edit).await.err()));
    t.general.clone_from(&raw);
    assert_eq!(
        t.begin(t.bo, "a.png", 10).await.err(),
        Some(Error::Forbidden(CANNOT_ATTACH))
    );
    // Ada may do each of them.
    t.w.send_message(t.ada, &say(thread, "More")).await.unwrap();
    t.w.schedule_message(t.ada, &later).await.unwrap();
    t.begin(t.ada, "a.png", 10).await.unwrap();
    t.world.finish().await;
}

/// Telling a channel's audience apart costs one look at each person: in a
/// community of 60,000 it is done at once (it was their square).
#[test]
fn telling_a_large_audience_apart_is_quick() {
    let everyone: Vec<Uuid> = (0..60_000).map(Uuid::from_u128).collect();
    let started = Instant::now();
    let (posting, reading) = split(&everyone, &everyone.iter().copied().collect());
    assert_eq!((posting.len(), reading.len()), (60_000, 0));
    let took = started.elapsed();
    assert!(took < Duration::from_secs(2), "took {took:?}");
}
