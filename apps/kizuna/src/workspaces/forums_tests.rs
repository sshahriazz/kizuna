//! Forums (slice 9.5) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::forums::{
    CANT_CHANGE_POST, FetchForumPosts, ForumPosts, ForumSort, ForumTag, NO_MANAGE_FORUM,
    NO_SUCH_FORUM, NO_SUCH_TAG, NOT_A_FORUM, START_A_POST, SetForumTags, TagIds, UpdateForumPost,
    VOTE_EMOJI,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_module_access::Resource;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::send::Posted;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Error, Workspaces};

fn sending(channel: Uuid, text: &str, post: Option<(&str, &[&[u8]])>) -> messaging::SendMessage {
    messaging::SendMessage {
        channel_id: bytes(channel),
        body: Some(messaging::Body {
            text: text.into(),
            rich: None,
        }),
        new_post: post.map(|(title, tags)| messaging::NewForumPost {
            title: title.into(),
            tag_ids: tags.iter().map(|t| t.to_vec()).collect(),
        }),
        ..messaging::SendMessage::default()
    }
}

async fn post(w: &Workspaces, who: Uuid, forum: Uuid, title: &str, tags: &[&[u8]]) -> Posted {
    w.send_message(who, &sending(forum, "the idea", Some((title, tags))))
        .await
        .unwrap()
}

async fn grid(w: &Workspaces, who: Uuid, asked: FetchForumPosts) -> Result<ForumPosts, Error> {
    w.fetch_forum_posts(who, &asked).await
}

fn titles(page: &ForumPosts) -> Vec<&str> {
    page.posts.iter().map(|p| p.title.as_str()).collect()
}

fn tag(name: &str) -> ForumTag {
    ForumTag {
        name: name.into(),
        ..ForumTag::default()
    }
}

