//! Your sends' keys on your own copies (O7): the sender's
//! `message_posted`, history page and resync carry the idempotency key
//! the send went with; another person's copies of it never do, and of a
//! thread reply also sent to the channel only the sender's thread copy
//! does.

use kizuna_contract_conversation::threads::{CREATE_THREAD, CreateThread, Thread};
use kizuna_contract_envelope::Event;
use kizuna_contract_messaging::{self as messaging, Message as _};

use super::*;

/// The keys on `messages`, by seq.
fn keys(messages: &[messaging::ChatMessage]) -> Vec<(u64, Vec<u8>)> {
    messages
        .iter()
        .map(|m| (m.seq, m.idempotency_key.clone()))
        .collect()
}

/// The answer's payload, decoded as `T`.
fn ok<T: messaging::Message + Default>(reply: Reply) -> T {
    match reply.result {
        Some(reply::Result::Ok(any)) => T::decode(any.value.as_slice()).unwrap(),
        other => panic!("ok, got {other:?}"),
    }
}

fn posted(e: &Event) -> messaging::ChatMessage {
    assert_eq!(e.r#type, messaging::MESSAGE_POSTED);
    messaging::MessagePosted::decode(e.payload.as_slice())
        .unwrap()
        .message
        .unwrap()
}

/// `ws` hears `channels`, none refused.
async fn subscribe(ws: &mut Client, req_id: u64, channels: &[&Vec<u8>]) {
    let subscribe = messaging::SubscribeChannels {
        channel_ids: channels.iter().map(|c| c.to_vec()).collect(),
    };
    send(
        ws,
        &identity_command(
            req_id,
            messaging::SUBSCRIBE_CHANNELS,
            subscribe.encode_to_vec(),
        ),
    )
    .await;
    let heard: messaging::Subscribed = ok(reply_past_events(ws).await);
    assert!(heard.refused.is_empty(), "refused {:?}", heard.refused);
}

/// A send of `text` to `channel` under `key` (none if empty).
fn say(req_id: u64, channel: &[u8], text: &str, key: &[u8], also: bool) -> Frame {
    let send = messaging::SendMessage {
        channel_id: channel.to_vec(),
        body: Some(messaging::Body {
            text: text.into(),
            rich: None,
        }),
        also_to_channel: also,
        ..messaging::SendMessage::default()
    };
    frame(Body::Command(Command {
        req_id,
        idempotency_key: key.to_vec(),
        r#type: messaging::SEND_MESSAGE.to_owned(),
        payload: send.encode_to_vec(),
        ..Command::default()
    }))
}

#[tokio::test]
async fn only_the_senders_own_copies_carry_the_sends_key() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    // #general: Bo's "joined" is its first message.
    let general = made.default_channel.as_ref().unwrap().id.clone();
    subscribe(&mut as_ada, 1, &[&general]).await;
    subscribe(&mut as_bo, 2, &[&general]).await;

    // Ada says hello under a key: her own copy names it, Bo's doesn't.
    let key = [7u8; 16];
    send(&mut as_ada, &say(3, &general, "hello", &key, false)).await;
    let (reply, mut early) = reply_keeping_events(&mut as_ada).await;
    let sent: messaging::MessageSent = ok(reply);
    let hers = posted(&next_of_or(&mut as_ada, &mut early, messaging::MESSAGE_POSTED).await);
    assert_eq!(
        (hers.id.as_slice(), hers.idempotency_key.as_slice()),
        (sent.id.as_slice(), key.as_slice()),
        "her own copy names her send"
    );
    let his = posted(&next_of(&mut as_bo, messaging::MESSAGE_POSTED).await);
    assert_eq!(
        (his.id.as_slice(), his.idempotency_key.as_slice()),
        (sent.id.as_slice(), &[][..]),
        "never on another person's copy"
    );

    // Read again: her page and her resync name it; his never do.
    let page = messaging::FetchHistory {
        channel_id: general.clone(),
        ..messaging::FetchHistory::default()
    };
    let since = messaging::FetchChannelDeltas {
        cursors: vec![messaging::ChannelCursor {
            channel_id: general.clone(),
            last_seq: 0,
            open: true,
        }],
    };
    let none = Vec::new();
    for (ws, base, theirs) in [(&mut as_ada, 10, key.to_vec()), (&mut as_bo, 20, none)] {
        send(
            ws,
            &identity_command(base, messaging::FETCH_HISTORY, page.encode_to_vec()),
        )
        .await;
        let read: messaging::History = ok(reply_past_events(ws).await);
        assert_eq!(keys(&read.messages), [(1, vec![]), (2, theirs.clone())]);
        send(
            ws,
            &identity_command(
                base + 1,
                messaging::FETCH_CHANNEL_DELTAS,
                since.encode_to_vec(),
            ),
        )
        .await;
        let deltas: messaging::ChannelDeltas = ok(reply_past_events(ws).await);
        assert_eq!(deltas.channels.len(), 1);
        assert_eq!(
            keys(&deltas.channels[0].messages),
            [(1, vec![]), (2, theirs)]
        );
    }
    node.stop().await;
}

/// A thread reply also sent to the channel: two messages from one send.
/// The key names the reply (the send's answer); the channel's copy is
/// another message, so no copy of it names the key, and Bo's copies
/// never do.
#[tokio::test]
async fn a_thread_reply_names_the_send_on_the_authors_thread_copy_only() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    send(&mut as_ada, &say(1, &general, "Ship it?", &[], false)).await;
    let root: messaging::MessageSent = ok(reply_past_events(&mut as_ada).await);
    let create = CreateThread {
        channel_id: general.clone(),
        message_id: root.id.clone(),
    };
    send(
        &mut as_ada,
        &identity_command(2, CREATE_THREAD, create.encode_to_vec()),
    )
    .await;
    let thread: Thread = ok(reply_past_events(&mut as_ada).await);
    node.relay_all().await;
    subscribe(&mut as_ada, 3, &[&general, &thread.id]).await;
    subscribe(&mut as_bo, 4, &[&general, &thread.id]).await;

    let key = [8u8; 16];
    send(&mut as_ada, &say(5, &thread.id, "notes", &key, true)).await;
    let (reply, mut early) = reply_keeping_events(&mut as_ada).await;
    let sent: messaging::MessageSent = ok(reply);
    let mut hers = Vec::new();
    let mut his = Vec::new();
    for _ in 0..2 {
        let e = next_of_or(&mut as_ada, &mut early, messaging::MESSAGE_POSTED).await;
        hers.push(posted(&e));
        his.push(posted(
            &next_of(&mut as_bo, messaging::MESSAGE_POSTED).await,
        ));
    }
    let copies = |of: &[messaging::ChatMessage]| {
        let mut by: Vec<_> = of
            .iter()
            .map(|m| (m.channel_id.clone(), m.idempotency_key.clone()))
            .collect();
        by.sort();
        by
    };
    let mut theirs = vec![(thread.id.clone(), key.to_vec()), (general.clone(), vec![])];
    theirs.sort();
    assert_eq!(copies(&hers), theirs, "her thread copy alone names it");
    let mut none = vec![(thread.id.clone(), vec![]), (general.clone(), vec![])];
    none.sort();
    assert_eq!(copies(&his), none, "never on Bo's");
    let reply_copy = hers.iter().find(|m| m.channel_id == thread.id).unwrap();
    assert_eq!(reply_copy.id, sent.id, "the key names the answered message");
    node.stop().await;
}
