//! Each person's local database (O5, F-O4): opened for whoever is signed
//! in as the session starts and after a sign-in, one per person per server,
//! wiped when their session ends, a locked keychain never stops the app,
//! and one whose key is gone waits for the person to start fresh (G84). What the engine keeps in it is the engine's tests'
//! (`client/engine/tests/engine/snapshots.rs`).

use super::*;

/// A closed port: nothing reaches a server.
const BASE: &str = "http://127.0.0.1:9";

/// Bob, a second person on the same device.
const BOB: &str = "00000000-0000-7000-8000-0000000000b0";

fn bob() -> StoredSession {
    let mut bob = ada();
    bob.token = "t-bob".into();
    bob.principal.id = BOB.into();
    bob.principal.username = "bob".into();
    bob.principal.display_name = "Bob".into();
    bob
}

/// A live session at `base` with `stores` as the device's databases.
fn live_with(
    stores: &MemoryStores,
    base: &str,
    account: Option<StoredSession>,
    cx: &mut TestAppContext,
) -> Entity<Session> {
    let host = Host {
        base_url: Some(base.into()),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    live_on(
        Box::new(Injecting::new(MockBackend::connected())),
        account,
        host,
        cx,
    )
}

fn opened(at: &str, person: &str) -> (String, String) {
    (at.to_owned(), person.to_owned())
}

/// Signed in at launch: their database opens before anything else.
#[gpui::test]
fn the_signed_in_person_s_database_opens_as_the_session_starts(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let _session = live_with(&stores, BASE, Some(ada()), cx);
    assert_eq!(stores.opened(), vec![opened(BASE, ME)]);
    assert!(stores.has(BASE, ME));
}

/// Nobody signed in: nothing opens.
#[gpui::test]
fn nobody_signed_in_opens_nothing(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let _session = live_with(&stores, BASE, None, cx);
    assert!(stores.opened().is_empty());
}

/// Signing out wipes Ada's; Bob signing in next gets his own, empty.
#[gpui::test]
fn signing_out_wipes_it_and_the_next_person_gets_their_own(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let session = live_with(&stores, BASE, Some(ada()), cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();
    assert!(!stores.has(BASE, ME), "Ada's went with her session");

    let kept = session.update(cx, |s, cx| s.sign_in_as(bob(), cx));
    assert_eq!(kept, Ok(()));
    assert_eq!(stores.opened(), vec![opened(BASE, ME), opened(BASE, BOB)]);
    assert!(stores.has(BASE, BOB));
    assert!(!stores.has(BASE, ME));
    assert!(!session.read_with(cx, |s, _| s.opened_from_cache()));
}

/// Signing in as someone else straight away wipes the one before too.
#[gpui::test]
fn signing_in_as_someone_else_wipes_the_one_before(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let session = live_with(&stores, BASE, Some(ada()), cx);
    session.update(cx, |s, cx| s.sign_in_as(bob(), cx)).unwrap();
    assert!(!stores.has(BASE, ME));
    assert!(stores.has(BASE, BOB));
}

/// The server ending the session wipes it as signing out does.
#[gpui::test]
fn the_server_ending_the_session_wipes_it(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let backend = Injecting::new(MockBackend::connected());
    let inject = backend.inject.clone();
    let host = Host {
        base_url: Some(BASE.into()),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    let session = live_on(Box::new(backend), Some(ada()), host, cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();
    assert!(!stores.has(BASE, ME));
}

/// The same person on another server has another database; the first
/// stays.
#[gpui::test]
fn another_server_is_another_database(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let other = "http://127.0.0.1:10";
    let _first = live_with(&stores, BASE, Some(ada()), cx);
    let _second = live_with(&stores, other, Some(ada()), cx);
    assert_eq!(stores.opened(), vec![opened(BASE, ME), opened(other, ME)]);
    assert!(stores.has(BASE, ME) && stores.has(other, ME));
}

/// The keychain locked: nothing opens, the session runs on (the outbox in
/// memory), and signing out still works.
#[gpui::test]
fn a_locked_keychain_never_stops_the_app(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    stores.lock_keychain(true);
    let session = live_with(&stores, BASE, Some(ada()), cx);
    settle(cx);
    assert!(stores.opened().is_empty());
    assert!(session.read_with(cx, |s, _| s.account().is_some()));
    assert!(!session.read_with(cx, |s, _| s.opened_from_cache()));
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
}

fn acme() -> Workspace {
    Workspace {
        id: Id::from_bytes(*b"acme............"),
        slug: "acme".into(),
        name: "acme".into(),
        kind: WorkspaceKind::Team,
        owner_id: me(),
        default_channel: None,
        member_count: 1,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: kizuna_client_core::backend::WorkspaceAbout::default(),
    }
}

/// What one run kept, the next opens on (the rail before any answer).
#[gpui::test]
fn the_next_run_opens_on_what_this_one_kept(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let backend = Injecting::new(MockBackend::connected());
    let inject = backend.inject.clone();
    let host = Host {
        base_url: Some(BASE.into()),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    let first = live_on(Box::new(backend), Some(ada()), host, cx);
    inject
        .borrow_mut()
        .push(Event::Pushed(Push::WorkspaceCreated(acme())));
    first.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();
    assert!(
        first.read_with(cx, |s, _| s.workspaces().get(acme().id).is_some()),
        "the server said so"
    );
    first.update(cx, |s, _| s.keep_snapshots_now());

    let next = live_with(&stores, BASE, Some(ada()), cx);
    assert!(next.read_with(cx, |s, _| s.opened_from_cache()));
    assert!(next.read_with(cx, |s, _| s.workspaces().get(acme().id).is_some()));
}

/// Ada's database is there from an earlier run, but the keychain is
/// locked: the session can't open it, and still wipes it when she goes
/// (F-O4 (2)).
fn locked_with_ada_s_kept(
    cx: &mut TestAppContext,
) -> (MemoryStores, Entity<Session>, Shared<Event>) {
    let stores = MemoryStores::default();
    stores.make(BASE, ME);
    stores.lock_keychain(true);
    let backend = Injecting::new(MockBackend::connected());
    let inject = backend.inject.clone();
    let host = Host {
        base_url: Some(BASE.into()),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    let session = live_on(Box::new(backend), Some(ada()), host, cx);
    assert!(stores.opened().is_empty() && stores.has(BASE, ME));
    (stores, session, inject)
}

#[gpui::test]
fn signing_out_wipes_a_database_that_couldn_t_be_opened(cx: &mut TestAppContext) {
    let (stores, session, _) = locked_with_ada_s_kept(cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();
    assert!(!stores.has(BASE, ME));
}

#[gpui::test]
fn the_server_ending_the_session_wipes_one_that_couldn_t_be_opened(cx: &mut TestAppContext) {
    let (stores, session, inject) = locked_with_ada_s_kept(cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();
    assert!(!stores.has(BASE, ME));
}

/// A vault that can't keep anything (the keychain refused).
struct Refusing;

impl Vault for Refusing {
    fn load(&self, _: &str) -> Result<Option<StoredSession>, String> {
        Ok(None)
    }

    fn save(&self, _: &str, _: &StoredSession) -> Result<(), String> {
        Err("the keychain said no".into())
    }

    fn delete(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn device(&self, _: &str) -> Option<String> {
        None
    }

    fn set_device(&self, _: &str, _: &str) {}
}

/// Signed in, but the session couldn't be kept: the next launch is signed
/// out, so the database goes as the app quits instead of being written.
#[gpui::test]
fn a_session_that_couldn_t_be_kept_leaves_nothing_at_quit(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let host = Host {
        base_url: Some(BASE.into()),
        vault: Some(Arc::new(Refusing)),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    let backend = Injecting::new(MockBackend::connected());
    let session = live_on(Box::new(backend), None, host, cx);
    let kept = session.update(cx, |s, cx| s.sign_in_as(ada(), cx));
    assert!(kept.is_err(), "not kept");
    assert!(stores.has(BASE, ME), "opened for the run");
    session.update(cx, |s, cx| s.at_quit(cx));
    assert!(!stores.has(BASE, ME));
}

/// Kept: quitting writes, and the database stays.
#[gpui::test]
fn a_kept_session_s_database_stays_at_quit(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let session = live_with(&stores, BASE, Some(ada()), cx);
    session.update(cx, |s, cx| s.at_quit(cx));
    assert!(stores.has(BASE, ME));
}

/// A changed name the vault couldn't keep leaves the session it holds
/// usable: the database stays at quit.
#[gpui::test]
fn a_name_change_that_couldn_t_be_kept_leaves_the_database(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    let host = Host {
        base_url: Some(BASE.into()),
        vault: Some(Arc::new(Refusing)),
        local: Some(Arc::new(stores.clone())),
        ..Host::default()
    };
    let backend = Injecting::new(MockBackend::connected());
    let session = live_on(Box::new(backend), Some(ada()), host, cx);
    let mut principal = ada().principal;
    principal.username = "ada.l".into();
    session.update(cx, |s, cx| s.update_principal(principal, cx));
    session.update(cx, |s, cx| s.at_quit(cx));
    assert!(stores.has(BASE, ME));
}

/// Ada's database is there but its key is gone from the keychain (G84):
/// it is kept, untouched, and the session says so; she chooses to start
/// fresh, and from then on what she sends is kept in a new one.
#[gpui::test]
fn a_database_whose_key_is_gone_waits_for_the_person_to_start_fresh(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    stores.lose_key(BASE, ME);
    let session = live_with(&stores, BASE, Some(ada()), cx);
    assert!(session.read_with(cx, |s, _| s.local_lost()));
    assert!(stores.has(BASE, ME), "never wiped by itself");
    assert!(session.read_with(cx, |s, _| s.account().is_some()));

    let (heard, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.start_local_over(cx));
    assert!(!session.read_with(cx, |s, _| s.local_lost()));
    assert!(heard.borrow().contains(&SessionEvent::LocalLost));
    assert!(stores.has(BASE, ME), "made again, empty");
    assert_eq!(stores.opened(), vec![opened(BASE, ME), opened(BASE, ME)]);

    // Once is enough: starting over again does nothing.
    session.update(cx, |s, cx| s.start_local_over(cx));
    assert_eq!(stores.opened().len(), 2);
}

/// Kept rather than started over: the next launch asks again.
#[gpui::test]
fn a_database_kept_unread_is_asked_about_at_the_next_launch(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    stores.lose_key(BASE, ME);
    let first = live_with(&stores, BASE, Some(ada()), cx);
    assert!(first.read_with(cx, |s, _| s.local_lost()));
    first.update(cx, |s, cx| s.at_quit(cx));
    assert!(stores.has(BASE, ME));

    let next = live_with(&stores, BASE, Some(ada()), cx);
    assert!(next.read_with(cx, |s, _| s.local_lost()));
}

/// Signing out wipes one that couldn't be read too, and nothing is lost
/// any more.
#[gpui::test]
fn signing_out_wipes_a_database_whose_key_is_gone(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    stores.lose_key(BASE, ME);
    let session = live_with(&stores, BASE, Some(ada()), cx);
    let (heard, _sub) = listen(&session, cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();
    assert!(!stores.has(BASE, ME));
    assert!(!session.read_with(cx, |s, _| s.local_lost()));
    assert!(heard.borrow().contains(&SessionEvent::LocalLost));
}

/// A locked keychain isn't a lost key: nothing to start over.
#[gpui::test]
fn a_locked_keychain_is_not_a_lost_database(cx: &mut TestAppContext) {
    let (_stores, session, _) = locked_with_ada_s_kept(cx);
    assert!(!session.read_with(cx, |s, _| s.local_lost()));
}

/// M3: a launch with nobody signed in wipes the server's databases, but
/// keeps one whose key is gone; that person is asked at their next
/// sign-in.
#[gpui::test]
fn a_database_whose_key_is_gone_outlives_a_signed_out_launch(cx: &mut TestAppContext) {
    let stores = MemoryStores::default();
    stores.lose_key(BASE, ME);
    stores.make(BASE, BOB);
    LocalStores::wipe_server(&stores, BASE).unwrap();
    assert!(stores.has(BASE, ME), "kept");
    assert!(!stores.has(BASE, BOB));

    let session = live_with(&stores, BASE, None, cx);
    session.update(cx, |s, cx| s.sign_in_as(ada(), cx)).unwrap();
    assert!(session.read_with(cx, |s, _| s.local_lost()), "asked now");
}
