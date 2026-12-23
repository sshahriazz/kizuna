//! C11 against a scripted gateway: a burst of pushes past the hand-over's
//! bound while the app doesn't poll. Every answer arrives, the pushes
//! that fit arrive first and in order, and the poll ends in exactly one
//! resync; with the engine on top, the resync brings its store back to
//! the server's state, so nothing is lost.

use std::time::Duration;

use kizuna_client_core::backend::{CommandId, Id, PersonId, Push, Reply};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{Engine, Mode, Notice};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{
    Any, Body, Error, ErrorCode, Event as WireEvent, Message as _, Reply as WireReply,
};
use kizuna_contract_identity::preferences::FETCH_PREFERENCES;
use kizuna_contract_identity::sessions;

use super::test_gateway::{
    Server, accept, admit, connected, gateway, ok, read, read_command, until, welcome, write,
};
use super::*;
use crate::clock::at_now;

/// Ada, as the server knows her.
pub(super) const ADA: [u8; 16] = [0xad; 16];

/// `n`'s 16 bytes (from 1: never the nil id).
fn id_bytes(n: usize) -> Vec<u8> {
    u128::try_from(n).unwrap().to_be_bytes().to_vec()
}

/// Session `n` revoked, pushed (as event `n` of the session).
pub(super) fn revoked(n: usize) -> Body {
    let payload = sessions::SessionRevoked {
        session_id: id_bytes(n),
    };
    Body::Event(WireEvent {
        session_seq: u64::try_from(n).unwrap(),
        r#type: sessions::SESSION_REVOKED.to_owned(),
        payload: payload.encode_to_vec(),
        ..WireEvent::default()
    })
}

/// [`revoked`] as the app gets it.
pub(super) fn pushed(n: usize) -> Event {
    Event::Pushed(Push::SessionRevoked {
        id: Id::from_u128(u128::try_from(n).unwrap()),
    })
}

