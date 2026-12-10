//! Signing in on the live connection: the session in `Hello`, the
//! server ending it, the sessions list and its pushes, and a `Welcome`
//! naming a bad principal (C8).

use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Control, Reply as WireReply, SignedOut, SignedOutReason as WireReason,
};

use super::test_gateway::{
    Server, accept, admit, connected, gateway, ok, read, read_command, until, welcome, write,
};
use super::*;
use crate::clock::at_now;
use kizuna_client_core::backend::{
    BackendError, Id, IdentityCommand, IdentityReply, Reply, SignedOutReason,
};

async fn hello_token(ws: &mut Server) -> Vec<u8> {
    let Body::Hello(hello) = read(ws).await else {
        panic!("hello first")
    };
    hello.session_token
}

#[tokio::test]
async fn a_session_goes_in_hello_and_signing_in_reconnects_with_it() {
    let (base, mut conns) = gateway().await;
    let mut backend =
        LiveBackend::start_with(&base, "1.2.3", Some("kzs_first".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_first");
    let mut signed_in = welcome(25_000);
    if let Body::Welcome(w) = &mut signed_in {
        w.principal_id = (1..=16).collect();
    }
    write(&mut ws, signed_in).await;
    let seen = until(&mut backend, connected).await;
    let Some(Event::Welcome(info)) = seen.iter().find(|e| matches!(e, Event::Welcome(_))) else {
        panic!("welcome, saw {seen:?}")
    };
    assert_eq!(
        info.principal_id.map(|p| p.to_string()).as_deref(),
        Some("01020304-0506-0708-090a-0b0c0d0e0f10")
    );

    // A new session: the connection opens again with it.
    backend.set_session(Some("kzs_second".to_owned()));
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_second");
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
}

#[tokio::test]
async fn a_session_the_server_refuses_signs_out_and_reconnects_without_it() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_old".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_old");
    write(
        &mut ws,
        Body::Control(Control {
            action: Some(control::Action::SignedOut(SignedOut {
                reason: WireReason::Expired.into(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::SignedOut(_))).await;
    assert_eq!(
        seen.last(),
        Some(&Event::SignedOut(SignedOutReason::Expired))
    );

    // Straight back, signed out (ping only).
    let mut ws = accept(&mut conns).await;
    assert!(hello_token(&mut ws).await.is_empty());
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;

    // Revoked mid-session (3.3 pushes it): the same.
    backend.set_session(Some("kzs_new".to_owned()));
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_new");
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
    write(
        &mut ws,
        Body::Control(Control {
            action: Some(control::Action::SignedOut(SignedOut {
                reason: WireReason::Revoked.into(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::SignedOut(_))).await;
    assert_eq!(
        seen.last(),
        Some(&Event::SignedOut(SignedOutReason::Revoked))
    );
    let mut ws = accept(&mut conns).await;
    assert!(hello_token(&mut ws).await.is_empty());
}

#[tokio::test]
async fn sessions_are_fetched_and_revoked_and_pushes_arrive() {
    use kizuna_contract_envelope::Event as WireEvent;
    use kizuna_contract_identity::sessions::{self, Message as _};

    use kizuna_client_core::backend::{DeviceSession, Platform, Push, RevokeTarget};

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
    let mac = [1u8; 16];
    let pc: Vec<u8> = (0..16).collect();

    let fetch = backend.send(Command::Identity(IdentityCommand::FetchSessions), at_now());
    let asked = read_command(&mut ws).await;
    assert_eq!(asked.r#type, sessions::FETCH_SESSIONS);
    let list = sessions::SessionList {
        sessions: vec![sessions::Session {
            id: mac.to_vec(),
            device_name: "Mac".into(),
            platform: sessions::Platform::Macos.into(),
            app_version: "0.4.2".into(),
            last_seen_at_ms: 1_000,
            is_current: true,
            ..Default::default()
        }],
    };
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: asked.req_id,
            result: Some(reply::Result::Ok(Any {
                type_url: sessions::SESSION_LIST_TYPE.to_owned(),
                value: list.encode_to_vec(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(..))).await;
    let mac_id = Id::parse("01010101-0101-0101-0101-010101010101").unwrap();
    assert_eq!(
        seen.last(),
        Some(&Event::Reply(
            fetch,
            Ok(Reply::Identity(IdentityReply::Sessions(vec![
                DeviceSession {
                    id: mac_id,
                    device_name: "Mac".into(),
                    platform: Platform::Macos,
                    app_version: "0.4.2".into(),
                    place: String::new(),
                    last_seen_at_ms: 1_000,
                    is_current: true,
                }
            ])))
        ))
    );

    // Revoke one: its id goes as 16 bytes.
    let pc_id = Id::parse("00010203-0405-0607-0809-0a0b0c0d0e0f").unwrap();
    let revoke = backend.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::One(pc_id))),
        at_now(),
    );
    let asked = read_command(&mut ws).await;
    assert_eq!(asked.r#type, sessions::REVOKE_SESSION);
    assert!(!asked.idempotency_key.is_empty());
    assert_eq!(
        sessions::RevokeSession::decode(asked.payload.as_slice())
            .unwrap()
            .target,
        Some(sessions::Target::SessionId(pc.clone()))
    );
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: asked.req_id,
            result: Some(reply::Result::Ok(Any {
                type_url: sessions::SESSIONS_REVOKED_TYPE.to_owned(),
                value: sessions::SessionsRevoked { revoked: 1 }.encode_to_vec(),
            })),
        }),
    )
    .await;
    // …and the server pushes the news.
    write(
        &mut ws,
        Body::Event(WireEvent {
            session_seq: 1,
            r#type: sessions::SESSION_REVOKED.to_owned(),
            payload: sessions::SessionRevoked { session_id: pc }.encode_to_vec(),
            ..WireEvent::default()
        }),
    )
    .await;
    write(
        &mut ws,
        Body::Event(WireEvent {
            session_seq: 2,
            r#type: "something.newer".to_owned(),
            ..WireEvent::default()
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::Pushed(_))).await;
    assert!(seen.contains(&Event::Reply(
        revoke,
        Ok(Reply::Identity(IdentityReply::SessionsRevoked(1)))
    )));
    assert_eq!(
        seen.last(),
        Some(&Event::Pushed(Push::SessionRevoked { id: pc_id }))
    );

    // An answer of the wrong type isn't believed.
    let all = backend.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::AllOthers)),
        at_now(),
    );
    let asked = read_command(&mut ws).await;
    assert_eq!(
        sessions::RevokeSession::decode(asked.payload.as_slice())
            .unwrap()
            .target,
        Some(sessions::Target::AllOthers(true))
    );
    write(&mut ws, ok(asked.req_id)).await;
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(..))).await;
    assert!(matches!(
        seen.last(),
        Some(Event::Reply(id, Err(BackendError::NotUnderstood))) if *id == all
    ));
}

/// C8 review: a Welcome naming a bad principal (not 16 bytes, or nil) is a
/// lost connection: nobody is taken as signed in, and it comes back.
#[tokio::test]
async fn a_welcome_with_a_bad_principal_is_lost() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    for bad in [vec![1, 2], vec![0u8; 16]] {
        let mut ws = accept(&mut conns).await;
        assert!(matches!(read(&mut ws).await, Body::Hello(_)));
        let mut odd = welcome(25_000);
        if let Body::Welcome(w) = &mut odd {
            w.principal_id = bad;
        }
        write(&mut ws, odd).await;
        let seen = until(&mut backend, |e| {
            matches!(e, Event::Status(Status::Reconnecting { .. }))
        })
        .await;
        assert!(
            !seen
                .iter()
                .any(|e| matches!(e, Event::Welcome(_)) || connected(e)),
            "lost, not welcomed: {seen:?}"
        );
    }
    let mut ws = accept(&mut conns).await;
    assert!(matches!(read(&mut ws).await, Body::Hello(_)));
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
}

/// C14 review: the connection before a sign-in, ended by the server and
/// heard only after the app set the new session, is about the old token:
/// dropped, so the new account isn't forgotten. One about the session set
/// is the app's, and ends it (another for the same token is then stale).
#[test]
fn a_sign_out_about_an_earlier_session_is_dropped() {
    let (to_conn, _rx) = mpsc::unbounded_channel();
    let (tx, events) = std_mpsc::channel();
    let mut backend = LiveBackend {
        to_conn,
        events,
        news: Arc::new(Notify::new()),
        status: Status::Connecting,
        next_id: 1,
        local: Vec::new(),
        session: Some("kzs_old".to_owned()),
    };
    let signed_out = |token: &str| FromConn::SignedOut {
        reason: SignedOutReason::Revoked,
        token: Some(token.to_owned()),
    };
    // The old connection's answer, then the app signs in as someone new.
    tx.send(signed_out("kzs_old")).unwrap();
    backend.set_session(Some("kzs_new".to_owned()));
    assert_eq!(backend.poll(at_now()), [], "stale: dropped");

    tx.send(signed_out("kzs_new")).unwrap();
    assert_eq!(
        backend.poll(at_now()),
        [Event::SignedOut(SignedOutReason::Revoked)]
    );
    tx.send(signed_out("kzs_new")).unwrap();
    assert_eq!(backend.poll(at_now()), [], "ended already");
}
