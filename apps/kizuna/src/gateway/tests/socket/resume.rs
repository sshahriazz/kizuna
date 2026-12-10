//! Resuming a dropped connection, and resyncing when it can't be (slice 2.4;
//! ADR 035, docs/02 §9.2).

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;
use crate::gateway::registry::{EVENT_QUEUE, Push, RESUME_TOKEN_LEN};

/// A hello signed in with `token`, resuming `resume` after `seen`.
async fn hello_resuming(ws: &mut Client, token: &str, resume: &[u8], seen: u64) {
    send(
        ws,
        &frame(Body::Hello(Hello {
            client_version: "0.1.0".into(),
            session_token: token.as_bytes().to_vec(),
            resume_token: resume.to_vec(),
            last_session_seq: seen,
            ..Hello::default()
        })),
    )
    .await;
}

/// Connects resuming (see [`hello_resuming`]), past the `Welcome`.
async fn reopen(node: &DbNode, token: &str, resume: &[u8], seen: u64) -> (Client, Welcome) {
    let mut ws = connect(&node.url).await;
    hello_resuming(&mut ws, token, resume, seen).await;
    match next(&mut ws).await {
        Some(Body::Welcome(w)) => (ws, w),
        other => panic!("welcome, got {other:?}"),
    }
}

/// A team made on `ws`: its id and #general's.
async fn studio(node: &DbNode, ws: &mut Client) -> (Vec<u8>, Vec<u8>) {
    send(
        ws,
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
    let Some(reply::Result::Ok(any)) = next_reply(ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;
    (made.id.clone(), made.default_channel.unwrap().id)
}

fn say(req_id: u64, channel: &[u8], text: &str) -> Frame {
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
            also_to_channel: false,
            new_post: None,
        }
        .encode_to_vec(),
    )
}

