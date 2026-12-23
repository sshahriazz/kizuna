//! A forum's tags against a scripted gateway, the engine on top. The list
//! is set whole, so one made before the connection dropped never goes on
//! the next: it would delete a tag someone else added meanwhile.

use std::time::Duration;

use kizuna_client_core::backend::{
    ChannelId, ForumQuery, ForumTagId, Moment, SessionStart, TagDraft,
};
use kizuna_client_engine::{ConversationIntent, Engine, Intent, Notice, Outcome};
use kizuna_contract_conversation::forums::{
    FETCH_FORUM_POSTS, FORUM_POSTS_TYPE, FORUM_TAGS_UPDATED, ForumPosts, ForumTag, ForumTags,
    SET_FORUM_TAGS,
};
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Any, Body, Event as WireEvent, Message as _, Reply as WireReply};

use super::burst_tests::{adas_engine, asked_for, pump, sent_until_quiet};
use super::resume_tests::{hello, signed_in};
use super::test_gateway::{Server, accept, gateway, write};
use super::*;
use crate::clock::at_now;

const FORUM: [u8; 16] = [0xf0; 16];
const BUG: [u8; 16] = [1; 16];
const URGENT: [u8; 16] = [2; 16];

/// When Save is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    /// The app knows it is offline.
    Offline,
    /// The connection is gone and the app hasn't heard yet.
    Dropped,
    /// It is back, and the app has heard of neither.
    Back,
}

fn tag(id: [u8; 16], name: &str) -> ForumTag {
    ForumTag {
        id: id.to_vec(),
        channel_id: FORUM.to_vec(),
        name: name.to_owned(),
        ..ForumTag::default()
    }
}

/// Answers fetch `req_id` with a page with no posts, and `tags`.
async fn page(ws: &mut Server, req_id: CommandId, tags: Vec<ForumTag>) {
    let posts = ForumPosts {
        tags,
        ..ForumPosts::default()
    };
    let ok = Any {
        type_url: FORUM_POSTS_TYPE.to_owned(),
        value: posts.encode_to_vec(),
    };
    let result = Some(reply::Result::Ok(ok));
    write(ws, Body::Reply(WireReply { req_id, result })).await;
}

/// "Docs" added to the tags as they were before the drop.
fn save(engine: &mut Engine, now: Moment) -> Outcome {
    let tags = vec![
        TagDraft {
            id: Some(ForumTagId::from_bytes(BUG)),
            name: "Bug".to_owned(),
            emoji: String::new(),
        },
        TagDraft {
            id: None,
            name: "Docs".to_owned(),
            emoji: String::new(),
        },
    ];
    let forum = ChannelId::from_bytes(FORUM);
    engine.handle(
        Intent::Conversation(ConversationIntent::SetForumTags { forum, tags }),
        now,
    )
}

/// The app has the forum's tags; the connection drops, Save is pressed
/// (when `saved` says) and someone adds "Urgent"; the next connection
/// starts as `start` says. What the app sends on it.
async fn sent_after(start: SessionStart, saved: Saved) -> Vec<String> {
    let (base, mut conns) = gateway().await;
    let backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_ada".to_owned())).unwrap();
    let handover = backend.handover.clone();
    let news = backend.news().unwrap();
    let mut engine = adas_engine(backend);
    let mut ws = accept(&mut conns).await;
    hello(&mut ws).await;
    write(&mut ws, signed_in(1, SessionStart::New)).await;
    pump(&mut engine, &news, |e| e.status().is_connected()).await;
    let forum = ChannelId::from_bytes(FORUM);
    engine.handle(Intent::OpenChannel { channel: forum }, at_now());
    let query = ForumQuery::first(forum);
    engine.handle(
        Intent::Conversation(ConversationIntent::FetchForumPosts { query }),
        at_now(),
    );
    let asked = asked_for(&mut ws, FETCH_FORUM_POSTS).await;
    page(&mut ws, asked, vec![tag(BUG, "Bug")]).await;
    pump(&mut engine, &news, |e| e.forums().tags_known(forum)).await;
    assert_eq!(engine.can_set_forum_tags(forum), Ok(()), "known");

    drop(ws);
    if saved == Saved::Offline {
        pump(&mut engine, &news, |e| !e.status().is_connected()).await;
        let outcome = save(&mut engine, at_now());
        assert!(matches!(outcome, Outcome::Refused(_)), "{outcome:?}");
    }
    let mut ws = accept(&mut conns).await;
    hello(&mut ws).await;
    let mut asked = None;
    if saved == Saved::Dropped {
        asked = Some(save(&mut engine, at_now()));
    }
    let mut back = signed_in(2, start);
    if let Body::Welcome(w) = &mut back {
        w.replay_last_seq = u64::from(start == SessionStart::Resumed);
    }
    write(&mut ws, back).await;
    if start == SessionStart::Resumed {
        let now = ForumTags {
            channel_id: FORUM.to_vec(),
            tags: vec![tag(BUG, "Bug"), tag(URGENT, "Urgent")],
        };
        let urgent = WireEvent {
            session_seq: 1,
            r#type: FORUM_TAGS_UPDATED.to_owned(),
            payload: now.encode_to_vec(),
            ..WireEvent::default()
        };
        write(&mut ws, Body::Event(urgent)).await;
    }
    if saved == Saved::Back {
        let welcomed = |e: &Event| matches!(e, Event::Welcome(_));
        while !handover.held().iter().any(welcomed) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        asked = Some(save(&mut engine, at_now()));
    }
    // The app was still told it was connected: the answer says it didn't go.
    let heard = pump(&mut engine, &news, |e| {
        e.status().is_connected() && e.forums().query(forum).is_some()
    });
    let mut heard = heard.await;
    if let Some(asked) = asked {
        let Outcome::Sent(id) = asked else {
            panic!("the app couldn't know: {asked:?}")
        };
        let refused = Notice::Replied(id, Err(Refusal::NotConnected.into()));
        heard.extend(engine.poll(at_now()).notices);
        assert!(heard.contains(&refused), "{heard:?}");
    }
    sent_until_quiet(&mut ws, Duration::from_millis(300)).await
}

#[tokio::test]
async fn tags_saved_around_a_drop_never_go_on_the_next_connection() {
    let mut went = Vec::new();
    for start in [
        SessionStart::Resumed,
        SessionStart::Resync,
        SessionStart::New,
    ] {
        for saved in [Saved::Offline, Saved::Dropped, Saved::Back] {
            let sent = sent_after(start, saved).await;
            if sent.iter().any(|kind| kind == SET_FORUM_TAGS) {
                went.push((start, saved));
            }
        }
    }
    assert!(went.is_empty(), "the old list went: {went:?}");
}
