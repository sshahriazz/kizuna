//! Connecting, pinging, heartbeats, limits, closing and draining.

use super::*;

#[tokio::test]
async fn a_signed_out_app_may_connect_and_ping() {
    let node = serve("0.1.0").await;
    let (mut ws, w) = open(&node.url).await;
    assert!(w.principal_id.is_empty(), "nobody signed in");
    assert_eq!(node.gateway.sessions().list()[0].principal, None);
    send(&mut ws, &command(1, "gateway.ping")).await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
}

#[tokio::test]
async fn a_token_that_isnt_ours_is_told_to_sign_in_again() {
    let node = serve("0.1.0").await;
    let mut ws = connect(&node.url).await;
    send_hello_as(&mut ws, PROTOCOL, "0.1.0", b"never-logged").await;
    let (bodies, code) = rest(&mut ws).await;
    assert_eq!(signed_out(&bodies), Some(SignedOutReason::Unknown));
    assert_eq!(code, Some(CloseCode::Policy));
    assert_eq!(node.gateway.sessions().len(), 0);
}

#[tokio::test]
async fn a_session_that_cant_be_checked_is_asked_to_come_back() {
    // Well-formed, so it needs the database, which isn't there.
    let node = serve("0.1.0").await;
    let mut ws = connect(&node.url).await;
    let token = format!("kzs_{}", "A".repeat(43));
    send_hello_as(&mut ws, PROTOCOL, "0.1.0", token.as_bytes()).await;
    let (bodies, code) = rest(&mut ws).await;
    assert!(
        matches!(
            bodies.as_slice(),
            [Body::Control(Control {
                action: Some(control::Action::Reconnect(Reconnect {
                    after_ms: UNAVAILABLE_RETRY_MS
                }))
            })]
        ),
        "{bodies:?}"
    );
    assert_eq!(code, Some(CloseCode::Again));
}

#[tokio::test]
async fn a_current_app_gets_a_session_that_answers_ping() {
    let node = serve("0.1.0").await;
    let (mut ws, w) = open(&node.url).await;
    assert_eq!(
        (w.protocol, w.min_client_version.as_str()),
        (PROTOCOL, "0.1.0")
    );
    assert_eq!(w.session_id.len(), 16, "a UUIDv7");
    assert!(!w.resync && !w.resumed, "no resume was asked for");
    assert!(w.resume_token.is_empty(), "signed out: not resumable");
    assert_eq!(node.gateway.sessions().len(), 1);

    send(&mut ws, &command(7, "gateway.ping")).await;
    let r = next_reply(&mut ws).await;
    assert_eq!(r.req_id, 7);
    let Some(reply::Result::Ok(any)) = r.result else {
        panic!("ok, got {r:?}")
    };
    assert_eq!(any.type_url, commands::EMPTY_TYPE_URL);

    ws.close(None).await.unwrap();
    let sessions = node.gateway.sessions().clone();
    eventually("the session is gone", || sessions.len() == 0).await;
}

#[tokio::test]
async fn a_command_the_server_lacks_is_unavailable_with_an_error_id() {
    let node = serve("0.1.0").await;
    let (mut ws, _) = open(&node.url).await;
    send(&mut ws, &command(9, "messaging.send")).await;
    let r = next_reply(&mut ws).await;
    let Some(reply::Result::Error(e)) = r.result else {
        panic!("error, got {r:?}")
    };
    assert_eq!(e.code(), ErrorCode::Unavailable);
    assert_eq!(e.error_id.len(), 32);
}

#[tokio::test]
async fn the_server_sends_heartbeats_and_closes_a_silent_client() {
    let node = serve_with("0.1.0", config(), Some((30, 120))).await;
    let (mut ws, _) = open(&node.url).await;
    assert!(matches!(next(&mut ws).await, Some(Body::Heartbeat(_))));
    // The client says nothing more: it is closed as idle.
    let (_, code) = rest(&mut ws).await;
    assert_eq!(code, Some(CloseCode::Away));
    let sessions = node.gateway.sessions().clone();
    eventually("the session is gone", || sessions.len() == 0).await;
}