/// Waits until the socket thread has handed over the answer to `id`:
/// whatever the server wrote before it is in the queue, or left out, by
/// then.
async fn handed_over(handover: &Handover, id: CommandId) {
    let wait = async {
        while !handover.holds_answer(id) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("the answer is handed over");
}

#[tokio::test]
async fn a_burst_past_the_bound_ends_in_one_resync_with_every_answer() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let handover = backend.handover.clone();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;

    // Eight commands answered among the pushes, one after them all.
    let asked: Vec<CommandId> = (0..9)
        .map(|_| backend.send(Command::Ping, at_now()))
        .collect();
    for id in &asked {
        assert_eq!(read_command(&mut ws).await.req_id, *id);
    }
    let (among, last) = (&asked[..8], asked[8]);

    // The app doesn't poll meanwhile: twice the bound in pushes, an
    // answer every quarter of the bound.
    let pushes = 2 * HANDOVER_LIMIT;
    let mut answers = among.iter();
    for n in 1..=pushes {
        write(&mut ws, revoked(n)).await;
        if n % (HANDOVER_LIMIT / 4) == 0
            && let Some(id) = answers.next()
        {
            write(&mut ws, ok(*id)).await;
        }
    }
    write(&mut ws, ok(last)).await;
    handed_over(&handover, last).await;

    let events = backend.poll(at_now());
    // Every answer, in the order asked: none is ever left out.
    let answered: Vec<CommandId> = events
        .iter()
        .filter_map(|e| match e {
            Event::Reply(id, Ok(Reply::Pong)) => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(answered, asked);
    // The pushes that fit came first and in order; the rest were left out
    // once the queue held the bound.
    let kept: Vec<Event> = events
        .iter()
        .filter(|e| matches!(e, Event::Pushed(_)))
        .cloned()
        .collect();
    let first: Vec<Event> = (1..=kept.len()).map(pushed).collect();
    assert_eq!(kept, first);
    assert!(
        (HANDOVER_LIMIT - among.len()..=HANDOVER_LIMIT).contains(&kept.len()),
        "{} pushes kept",
        kept.len()
    );
    // Exactly one resync, last.
    assert_eq!(events.iter().filter(|e| **e == Event::Resync).count(), 1);
    assert_eq!(events.last(), Some(&Event::Resync));

    // Taken: the connection goes on, and pushes within the bound all come,
    // with no resync.
    let ping = backend.send(Command::Ping, at_now());
    assert_eq!(read_command(&mut ws).await.req_id, ping);
    for n in 1..=10 {
        write(&mut ws, revoked(n)).await;
    }
    write(&mut ws, ok(ping)).await;
    handed_over(&handover, ping).await;
    let mut expected: Vec<Event> = (1..=10).map(pushed).collect();
    expected.push(Event::Reply(ping, Ok(Reply::Pong)));
    assert_eq!(backend.poll(at_now()), expected);
}

/// Workspace `n` as the server has it.
fn workspace(n: usize) -> directory::Workspace {
    directory::Workspace {
        id: id_bytes(n),
        slug: format!("w{n}"),
        name: format!("Workspace {n}"),
        owner_id: ADA.to_vec(),
        ..directory::Workspace::default()
    }
}

/// Workspace `n` made on another device, pushed.
fn created(n: usize) -> Body {
    let payload = directory::WorkspaceCreated {
        workspace: Some(workspace(n)),
    };
    Body::Event(WireEvent {
        session_seq: u64::try_from(n).unwrap(),
        r#type: directory::WORKSPACE_CREATED.to_owned(),
        payload: payload.encode_to_vec(),
        ..WireEvent::default()
    })
}

/// The answer to `fetch_my_workspaces` `id`: the server's list now.
fn listed(id: CommandId, server: &[directory::Workspace]) -> Body {
    let mine = directory::MyWorkspaces {
        workspaces: server.to_vec(),
        policy: None,
    };
    Body::Reply(WireReply {
        req_id: id,
        result: Some(reply::Result::Ok(Any {
            type_url: directory::MY_WORKSPACES_TYPE.to_owned(),
            value: mine.encode_to_vec(),
        })),
    })
}

/// Command `id` answered with `NOT_FOUND` (never retried: answered once).
fn not_found(id: CommandId) -> Body {
    let error = Error {
        code: ErrorCode::NotFound.into(),
        message: "None set.".to_owned(),
        retry_after_ms: 0,
        error_id: String::new(),
    };
    Body::Reply(WireReply {
        req_id: id,
        result: Some(reply::Result::Error(error)),
    })
}

/// Reads the client's commands up to the next of type `kind`; its id.
pub(super) async fn asked_for(ws: &mut Server, kind: &str) -> CommandId {
    loop {
        let command = read_command(ws).await;
        if command.r#type == kind {
            return command.req_id;
        }
    }
}

/// The types of the commands the client sends until it is quiet for
/// `quiet`.
pub(super) async fn sent_until_quiet(ws: &mut Server, quiet: Duration) -> Vec<String> {
    let mut kinds = Vec::new();
    while let Ok(command) = tokio::time::timeout(quiet, read_command(ws)).await {
        kinds.push(command.r#type);
    }
    kinds
}

/// Polls the engine as the app does, at each nudge, until `done`; the
/// notices seen.
pub(super) async fn pump(
    engine: &mut Engine,
    news: &Notify,
    done: impl Fn(&Engine) -> bool,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            notices.extend(engine.poll(at_now()).notices);
            if done(engine) {
                return;
            }
            news.notified().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out; saw {notices:?}"));
    notices
}

fn names(engine: &Engine) -> Vec<String> {
    let list = engine.workspaces().list();
    list.iter().map(|w| w.name.clone()).collect()
}

fn names_of(server: &[directory::Workspace]) -> Vec<String> {
    server.iter().map(|w| w.name.clone()).collect()
}

/// The engine on `backend`, signed in as Ada (`kzs_ada`).
pub(super) fn adas_engine(backend: LiveBackend) -> Engine {
    let account = StoredSession {
        token: "kzs_ada".to_owned(),
        session_id: "s".to_owned(),
        device_id: "d".to_owned(),
        principal: Principal {
            id: PersonId::from_bytes(ADA).to_string(),
            username: "ada".to_owned(),
            username_confirmed: true,
            display_name: "Ada".to_owned(),
        },
    };
    let account = Some(account);
    Engine::new(Box::new(backend), Mode::Live { account })
}

/// The done-when of C11 (plan step C3.4) end to end: the engine falls
/// behind a burst, pushes are left out, the answer it waits for still
/// arrives, and the one resync brings its store to the server's state.
#[tokio::test]
async fn after_the_resync_the_engines_store_is_the_servers() {
    let (base, mut conns) = gateway().await;
    let backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_ada".to_owned())).unwrap();
    let handover = backend.handover.clone();
    let news = backend.news().unwrap();
    let mut engine = adas_engine(backend);
    let mut ws = accept(&mut conns).await;
    assert!(matches!(read(&mut ws).await, Body::Hello(_)));
    let mut signed_in = welcome(25_000);
    if let Body::Welcome(w) = &mut signed_in {
        w.principal_id = ADA.to_vec();
    }
    write(&mut ws, signed_in).await;

    // Welcomed, the engine asks for its lists; the server has one
    // workspace.
    pump(&mut engine, &news, |e| e.status().is_connected()).await;
    let first = asked_for(&mut ws, directory::FETCH_MY_WORKSPACES).await;
    let preferences = asked_for(&mut ws, FETCH_PREFERENCES).await;
    let mut server = vec![workspace(1)];
    write(&mut ws, listed(first, &server)).await;
    pump(&mut engine, &news, |e| e.workspaces().loaded()).await;
    assert_eq!(names(&engine), names_of(&server));

    // The engine doesn't poll while workspaces are made elsewhere, past
    // the bound; then the answer it waits for.
    for n in 2..=HANDOVER_LIMIT + 500 {
        server.push(workspace(n));
        write(&mut ws, created(n)).await;
    }
    write(&mut ws, not_found(preferences)).await;
    handed_over(&handover, preferences).await;

    let update = engine.poll(at_now());
    assert!(
        update
            .notices
            .iter()
            .any(|n| matches!(n, Notice::Replied(id, Err(_)) if *id == preferences)),
        "the answer arrived"
    );
    let shown = names(&engine);
    assert!(shown.len() < server.len(), "pushes were left out");
    assert_eq!(
        shown[..],
        names_of(&server)[..shown.len()],
        "the first ones"
    );

    // The resync: the engine asked for its lists again, and the server's
    // answer is the whole state.
    let again = asked_for(&mut ws, directory::FETCH_MY_WORKSPACES).await;
    write(&mut ws, listed(again, &server)).await;
    pump(&mut engine, &news, |e| !e.workspaces().fetching()).await;
    assert_eq!(names(&engine), names_of(&server), "the server's state");

    // Once: nothing asks for them again.
    engine.poll(at_now());
    let more = sent_until_quiet(&mut ws, Duration::from_millis(300)).await;
    assert!(
        !more
            .iter()
            .any(|kind| kind == directory::FETCH_MY_WORKSPACES),
        "{more:?}"
    );
}
