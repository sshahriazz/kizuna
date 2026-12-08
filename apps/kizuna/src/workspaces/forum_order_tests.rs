//! A forum's stored sort keys (follow-up to 9.5) against a real
//! PostgreSQL and SpiceDB, as the workspace tests: the transactions that
//! change a post keep its keys, so the grid's order follows deletes and
//! votes taken back as it follows replies and votes.

use std::sync::Arc;

use kizuna_contract_conversation::forums::{FetchForumPosts, ForumPosts, ForumSort, VOTE_EMOJI};
use kizuna_contract_conversation::{self as conv};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as messaging;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::Workspaces;
use super::super::messages::bytes;
use super::super::send::Posted;
use super::super::tests::{World, relay_all, service};

fn sending(channel: Uuid, post: Option<&str>) -> messaging::SendMessage {
    messaging::SendMessage {
        channel_id: bytes(channel),
        body: Some(messaging::Body {
            text: "words".into(),
            rich: None,
        }),
        new_post: post.map(|title| messaging::NewForumPost {
            title: title.into(),
            tag_ids: Vec::new(),
        }),
        ..messaging::SendMessage::default()
    }
}

async fn send(w: &Workspaces, who: Uuid, channel: Uuid, post: Option<&str>) -> Posted {
    w.send_message(who, &sending(channel, post)).await.unwrap()
}

async fn titles(w: &Workspaces, who: Uuid, forum: Uuid, sort: ForumSort) -> Vec<String> {
    let page: ForumPosts = w
        .fetch_forum_posts(
            who,
            &FetchForumPosts {
                channel_id: bytes(forum),
                sort: sort.into(),
                ..FetchForumPosts::default()
            },
        )
        .await
        .unwrap();
    page.posts.into_iter().map(|p| p.title).collect()
}

async fn vote(w: &Workspaces, who: Uuid, post: &Posted, add: bool) {
    let (channel_id, message_id) = (bytes(post.channel), post.message.id.clone());
    if add {
        let asked = messaging::AddReaction {
            channel_id,
            message_id,
            emoji: VOTE_EMOJI.into(),
        };
        w.add_reaction(who, &asked).await.unwrap();
    } else {
        let asked = messaging::RemoveReaction {
            channel_id,
            message_id,
            emoji: VOTE_EMOJI.into(),
        };
        w.remove_reaction(who, &asked).await.unwrap();
    }
}

async fn delete(w: &Workspaces, who: Uuid, sent: &Posted) {
    let asked = messaging::DeleteMessage {
        channel_id: bytes(sent.channel),
        message_id: sent.message.id.clone(),
    };
    w.delete_message(who, &asked).await.unwrap();
}

/// A team's forum, its owner, and the service with keys.
async fn a_forum(world: &World) -> (Workspaces, Uuid, Uuid) {
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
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
    relay_all(&access).await;
    (w, ada, Uuid::from_slice(&ideas.id).unwrap())
}

/// Replies, deletes and votes move a post in the grid's stored orders;
/// a delete never moves its activity back, and the first message's
/// delete takes its votes with it.
#[tokio::test]
async fn a_posts_keys_follow_what_changes_it() {
    let Some(world) = World::new().await else {
        return;
    };
    let (w, ada, forum) = a_forum(&world).await;
    let older = send(&w, ada, forum, Some("Older")).await;
    let newer = send(&w, ada, forum, Some("Newer")).await;
    let sorted = |sort| titles(&w, ada, forum, sort);
    assert_eq!(sorted(ForumSort::Activity).await, ["Newer", "Older"]);

    // Two replies in the older post: it leads by activity and replies.
    let r1 = send(&w, ada, older.channel, None).await;
    let r2 = send(&w, ada, older.channel, None).await;
    assert_eq!(sorted(ForumSort::Activity).await, ["Older", "Newer"]);
    assert_eq!(sorted(ForumSort::Replies).await, ["Older", "Newer"]);
    // Both deleted: no replies left (ties go to the newer id), but the
    // activity stays where it was.
    delete(&w, ada, &r1).await;
    delete(&w, ada, &r2).await;
    assert_eq!(sorted(ForumSort::Replies).await, ["Newer", "Older"]);
    assert_eq!(sorted(ForumSort::Activity).await, ["Older", "Newer"]);

    // A vote on the older post's first message, then taken back.
    vote(&w, ada, &older, true).await;
    assert_eq!(sorted(ForumSort::Votes).await, ["Older", "Newer"]);
    vote(&w, ada, &older, false).await;
    assert_eq!(sorted(ForumSort::Votes).await, ["Newer", "Older"]);
    // A vote on a reply isn't the post's.
    let reply = send(&w, ada, newer.channel, None).await;
    vote(&w, ada, &reply, true).await;
    vote(&w, ada, &older, true).await;
    assert_eq!(sorted(ForumSort::Votes).await, ["Older", "Newer"]);
    // Its first message deleted: its votes go with it.
    delete(&w, ada, &older).await;
    assert_eq!(sorted(ForumSort::Votes).await, ["Newer", "Older"]);
    assert_eq!(sorted(ForumSort::Newest).await, ["Newer", "Older"]);
}

