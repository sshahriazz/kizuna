//! Threads on the wire (slice 9.3): a thread starting is told in the
//! channel's order; a reply goes to the thread's subscribers, its head to
//! its followers and its summary to the channel; a copy also sent to the
//! channel is a message there; following tells the other sessions, and
//! the threads inbox (9.4) lists only what is followed. A forum (9.5)
//! hears a new post made by its first message.

use kizuna_contract_conversation::threads::{
    CHANNEL_MEMBER_UPDATED, CREATE_THREAD, CreateThread, FETCH_FOLLOWED_THREADS, FETCH_THREADS,
    FOLLOWED_THREADS_TYPE, FetchFollowedThreads, FetchThreads, FollowedThreads,
    SET_THREAD_FOLLOWING, SetThreadFollowing, THREAD_TYPE, THREADS_TYPE, Thread, ThreadFollowing,
    Threads,
};
use kizuna_contract_conversation::{self as conv, forums};
use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging as messaging;
use kizuna_contract_messaging::threads::{
    THREAD_STARTED, THREAD_UPDATED, ThreadStarted, ThreadUpdated,
};

use super::*;

/// An event as heard: its type and payload.
type Heard = (String, Vec<u8>);

fn say(req_id: u64, channel: &[u8], text: &str, also: bool) -> Frame {
    identity_command(
        req_id,
        messaging::SEND_MESSAGE,
        messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: also,
            new_post: None,
        }
        .encode_to_vec(),
    )
}