#[tokio::test]
async fn a_client_that_heartbeats_stays() {
    let node = serve_with("0.1.0", config(), Some((30, 120))).await;
    let (mut ws, _) = open(&node.url).await;
    for _ in 0..10 {
        send(&mut ws, &frame(Body::Heartbeat(Heartbeat::default()))).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(node.gateway.sessions().len(), 1, "still open after 300 ms");
}

#[tokio::test]
async fn a_client_over_its_limit_is_slowed_and_others_are_not() {
    let node = serve("0.1.0").await;
    let (mut greedy, _) = open(&node.url).await;
    let (mut other, _) = open(&node.url).await;
    let burst = limits::class_of("gateway.ping").burst;
    let mut limited = None;
    for i in 0..u64::from(burst) + 3 {
        send(&mut greedy, &command(i, "gateway.ping")).await;
        if let Some(reply::Result::Error(e)) = next_reply(&mut greedy).await.result {
            limited = Some((i, e));
            break;
        }
    }
    let (at, e) = limited.expect("rate limited");
    assert_eq!(at, u64::from(burst), "after the burst");
    assert_eq!(e.code(), ErrorCode::RateLimited);
    assert!(e.retry_after_ms > 0 && e.retry_after_ms <= 1_000, "{e:?}");
    // The other session is unaffected, and the greedy one stays open.
    send(&mut other, &command(1, "gateway.ping")).await;
    assert!(matches!(
        next_reply(&mut other).await.result,
        Some(reply::Result::Ok(_))
    ));
    assert_eq!(node.gateway.sessions().len(), 2);
}

#[tokio::test]
async fn a_flooding_client_is_closed() {
    let node = serve("0.1.0").await;
    let (mut ws, _) = open(&node.url).await;
    let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
    for _ in 0..limits::FRAMES.burst * 3 {
        if ws
            .send(WsMessage::Binary(beat.clone().into()))
            .await
            .is_err()
        {
            break;
        }
    }
    assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Policy));
}

#[tokio::test]
async fn an_operator_can_close_a_session_and_the_client_hears_why() {
    let node = serve("0.1.0").await;
    let (mut ws, w) = open(&node.url).await;
    let id = uuid::Uuid::from_slice(&w.session_id).unwrap();
    assert!(node.gateway.sessions().close(id));
    assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Restart));
}

/// Chaos tooling (slice 2.6): a killed session vanishes with no
/// close frame, as a crashed session task would leave it, and
/// leaves the registry; the others are untouched.
#[tokio::test]
async fn a_killed_session_vanishes_without_a_close_frame() {
    let node = serve("0.1.0").await;
    let (mut ws, w) = open(&node.url).await;
    let (mut other, _) = open(&node.url).await;
    let id = uuid::Uuid::from_slice(&w.session_id).unwrap();
    assert!(node.gateway.sessions().kill(id));
    assert!(!node.gateway.sessions().kill(id), "only once");
    assert_eq!(rest(&mut ws).await.1, None, "no close frame");
    eventually("the session leaves", || node.gateway.sessions().len() == 1).await;
    send(&mut other, &command(1, "gateway.ping")).await;
    assert!(next_reply(&mut other).await.result.is_some());
}

#[tokio::test]
async fn stopping_asks_every_session_to_come_back_later() {
    let node = serve("0.1.0").await;
    let (mut ws, _) = open(&node.url).await;
    let _ = node.shutdown.run().await;
    let (bodies, code) = rest(&mut ws).await;
    assert!(bodies.contains(&Body::Control(Control {
        action: Some(control::Action::Reconnect(Reconnect {
            after_ms: session::DRAIN_SPREAD_MS
        })),
    })));
    assert_eq!(code, Some(CloseCode::Away));
}