/// The page reads its sort's keyset index in order (no sort, no scan of
/// the forum), and the migration's backfill gives older posts the keys
/// the app would have kept.
#[tokio::test]
async fn a_forum_page_reads_its_index_and_the_backfill_restores_keys() {
    let Some(world) = World::new().await else {
        return;
    };
    let (w, ada, forum) = a_forum(&world).await;
    // Each order but the newest differs from the newest-id tie-break.
    let older = send(&w, ada, forum, Some("Older")).await;
    send(&w, ada, forum, Some("Newer")).await;
    send(&w, ada, older.channel, None).await;
    send(&w, ada, older.channel, None).await;
    vote(&w, ada, &older, true).await;
    let sorts = [
        ForumSort::Activity,
        ForumSort::Newest,
        ForumSort::Replies,
        ForumSort::Votes,
    ];
    let mut kept = Vec::new();
    for sort in sorts {
        kept.push(titles(&w, ada, forum, sort).await);
    }
    assert_eq!(kept[0], ["Older", "Newer"]);
    assert_eq!(kept[1], ["Newer", "Older"]);

    // The plan: the votes order, from its index, without sorting.
    let sql = format!(
        "SELECT t.id FROM conversation.channels t
         WHERE t.parent_id = '{forum}' AND t.kind = 'thread' AND t.root_message_id IS NULL
           AND t.archived_at IS NULL
           AND ((t.pinned_at IS NOT NULL), t.vote_count, t.id)
               < (true, 9223372036854775807, 'ffffffff-ffff-ffff-ffff-ffffffffffff')
         ORDER BY (t.pinned_at IS NOT NULL) DESC, t.vote_count DESC, t.id DESC LIMIT 21"
    );
    let mut tx = world.pool.begin().await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("EXPLAIN {sql}")))
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let plan = plan.join("\n");
    assert!(plan.contains("posts_by_votes"), "{plan}");
    assert!(!plan.contains("Sort"), "no sort: {plan}");

    // The keys scrambled (the older post as if made last), then the
    // migration's backfill: the same orders as the app kept.
    sqlx::query(
        "UPDATE conversation.channels
         SET activity_ms = 0, reply_count = 0, vote_count = 0,
             created_ms = CASE WHEN id = $2 THEN 1 ELSE 0 END
         WHERE parent_id = $1",
    )
    .bind(forum)
    .bind(older.channel)
    .execute(&world.pool)
    .await
    .unwrap();
    let migration =
        include_str!("../../../../modules/conversation/migrations/0007_forum_sort_keys.sql");
    let from = migration.find("UPDATE conversation.channels").unwrap();
    let to = migration.find("-- One per sort").unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(migration[from..to].to_owned()))
        .execute(&world.pool)
        .await
        .unwrap();
    let mut backfilled = Vec::new();
    for sort in sorts {
        backfilled.push(titles(&w, ada, forum, sort).await);
    }
    assert_eq!(backfilled, kept);
}
