//! Slow mode, automod and held messages (slice 10.4) against a real
//! PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_access::moderation as contract;
use kizuna_contract_conversation::settings as conv;
use kizuna_contract_directory::Kind;
use kizuna_contract_messaging::held as h;
use uuid::Uuid;

use super::super::moderation::tests::{keyed, say};
use super::super::send::Sent;
use super::super::tests::{World, join, relay_all};
use super::super::{Error, Workspaces};

async fn send(w: &Workspaces, who: Uuid, channel: Uuid, text: &str) -> Result<Sent, Error> {
    w.send_message_once(who, &say(channel, text), None).await
}

fn slow(channel: Uuid, seconds: u32) -> conv::UpdateChannel {
    conv::UpdateChannel {
        channel_id: channel.as_bytes().to_vec(),
        slowmode_seconds: Some(seconds),
        ..conv::UpdateChannel::default()
    }
}

fn rules(ws: Uuid) -> contract::FetchAutomodRules {
    contract::FetchAutomodRules {
        workspace_id: ws.as_bytes().to_vec(),
    }
}

/// Slow mode: set by moderators from the offered choices; a member waits
/// between messages and is told how long; the owner isn't slowed.
#[tokio::test]
async fn slow_mode_spaces_out_members_messages() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, mei) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei]).await;

    assert_eq!(
        w.update_channel(mei, &slow(general, 30)).await.map(|_| ()),
        Err(Error::Forbidden(conv::NO_SLOWMODE))
    );
    assert_eq!(
        w.update_channel(ada, &slow(general, 7)).await.map(|_| ()),
        Err(Error::Invalid(conv::BAD_SLOWMODE.into()))
    );
    let set = w.update_channel(ada, &slow(general, 30)).await.unwrap();
    assert_eq!(set.value.slowmode_seconds, 30);
    assert!(!set.told.is_empty(), "members hear it");
    let list = w.fetch_channels(mei, &made.id).await.unwrap();
    assert_eq!(list.channels[0].slowmode_seconds, 30);

    let Sent::New(first) = send(&w, mei, general, "one").await.unwrap() else {
        panic!("sent");
    };
    assert!(first.next_post_at_ms > 0);
    let details = w
        .fetch_channel_details(
            mei,
            &kizuna_contract_conversation::details::FetchChannelDetails {
                channel_id: general.as_bytes().to_vec(),
            },
        )
        .await
        .unwrap();
    assert!(
        (details.next_post_at_ms - first.next_post_at_ms).abs() < 2_000,
        "the details say when, too"
    );
    match send(&w, mei, general, "two").await {
        Err(Error::Slowed(why, after)) => {
            assert_eq!(why, h::SLOWED);
            assert!((1..=30_000).contains(&after), "{after}");
        }
        other => panic!("{other:?}"),
    }
    for text in ["a", "b"] {
        let Sent::New(mine) = send(&w, ada, general, text).await.unwrap() else {
            panic!("sent");
        };
        assert_eq!(mine.next_post_at_ms, 0, "the owner isn't slowed");
    }
    w.update_channel(ada, &slow(general, 0)).await.unwrap();
    assert!(matches!(
        send(&w, mei, general, "free").await,
        Ok(Sent::New(_))
    ));
    world.finish().await;
}

/// Slow mode holds under concurrent sends (follow-up 2026-12-08): of
/// several sends at once from one member, all past the cheap check, only
/// one is posted; the rest are refused with a wait.
#[tokio::test]
async fn slow_mode_lets_one_of_concurrent_sends_through() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, mei) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Studio", Kind::Team).await.unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei]).await;
    w.update_channel(ada, &slow(general, 30)).await.unwrap();

    let texts = ["one", "two", "three", "four"];
    let all = futures_util::future::join_all(texts.iter().map(|t| send(&w, mei, general, t))).await;
    let posted = all.iter().filter(|r| matches!(r, Ok(Sent::New(_)))).count();
    let slowed = all
        .iter()
        .filter(|r| matches!(r, Err(Error::Slowed(why, _)) if *why == h::SLOWED))
        .count();
    assert_eq!((posted, slowed), (1, texts.len() - 1), "{all:?}");
    let mine: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM messaging.messages
         WHERE author_id = $1 AND channel_id = $2 AND kind IN (0, 1)",
    )
    .bind(mei)
    .bind(general)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(mine, 1, "one stored");
    world.finish().await;
}