/// Says `text` on `ws` and waits for the reply and its own head.
async fn said(ws: &mut Client, req_id: u64, channel: &[u8], text: &str) {
    send(ws, &say(req_id, channel, text)).await;
    let (reply, event) = reply_and_event(ws).await;
    assert!(
        matches!(reply.result, Some(reply::Result::Ok(_))),
        "{reply:?}"
    );
    assert_eq!(event.r#type, messaging::CHANNEL_HEAD_ADVANCED);
}

fn principal(s: &kizuna_module_identity::NewSession) -> uuid::Uuid {
    uuid::Uuid::parse_str(&s.principal.id).unwrap()
}

/// The done-check over sockets: a connection that drops comes back with
/// its resume token and the last `session_seq` it got, and gets exactly
/// what it missed (numbered on from there) before anything new. The
/// token is good once; resuming over a live connection replaces it.
#[tokio::test]
async fn a_dropped_connection_resumes_with_what_it_missed() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let (mut phone, first) = node.open_as(&ada.token).await;
    assert_eq!(first.resume_token.len(), RESUME_TOKEN_LEN);
    assert!(!first.resumed && !first.resync);
    let (mut desk, _) = node.open_as(&ada.token).await;
    let (workspace, general) = studio(&node, &mut desk).await;

    said(&mut desk, 2, &general, "one").await;
    let heard = next_event(&mut phone).await;
    assert_eq!(
        (heard.session_seq, heard.channel_seq, heard.r#type.as_str()),
        (1, 1, messaging::CHANNEL_HEAD_ADVANCED)
    );
    let scope = heard.scope.unwrap();
    assert_eq!(
        (scope.workspace_id, scope.channel_id),
        (workspace.clone(), general.clone())
    );

    // The phone's connection breaks; its session waits.
    drop(phone);
    eventually("the phone's connection is gone", || {
        node.gateway.sessions().len() == 1
    })
    .await;
    said(&mut desk, 3, &general, "two").await;
    said(&mut desk, 4, &general, "three").await;

    // Back: the same session, a fresh token, and what it missed.
    let (mut phone, back) = reopen(&node, &ada.token, &first.resume_token, 1).await;
    assert!(back.resumed && !back.resync, "{back:?}");
    assert_eq!(back.session_id, first.session_id, "the same session");
    assert_eq!(back.resume_token.len(), RESUME_TOKEN_LEN);
    assert_ne!(
        back.resume_token, first.resume_token,
        "a token is good once"
    );
    assert_eq!(back.replay_last_seq, 3, "where the replay ends (O1)");
    for (session_seq, channel_seq) in [(2, 2), (3, 3)] {
        let missed = next_event(&mut phone).await;
        assert_eq!(
            (
                missed.session_seq,
                missed.channel_seq,
                missed.r#type.as_str()
            ),
            (session_seq, channel_seq, messaging::CHANNEL_HEAD_ADVANCED)
        );
    }
    said(&mut desk, 5, &general, "four").await;
    assert_eq!(
        next_event(&mut phone).await.session_seq,
        4,
        "live again, numbered on"
    );
    assert_eq!(node.gateway.sessions().len(), 2);

    // The first token again: gone, so resync (a new session).
    let (_stale, again) = reopen(&node, &ada.token, &first.resume_token, 1).await;
    assert!(again.resync && !again.resumed);
    assert_eq!(again.replay_last_seq, 0, "nothing replayed");
    assert_ne!(again.session_id, first.session_id);
    assert_eq!(node.gateway.sessions().len(), 3);

    // Resuming while the old connection still looks alive (the app saw
    // it die first): the old one is cut off, the session goes on.
    let (_phone, replaced) = reopen(&node, &ada.token, &back.resume_token, 4).await;
    assert!(replaced.resumed, "{replaced:?}");
    assert_eq!(replaced.replay_last_seq, 0, "nothing missed");
    assert_eq!(replaced.session_id, first.session_id);
    let (bodies, code) = rest(&mut phone).await;
    assert!(
        bodies.iter().all(|b| matches!(b, Body::Heartbeat(_))),
        "{bodies:?}"
    );
    assert_eq!(code, None, "cut off, no close frame");
    assert_eq!(node.gateway.sessions().len(), 3);
    node.stop().await;
}

/// What can't be resumed resyncs, and says so: a malformed or unknown
/// token, another person's, or a `last_session_seq` the buffer can't
/// answer (which ends that session). A signed-out app isn't resumable.
#[tokio::test]
async fn a_resume_that_cant_be_covered_is_told_to_resync() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let ada = node.sign_in("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let (ws, first) = node.open_as(&ada.token).await;
    drop(ws);
    eventually("detached", || node.gateway.sessions().len() == 0).await;

    for bad in [&b"nope"[..], &[7; RESUME_TOKEN_LEN][..]] {
        let (_ws, w) = reopen(&node, &ada.token, bad, 0).await;
        assert!(w.resync && !w.resumed, "{bad:?}");
        assert_ne!(w.session_id, first.session_id);
    }
    let (_ws, w) = reopen(&node, &bo.token, &first.resume_token, 0).await;
    assert!(w.resync && !w.resumed, "not Bo's to resume");

    // Signed out: no resume asked, none offered.
    let mut ws = connect(&node.url).await;
    hello_resuming(&mut ws, "", &first.resume_token, 0).await;
    let Some(Body::Welcome(w)) = next(&mut ws).await else {
        panic!("welcome")
    };
    assert!(!w.resync && !w.resumed && w.resume_token.is_empty());

    // Ada's session was untouched by all that; asked for more than it
    // gave, it resyncs and is gone.
    let (_ws, w) = reopen(&node, &ada.token, &first.resume_token, 99).await;
    assert!(w.resync && !w.resumed);
    let (_ws, w) = reopen(&node, &ada.token, &first.resume_token, 0).await;
    assert!(w.resync && !w.resumed, "ended by the gap");
    node.stop().await;
}

/// A session whose queue fills is told to resync instead of being
/// closed: it gets what was queued, then `Control.Resync`, then hears
/// live again (what was left out still counts in `session_seq`).
#[tokio::test(flavor = "current_thread")]
async fn a_session_that_falls_behind_is_told_to_resync() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let ada = node.sign_in("ada", "Ada's Mac").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    // One thread: the session can't drain while these are pushed.
    let flood = EVENT_QUEUE + 36;
    for n in 0..flood {
        node.gateway.sessions().push_to(
            principal(&ada),
            uuid::Uuid::nil(),
            &Push::new("test.event", vec![u8::try_from(n % 250).unwrap()]),
        );
    }
    for seq in 1..=EVENT_QUEUE as u64 {
        assert_eq!(next_event(&mut ws).await.session_seq, seq);
    }
    match next(&mut ws).await {
        Some(Body::Control(Control {
            action: Some(control::Action::Resync(r)),
        })) => assert_eq!(r, kizuna_contract_envelope::Resync::default(), "everything"),
        other => panic!("resync, got {other:?}"),
    }
    node.gateway.sessions().push_to(
        principal(&ada),
        uuid::Uuid::nil(),
        &Push::new("test.event", vec![1]),
    );
    assert_eq!(next_event(&mut ws).await.session_seq, flood as u64 + 1);
    assert_eq!(node.gateway.sessions().len(), 1, "still connected");
    node.stop().await;
}