/// A forum takes posts (each a thread made by its first message) with
/// its tags; the grid filters by tag ("has any"), sorts four ways with
/// pinned posts first, and pages; who may change what is checked.
#[tokio::test]
async fn a_forum_sorts_and_filters_its_posts() {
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
    let [ada, bo, cy, stranger] = [(); 4].map(|()| Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let ideas = w
        .create_channel(
            ada,
            &conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "ideas".into(),
                kind: conv::ChannelKind::Forum.into(),
                ..conv::CreateChannel::default()
            },
        )
        .await
        .unwrap()
        .value;
    let forum = Uuid::from_slice(&ideas.id).unwrap();
    relay_all(&access).await;

    // Its tags: its manager sets them; others can't.
    let set = |who, tags: Vec<ForumTag>| {
        let w = w.clone();
        async move {
            w.set_forum_tags(
                who,
                &SetForumTags {
                    channel_id: bytes(forum),
                    tags,
                },
            )
            .await
        }
    };
    assert_eq!(
        set(bo, vec![tag("Design")]).await,
        Err(Error::Forbidden(NO_MANAGE_FORUM))
    );
    let (tags, changed, _) = set(ada, vec![tag("Design"), tag("Mobile"), tag("Perf")])
        .await
        .unwrap();
    assert!(changed);
    let [design, mobile, perf] = [0, 1, 2].map(|i| tags.tags[i].id.clone());
    assert!(matches!(
        set(ada, vec![tag("Design"), tag("design")]).await,
        Err(Error::Invalid(_))
    ));

    // A forum takes posts only, and only a forum takes them.
    assert!(matches!(
        w.send_message(bo, &sending(forum, "hi", None)).await,
        Err(Error::Invalid(why)) if why == START_A_POST
    ));
    let later = messaging::scheduled::ScheduleMessage {
        channel_id: bytes(forum),
        body: sending(forum, "later", None).body,
        send_at_ms: super::super::scheduled::now_ms() + 3_600_000,
    };
    assert!(matches!(
        w.schedule_message(bo, &later).await,
        Err(Error::Invalid(why)) if why == START_A_POST
    ));
    assert!(matches!(
        w.send_message(bo, &sending(general, "hi", Some(("Hi", &[])))).await,
        Err(Error::Invalid(why)) if why == NOT_A_FORUM
    ));
    assert!(matches!(
        w.send_message(bo, &sending(forum, "x", Some(("X", &[&bytes(Uuid::now_v7())])))).await,
        Err(Error::Invalid(why)) if why == NO_SUCH_TAG
    ));

    // Three posts; each is its own thread, told to the forum.
    let p1 = post(&w, bo, forum, "Dark mode", &[&design]).await;
    let created = p1.created.as_ref().expect("told to the forum");
    let shown = created.post.as_ref().unwrap();
    assert_eq!((shown.title.as_str(), shown.reply_count), ("Dark mode", 0));
    assert_eq!(shown.first.as_ref().unwrap().text, "the idea");
    assert_ne!(p1.channel, forum);
    assert_eq!(p1.sent().channel_id, bytes(p1.channel));
    let p2 = post(&w, cy, forum, "Offline", &[&mobile, &perf]).await;
    let p3 = post(&w, ada, forum, "Faster search", &[&perf]).await;
    let [t1, t2, t3] = [&p1, &p2, &p3].map(|p| p.channel);
    // Replies in the first; votes on the second's first message.
    for who in [ada, cy] {
        w.send_message(who, &sending(t1, "yes", None))
            .await
            .unwrap();
    }
    for who in [ada, bo] {
        w.add_reaction(
            who,
            &messaging::AddReaction {
                channel_id: bytes(t2),
                message_id: p2.message.id.clone(),
                emoji: VOTE_EMOJI.into(),
            },
        )
        .await
        .unwrap();
    }
    relay_all(&access).await;

    let sorted = |sort: ForumSort, tags: Vec<Vec<u8>>| FetchForumPosts {
        channel_id: bytes(forum),
        sort: sort.into(),
        tag_ids: tags,
        ..FetchForumPosts::default()
    };
    let page = grid(&w, cy, sorted(ForumSort::Activity, vec![]))
        .await
        .unwrap();
    assert_eq!(titles(&page), ["Dark mode", "Faster search", "Offline"]);
    assert_eq!(page.tags.len(), 3);
    assert!(page.next.is_none());
    let first = &page.posts[0];
    assert_eq!(
        (
            first.reply_count,
            first.recent_author_ids.len(),
            first.tag_ids.clone()
        ),
        (2, 3, vec![design.clone()])
    );
    let newest = grid(&w, cy, sorted(ForumSort::Newest, vec![]))
        .await
        .unwrap();
    assert_eq!(titles(&newest), ["Faster search", "Offline", "Dark mode"]);
    let replies = grid(&w, cy, sorted(ForumSort::Replies, vec![]))
        .await
        .unwrap();
    assert_eq!(titles(&replies), ["Dark mode", "Faster search", "Offline"]);
    let votes = grid(&w, cy, sorted(ForumSort::Votes, vec![]))
        .await
        .unwrap();
    assert_eq!(titles(&votes), ["Offline", "Faster search", "Dark mode"]);
    assert_eq!(votes.posts[0].votes, 2);
    assert!(
        votes.posts[0].thread.as_ref().unwrap().following,
        "Cy's own"
    );

    // The tag filter: posts with any of the tags.
    let perf_only = grid(&w, cy, sorted(ForumSort::Newest, vec![perf.clone()]))
        .await
        .unwrap();
    assert_eq!(titles(&perf_only), ["Faster search", "Offline"]);
    let either = grid(
        &w,
        cy,
        sorted(ForumSort::Newest, vec![design.clone(), mobile.clone()]),
    )
    .await
    .unwrap();
    assert_eq!(titles(&either), ["Offline", "Dark mode"]);

    // Pins: by the forum's manager only; pinned posts list first.
    let change = |who, post: Uuid, asked: UpdateForumPost| {
        let w = w.clone();
        async move {
            w.update_forum_post(
                who,
                &UpdateForumPost {
                    post_id: bytes(post),
                    ..asked
                },
            )
            .await
        }
    };
    let pin = UpdateForumPost {
        pinned: Some(true),
        ..UpdateForumPost::default()
    };
    assert_eq!(
        change(bo, t2, pin.clone()).await,
        Err(Error::Forbidden(CANT_CHANGE_POST))
    );
    let (pinned, changed, _) = change(ada, t2, pin.clone()).await.unwrap();
    assert!(changed && pinned.pinned_at_ms > 0);
    assert!(!change(ada, t2, pin).await.unwrap().1, "the same again");
    let page = grid(&w, cy, sorted(ForumSort::Activity, vec![]))
        .await
        .unwrap();
    assert_eq!(titles(&page), ["Offline", "Dark mode", "Faster search"]);

    // A page at a time, after the cursor.
    let one = |after| FetchForumPosts {
        limit: 1,
        after,
        ..sorted(ForumSort::Newest, vec![])
    };
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let page = grid(&w, cy, one(after)).await.unwrap();
        seen.extend(titles(&page).into_iter().map(str::to_owned));
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert_eq!(seen, ["Offline", "Faster search", "Dark mode"]);

    // Its author retitles and retags it; someone else can't.
    let retag = UpdateForumPost {
        title: Some("Dark mode, please".into()),
        tags: Some(TagIds {
            ids: vec![design.clone(), mobile.clone()],
        }),
        ..UpdateForumPost::default()
    };
    assert_eq!(
        change(cy, t1, retag.clone()).await,
        Err(Error::Forbidden(CANT_CHANGE_POST))
    );
    let (now, changed, _) = change(bo, t1, retag).await.unwrap();
    assert!(changed);
    assert_eq!(
        (now.title.as_str(), now.tag_ids.len()),
        ("Dark mode, please", 2)
    );

    // A tag taken off the forum comes off its posts.
    let keep: Vec<ForumTag> = tags
        .tags
        .iter()
        .filter(|t| t.id != mobile)
        .cloned()
        .collect();
    set(ada, keep).await.unwrap();
    let page = grid(&w, cy, sorted(ForumSort::Newest, vec![]))
        .await
        .unwrap();
    assert!(page.posts.iter().all(|p| !p.tag_ids.contains(&mobile)));
    assert_eq!(page.tags.len(), 2);

    // A post has the forum's permissions; strangers see nothing.
    let on_post = access
        .authorizer()
        .decide(
            cy,
            Resource::Channel {
                workspace: Some(ws),
                channel: t3,
            },
        )
        .await;
    assert!(on_post.allows(ChannelPermission::Post));
    assert_eq!(
        grid(&w, stranger, sorted(ForumSort::Activity, vec![])).await,
        Err(Error::NotFound(NO_SUCH_FORUM.into()))
    );
    let report = access.reconcile(&w.facts()).await.unwrap();
    assert_eq!(report.fixed(), 0);
    world.finish().await;
}