#[tokio::test]
async fn a_full_node_and_a_busy_address_turn_new_clients_away() {
    let full = serve_with(
        "0.1.0",
        GatewayConfig {
            max_sessions: 1,
            ..config()
        },
        None,
    )
    .await;
    let (_first, _) = open(&full.url).await;
    let mut second = connect(&full.url).await;
    let (bodies, code) = rest(&mut second).await;
    assert_eq!(bodies, vec![reconnect(FULL_RETRY_MS).body.unwrap()]);
    assert_eq!(code, Some(CloseCode::Again));

    let busy = serve_with(
        "0.1.0",
        GatewayConfig {
            ip_max_sessions: 1,
            ..config()
        },
        None,
    )
    .await;
    let (_first, _) = open(&busy.url).await;
    let refused = tokio_tungstenite::connect_async(&busy.url)
        .await
        .unwrap_err();
    let tokio_tungstenite::tungstenite::Error::Http(response) = refused else {
        panic!("HTTP 429, got {refused:?}")
    };
    assert_eq!(response.status(), 429);
    assert!(response.headers().contains_key("retry-after"));

    let hasty = serve_with(
        "0.1.0",
        GatewayConfig {
            ip_connect_burst: 2,
            ip_connects_per_minute: 1,
            ..config()
        },
        None,
    )
    .await;
    let _a = connect(&hasty.url).await;
    let _b = connect(&hasty.url).await;
    assert!(tokio_tungstenite::connect_async(&hasty.url).await.is_err());
}

#[tokio::test]
async fn a_too_old_app_is_told_where_to_update() {
    let node = serve("0.3.0").await;
    let mut ws = connect(&node.url).await;
    send_hello(&mut ws, PROTOCOL, "0.2.9").await;
    let (bodies, code) = rest(&mut ws).await;
    let [
        Body::Control(Control {
            action: Some(control::Action::UpdateRequired(u)),
        }),
    ] = bodies.as_slice()
    else {
        panic!("update required, got {bodies:?}")
    };
    assert_eq!(u.min_client_version, "0.3.0");
    assert_eq!(u.release_url, "https://example.com/releases");
    assert_eq!(code, Some(CloseCode::Policy));
    assert_eq!(node.gateway.sessions().len(), 0);
}

#[tokio::test]
async fn garbage_text_and_unexpected_frames_are_closed() {
    let node = serve("0.1.0").await;
    let url = &node.url;
    let mut ws = connect(url).await;
    ws.send(WsMessage::Binary(vec![0xff, 0xff, 0xff].into()))
        .await
        .unwrap();
    assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

    let mut ws = connect(url).await;
    ws.send(WsMessage::Text("hello".into())).await.unwrap();
    assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Unsupported)));

    let mut ws = connect(url).await;
    send(&mut ws, &frame(Body::Heartbeat(Heartbeat::default()))).await;
    assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

    let mut ws = connect(url).await;
    send_hello(&mut ws, PROTOCOL + 1, "0.1.0").await;
    assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Protocol)));

    // Inside a session: text, garbage, a second Hello.
    let (mut ws, _) = open(url).await;
    ws.send(WsMessage::Text("hi".into())).await.unwrap();
    assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Unsupported));
    let (mut ws, _) = open(url).await;
    ws.send(WsMessage::Binary(vec![0xff].into())).await.unwrap();
    assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Protocol));
    let (mut ws, _) = open(url).await;
    send_hello(&mut ws, PROTOCOL, "0.1.0").await;
    assert_eq!(rest(&mut ws).await.1, Some(CloseCode::Protocol));
}

#[tokio::test]
async fn oversized_frames_are_refused() {
    let node = serve("0.1.0").await;
    let mut ws = connect(&node.url).await;
    let big = vec![0u8; MAX_FRAME_BYTES + 1];
    let _ = ws.send(WsMessage::Binary(big.into())).await;
    assert!(rest(&mut ws).await.0.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_silent_socket_is_closed_after_the_hello_timeout() {
    let node = serve("0.1.0").await;
    let mut ws = connect(&node.url).await;
    assert_eq!(rest(&mut ws).await, (vec![], Some(CloseCode::Policy)));
}

#[tokio::test]
async fn a_draining_node_asks_new_apps_to_reconnect_later() {
    let node = serve("0.1.0").await;
    let _ = node.shutdown.run().await;
    let mut ws = connect(&node.url).await;
    let (bodies, code) = rest(&mut ws).await;
    assert_eq!(bodies, vec![reconnect(DRAINING_RETRY_MS).body.unwrap()]);
    assert_eq!(code, Some(CloseCode::Away));
}