/// A community blocks links from new members by default; a listed word
/// holds the message until a moderator approves (posted then, once) or
/// rejects it.
#[tokio::test]
async fn automod_blocks_new_members_links_and_holds_listed_words() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = keyed(&world, &access);
    let (ada, mei) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w.create(ada, "Book club", Kind::Community).await.unwrap();
    let ws = Uuid::from_slice(&made.id).unwrap();
    let general = Uuid::from_slice(&made.default_channel.as_ref().unwrap().id).unwrap();
    join(&w, &access, &made, &[mei]).await;

    // The defaults, read by moderators only.
    assert_eq!(
        w.fetch_automod_rules(mei, &rules(ws)).await,
        Err(Error::Forbidden(contract::NO_AUTOMOD))
    );
    let now = w.fetch_automod_rules(ada, &rules(ws)).await.unwrap();
    assert!(now.block_links_from_new_members && !now.word_filter_enabled);
    assert_eq!(now.new_member_minutes, contract::NEW_MEMBER_MINUTES_DEFAULT);

    // Mei just joined: no links yet. Ada's go.
    assert_eq!(
        send(&w, mei, general, "see https://example.com")
            .await
            .map(|_| ()),
        Err(Error::Forbidden(contract::NO_LINKS_YET))
    );
    assert!(matches!(
        send(&w, ada, general, "see https://example.com").await,
        Ok(Sent::New(_))
    ));

    // Ada lists a word.
    let update = contract::UpdateAutomod {
        workspace_id: ws.as_bytes().to_vec(),
        block_links_from_new_members: Some(false),
        word_filter_enabled: Some(true),
        set_words: true,
        words: vec!["Spam".into()],
        ..contract::UpdateAutomod::default()
    };
    assert_eq!(
        w.update_automod(mei, &update).await,
        Err(Error::Forbidden(contract::NO_AUTOMOD))
    );
    let (now, changed) = w.update_automod(ada, &update).await.unwrap();
    assert!(changed && now.word_filter_enabled && !now.block_links_from_new_members);
    assert_eq!(now.words, ["spam"]);
    assert!(!w.update_automod(ada, &update).await.unwrap().1);
    assert!(matches!(
        send(&w, mei, general, "see https://example.com").await,
        Ok(Sent::New(_))
    ));

    // Mei's message with it is held.
    let Sent::Held(held) = send(&w, mei, general, "total SPAM here").await.unwrap() else {
        panic!("held");
    };
    assert!(held.held && held.seq == 0);
    let _ = send(&w, mei, general, "more spam").await.unwrap();
    let fetch = h::FetchHeldMessages {
        workspace_id: ws.as_bytes().to_vec(),
        ..h::FetchHeldMessages::default()
    };
    assert_eq!(
        w.fetch_held_messages(mei, &fetch).await,
        Err(Error::Forbidden(h::NO_REVIEW))
    );
    let queue = w.fetch_held_messages(ada, &fetch).await.unwrap();
    assert_eq!((queue.total, queue.held.len()), (2, 2));
    assert_eq!(queue.held[0].id, held.id);
    assert_eq!(queue.held[0].matched, "spam");
    assert_eq!(
        queue.held[0].body.as_ref().map(|b| b.text.as_str()),
        Some("total SPAM here")
    );

    // Approved: posted as Mei's, once.
    let review = |id: &[u8], approve| h::ReviewHeldMessage {
        id: id.to_vec(),
        approve,
        reason: String::new(),
    };
    assert_eq!(
        w.review_held_message(mei, &review(&held.id, true)).await,
        Err(Error::Forbidden(h::NO_REVIEW))
    );
    let approved = w
        .review_held_message(ada, &review(&held.id, true))
        .await
        .unwrap();
    let posted = approved.posted.as_ref().unwrap();
    assert_eq!(posted.message.author_id, mei.as_bytes());
    assert_eq!(approved.held.status(), h::HeldStatus::Approved);
    assert_eq!(approved.held.message_id, posted.message.id);
    assert_eq!(
        w.review_held_message(ada, &review(&held.id, true))
            .await
            .map(|_| ()),
        Err(Error::Invalid(h::REVIEWED_ALREADY.into()))
    );

    // Rejected: its words are dropped.
    let other = queue.held[1].id.clone();
    let rejected = w
        .review_held_message(ada, &review(&other, false))
        .await
        .unwrap();
    assert!(rejected.posted.is_none());
    assert_eq!(rejected.held.status(), h::HeldStatus::Rejected);
    let left = w.fetch_held_messages(ada, &fetch).await.unwrap();
    assert_eq!(left.total, 0);
    relay_all(&access).await;
    world.finish().await;
}