/// A command's answer and the `n` events it caused here, in their order
/// (the answer may come before or among them).
async fn answered(ws: &mut Client, n: usize) -> (Vec<u8>, String, Vec<Heard>) {
    let mut answer = None;
    let mut events = Vec::new();
    while answer.is_none() || events.len() < n {
        match next(ws).await {
            Some(Body::Reply(r)) => {
                let Some(reply::Result::Ok(any)) = r.result else {
                    panic!("answered, got {:?}", r.result)
                };
                answer = Some((any.value, any.type_url));
            }
            Some(Body::Event(e)) => events.push((e.r#type, e.payload)),
            Some(Body::Heartbeat(_)) => {}
            other => panic!(
                "a reply and {n} events, got {other:?} after {:?} and {}",
                events.iter().map(|(k, _)| k).collect::<Vec<_>>(),
                answer.is_some()
            ),
        }
    }
    let (value, type_url) = answer.unwrap();
    (value, type_url, events)
}

/// A send's answer and the `n` events it caused here.
async fn sent(ws: &mut Client, n: usize) -> (messaging::MessageSent, Vec<Heard>) {
    let (value, _, events) = answered(ws, n).await;
    (
        messaging::MessageSent::decode(value.as_slice()).unwrap(),
        events,
    )
}

/// A message posted: its message.
fn posted((kind, payload): &Heard) -> messaging::ChatMessage {
    assert_eq!(kind, messaging::MESSAGE_POSTED);
    messaging::MessagePosted::decode(payload.as_slice())
        .unwrap()
        .message
        .unwrap()
}

async fn subscribe(ws: &mut Client, req_id: u64, channels: Vec<Vec<u8>>) {
    send(
        ws,
        &identity_command(
            req_id,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: channels,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    answered(ws, 0).await;
}

#[tokio::test]
async fn a_thread_is_told_where_it_belongs() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let phone = node.sign_in_admin("ada", "Ada's Phone").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    let (mut other, _) = node.open_as(&phone.token).await;
    send(
        &mut ws,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.unwrap().id;
    node.relay_all().await;
    subscribe(&mut ws, 2, vec![general.clone()]).await;
    send(&mut ws, &say(3, &general, "Ship it?", false)).await;
    let (root, _) = sent(&mut ws, 2).await; // its message and head

    // Started: the thread, and the channel hears it at its next seq.
    let create = CreateThread {
        channel_id: general.clone(),
        message_id: root.id.clone(),
    };
    send(
        &mut ws,
        &identity_command(4, CREATE_THREAD, create.encode_to_vec()),
    )
    .await;
    let (value, type_url, heard) = answered(&mut ws, 1).await;
    assert_eq!(type_url, THREAD_TYPE);
    let thread = Thread::decode(value.as_slice()).unwrap();
    assert!(thread.following);
    assert_eq!(heard[0].0, THREAD_STARTED);
    let started = ThreadStarted::decode(heard[0].1.as_slice()).unwrap();
    assert_eq!(
        (started.thread_id.clone(), started.message_id.clone()),
        (thread.id.clone(), root.id.clone())
    );
    assert_eq!(started.seq, root.seq + 1);
    node.relay_all().await;

    // A reply: the thread's message and head, then the channel's summary.
    subscribe(&mut ws, 5, vec![general.clone(), thread.id.clone()]).await;
    send(&mut ws, &say(6, &thread.id, "after QA", false)).await;
    let (_, heard) = sent(&mut ws, 3).await;
    assert_eq!(posted(&heard[0]).channel_id, thread.id);
    assert_eq!(heard[1].0, messaging::CHANNEL_HEAD_ADVANCED);
    assert_eq!(heard[2].0, THREAD_UPDATED);
    let summary = ThreadUpdated::decode(heard[2].1.as_slice())
        .unwrap()
        .summary
        .unwrap();
    assert_eq!(
        (summary.reply_count, summary.root_message_id.clone()),
        (1, root.id.clone())
    );

    // Also sent: the thread's message, head and summary, then the copy
    // in the channel and the channel's head.
    send(&mut ws, &say(7, &thread.id, "notes attached", true)).await;
    let (_, heard) = sent(&mut ws, 5).await;
    assert_eq!(heard[2].0, THREAD_UPDATED);
    let copy = posted(&heard[3]);
    assert_eq!(
        (copy.channel_id.clone(), copy.sent_from_thread_id.clone()),
        (general.clone(), thread.id.clone())
    );
    assert_eq!(heard[4].0, messaging::CHANNEL_HEAD_ADVANCED);

    // Unfollowing: answered here, told to the other session.
    let unfollow = SetThreadFollowing {
        thread_id: thread.id.clone(),
        following: false,
    };
    send(
        &mut ws,
        &identity_command(8, SET_THREAD_FOLLOWING, unfollow.encode_to_vec()),
    )
    .await;
    answered(&mut ws, 0).await;
    let e = next_of(&mut other, CHANNEL_MEMBER_UPDATED).await;
    let told = ThreadFollowing::decode(e.payload.as_slice()).unwrap();
    assert_eq!((told.thread_id, told.following), (thread.id.clone(), false));

    // The threads inbox (9.4): not followed, not listed.
    send(
        &mut ws,
        &identity_command(
            9,
            FETCH_FOLLOWED_THREADS,
            FetchFollowedThreads::default().encode_to_vec(),
        ),
    )
    .await;
    let (value, type_url, _) = answered(&mut ws, 0).await;
    assert_eq!(type_url, FOLLOWED_THREADS_TYPE);
    let inbox = FollowedThreads::decode(value.as_slice()).unwrap();
    assert!(inbox.threads.is_empty());
    // By its id it is still found (G86), said not followed.
    let by_id = FetchThreads {
        thread_ids: vec![thread.id.clone()],
    };
    send(
        &mut ws,
        &identity_command(10, FETCH_THREADS, by_id.encode_to_vec()),
    )
    .await;
    let (value, type_url, _) = answered(&mut ws, 0).await;
    assert_eq!(type_url, THREADS_TYPE);
    let found = Threads::decode(value.as_slice()).unwrap().threads;
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].channel_id.clone(), found[0].following),
        (general.clone(), false)
    );
    send(&mut ws, &command(11, "gateway.ping")).await;
    assert_eq!(next_reply(&mut ws).await.req_id, 11, "no event before it");
    node.stop().await;
}

/// A forum post (9.5) made by its first message: the forum hears it
/// made, then the post's summary; the grid lists it; a tag change is told.
#[tokio::test]
async fn a_forum_hears_a_new_post() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    send(
        &mut ws,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;
    let ideas = conv::CreateChannel {
        workspace_id: made.id.clone(),
        name: "ideas".into(),
        kind: conv::ChannelKind::Forum.into(),
        ..conv::CreateChannel::default()
    };
    send(
        &mut ws,
        &identity_command(2, conv::CREATE_CHANNEL, ideas.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut ws).await.result else {
        panic!("the forum")
    };
    let forum = conv::Channel::decode(any.value.as_slice()).unwrap().id;
    node.relay_all().await;
    subscribe(&mut ws, 3, vec![forum.clone()]).await;

    // Its tags: answered, and told to the forum's subscribers.
    let tags = forums::SetForumTags {
        channel_id: forum.clone(),
        tags: vec![forums::ForumTag {
            name: "Design".into(),
            ..forums::ForumTag::default()
        }],
    };
    send(
        &mut ws,
        &identity_command(4, forums::SET_FORUM_TAGS, tags.encode_to_vec()),
    )
    .await;
    let (value, type_url, heard) = answered(&mut ws, 1).await;
    assert_eq!(type_url, forums::FORUM_TAGS_TYPE);
    let design = forums::ForumTags::decode(value.as_slice()).unwrap().tags[0]
        .id
        .clone();
    assert_eq!(heard[0].0, forums::FORUM_TAGS_UPDATED);

    // A post: made with its first message; the forum hears it made, its
    // author the post's head, and the forum its summary.
    let asked = messaging::SendMessage {
        channel_id: forum.clone(),
        body: Some(messaging::Body {
            text: "please".into(),
            rich: None,
        }),
        new_post: Some(messaging::NewForumPost {
            title: "Dark mode".into(),
            tag_ids: vec![design.clone()],
        }),
        ..messaging::SendMessage::default()
    };
    send(
        &mut ws,
        &identity_command(5, messaging::SEND_MESSAGE, asked.encode_to_vec()),
    )
    .await;
    let (sent, heard) = sent(&mut ws, 3).await;
    assert_ne!(sent.channel_id, forum, "the post's own");
    assert_eq!(heard[0].0, forums::THREAD_CREATED);
    let post = forums::ThreadCreated::decode(heard[0].1.as_slice())
        .unwrap()
        .post
        .unwrap();
    assert_eq!(
        (post.title.as_str(), post.tag_ids.clone()),
        ("Dark mode", vec![design.clone()])
    );
    assert_eq!(post.thread.unwrap().id, sent.channel_id);
    assert_eq!(heard[1].0, messaging::CHANNEL_HEAD_ADVANCED);
    assert_eq!(heard[2].0, THREAD_UPDATED);

    // The grid lists it.
    let fetch = forums::FetchForumPosts {
        channel_id: forum.clone(),
        ..forums::FetchForumPosts::default()
    };
    send(
        &mut ws,
        &identity_command(6, forums::FETCH_FORUM_POSTS, fetch.encode_to_vec()),
    )
    .await;
    let (value, type_url, _) = answered(&mut ws, 0).await;
    assert_eq!(type_url, forums::FORUM_POSTS_TYPE);
    let grid = forums::ForumPosts::decode(value.as_slice()).unwrap();
    assert_eq!(grid.posts.len(), 1);
    assert_eq!(grid.posts[0].first.as_ref().unwrap().text, "please");
    send(&mut ws, &command(7, "gateway.ping")).await;
    assert_eq!(next_reply(&mut ws).await.req_id, 7, "no event before it");
    node.stop().await;
}