/// The server's heartbeat carries the heads of the channels the
/// connection subscribed to (so a lost last event is noticed), and only
/// those.
#[tokio::test]
async fn the_heartbeat_carries_the_heads_of_subscribed_channels() {
    let Some(node) = DbNode::start_for_messages_beating(50, 5_000).await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    let (workspace, general) = studio(&node, &mut ws).await;
    let random: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND name = 'random'",
    )
    .bind(uuid::Uuid::from_slice(&workspace).unwrap())
    .fetch_one(&node.pool)
    .await
    .unwrap();
    send(
        &mut ws,
        &identity_command(
            2,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: vec![general.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    for (req_id, channel) in [(3, general.clone()), (4, random.as_bytes().to_vec())] {
        send(&mut ws, &say(req_id, &channel, "hello")).await;
    }
    let mut replies = 0;
    let heads = loop {
        match next(&mut ws).await {
            Some(Body::Reply(_)) => replies += 1,
            Some(Body::Heartbeat(Heartbeat { heads })) if replies == 2 && !heads.is_empty() => {
                break heads;
            }
            Some(Body::Heartbeat(_) | Body::Event(_)) => {}
            other => panic!("frames, got {other:?}"),
        }
    };
    assert_eq!(
        heads
            .iter()
            .map(|h| (h.channel_id.clone(), h.seq))
            .collect::<Vec<_>>(),
        vec![(general, 1)],
        "#general's head; #random isn't subscribed"
    );
    node.stop().await;
}

/// `messaging.fetch_channel_deltas` end to end: an open channel gets the
/// messages past its cursor, opened; a closed one its head; one that
/// hasn't moved isn't mentioned; unknown, malformed and unseen channels
/// are refused alike; too many cursors are invalid.
#[tokio::test]
async fn deltas_bring_an_app_up_to_date_in_one_round_trip() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let (mut ws, _) = node.open_as(&ada.token).await;
    let (workspace, general) = studio(&node, &mut ws).await;
    let random: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM conversation.channels WHERE workspace_id = $1 AND name = 'random'",
    )
    .bind(uuid::Uuid::from_slice(&workspace).unwrap())
    .fetch_one(&node.pool)
    .await
    .unwrap();
    for (req_id, text) in [(2, "a"), (3, "b"), (4, "c")] {
        said(&mut ws, req_id, &general, text).await;
    }
    let cursor = |channel: &[u8], last_seq: u64, open: bool| messaging::ChannelCursor {
        channel_id: channel.to_vec(),
        last_seq,
        open,
    };
    let fetch = |req_id: u64, cursors: Vec<messaging::ChannelCursor>| {
        identity_command(
            req_id,
            messaging::FETCH_CHANNEL_DELTAS,
            messaging::FetchChannelDeltas { cursors }.encode_to_vec(),
        )
    };
    let deltas = |r: Reply| {
        let Some(reply::Result::Ok(any)) = r.result else {
            panic!("deltas, got {r:?}")
        };
        assert_eq!(any.type_url, messaging::CHANNEL_DELTAS_TYPE);
        messaging::ChannelDeltas::decode(any.value.as_slice()).unwrap()
    };

    let unknown = uuid::Uuid::now_v7().as_bytes().to_vec();
    send(
        &mut ws,
        &fetch(
            5,
            vec![
                cursor(&general, 1, true),
                cursor(random.as_bytes(), 0, true),
                cursor(&unknown, 0, true),
                cursor(&[1, 2, 3], 0, false),
            ],
        ),
    )
    .await;
    let got = deltas(next_reply(&mut ws).await);
    assert_eq!(got.channels.len(), 1, "#random hasn't moved: not mentioned");
    let d = &got.channels[0];
    let head = d.head.as_ref().unwrap();
    assert_eq!(
        (
            head.channel_id.as_slice(),
            head.last_seq,
            head.workspace_id.as_slice()
        ),
        (general.as_slice(), 3, workspace.as_slice())
    );
    let texts: Vec<(u64, &str)> = d
        .messages
        .iter()
        .map(|m| (m.seq, m.body.as_ref().unwrap().text.as_str()))
        .collect();
    assert_eq!(texts, [(2, "b"), (3, "c")], "opened, oldest first");
    assert!(!d.reload);
    let mut refused = got.refused.clone();
    refused.sort();
    let mut expected = vec![unknown.clone(), vec![1, 2, 3]];
    expected.sort();
    assert_eq!(refused, expected, "in no promised order");

    // Not open: the head is enough.
    send(&mut ws, &fetch(6, vec![cursor(&general, 0, false)])).await;
    let got = deltas(next_reply(&mut ws).await);
    let d = &got.channels[0];
    assert_eq!(d.head.as_ref().unwrap().last_seq, 3);
    assert!(d.messages.is_empty() && !d.reload);

    // Cy is outside: refused, as an unknown channel would be.
    let (mut as_cy, _) = node.open_as(&cy.token).await;
    send(&mut as_cy, &fetch(1, vec![cursor(&general, 0, true)])).await;
    let got = deltas(next_reply(&mut as_cy).await);
    assert!(got.channels.is_empty());
    assert_eq!(got.refused, vec![general.clone()]);

    // Past the bounds: refused whole.
    let many = |n: usize, open: bool| {
        (0..n)
            .map(|_| cursor(uuid::Uuid::now_v7().as_bytes(), 0, open))
            .collect::<Vec<_>>()
    };
    for (req_id, cursors) in [
        (2, many(messaging::DELTAS_CURSORS_MAX + 1, false)),
        (3, many(messaging::SUBSCRIBE_MAX + 1, true)),
    ] {
        send(&mut as_cy, &fetch(req_id, cursors)).await;
        let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
            panic!("invalid")
        };
        assert_eq!(
            (e.code(), e.message.as_str()),
            (ErrorCode::Invalid, messaging::TOO_MANY_CHANNELS)
        );
    }
    // A fourth within the second: the resync class allows a burst of 3.
    send(&mut as_cy, &fetch(4, vec![])).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
        panic!("slowed")
    };
    assert_eq!(e.code(), ErrorCode::RateLimited);
    node.stop().await;
}
