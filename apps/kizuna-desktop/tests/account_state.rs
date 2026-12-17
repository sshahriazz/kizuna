//! F-C33: what this device keeps of the signed-in person (`Prefs::account`) never outlives
//! them. A live session that starts with nobody signed in wipes it at once; a sign-in through
//! the browser wipes it before the session takes the new person; signing out wipes it through
//! the session's own `Prefs`, the ones the app passed to `init_live`. Headless, with the app's
//! real `start_session` and `init_live` on a closed loopback port (nothing reaches a server),
//! the session kept in a memory vault. O5: a start with nobody signed in wipes the server's
//! local databases too (never another server's), but a keychain that can't be read wipes none.

#![allow(clippy::unwrap_used)] // helpers outside #[test] functions too

mod support;

use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::launch::LaunchEvent;
use kizuna_desktop::main_view::MainEvent;
use kizuna_desktop::onboarding::OnboardingEvent;
use kizuna_desktop::{Startup, start_session};
use kizuna_session::{MemoryStores, MemoryVault, Session, StoredSession, Vault};
use support::{Scratch, stage};

/// Nothing listens there: the connection keeps failing, at once.
const CLOSED: &str = "http://127.0.0.1:9";

fn ada() -> StoredSession {
    StoredSession {
        token: "kzs_ada".into(),
        session_id: "s-ada".into(),
        device_id: "d-1".into(),
        principal: kizuna_client_core::sign_in::Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            username_confirmed: true,
            display_name: "Ada".into(),
        },
    }
}

/// The app's startup on [`CLOSED`], keeping its state in `scratch`; `kept`: the session the
/// keychain holds.
fn startup(scratch: &Scratch, kept: Option<StoredSession>) -> Startup {
    let vault = MemoryVault::default();
    if let Some(account) = kept {
        vault.save(CLOSED, &account).unwrap();
    }
    Startup {
        server: Some(CLOSED.to_owned()),
        vault: Arc::new(vault),
        prefs: Some(scratch.0.clone()),
        local: None,
    }
}

/// The session as the app starts it, the person's state saved first. Its connection runs
/// on a thread of its own and wakes the session from there: the test scheduler is told to
/// expect that (GPUI's way of testing with real I/O); what the tests check doesn't depend on
/// when it happens.
fn started(
    scratch: &Scratch,
    kept: Option<StoredSession>,
    cx: &mut TestAppContext,
) -> Entity<Session> {
    cx.executor().allow_parking();
    support::kit(cx);
    scratch.keep_for_the_person();
    let startup = startup(scratch, kept);
    let session = cx.update(|cx| start_session(&startup, cx));
    cx.run_until_parked();
    session
}

/// The app's window on `session`; `prefs`: the window's own (None: only the session has
/// them).
fn window<'a>(
    session: &Entity<Session>,
    prefs: Option<kizuna_session::Prefs>,
    cx: &'a mut TestAppContext,
) -> (Entity<AppView>, &'a mut VisualTestContext) {
    let session = session.clone();
    let (view, cx) = cx.add_window_view(|window, cx| AppView::new(session, prefs, window, cx));
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn starting_with_nobody_signed_in_wipes_the_last_persons_state(cx: &mut TestAppContext) {
    let scratch = Scratch::new("start-signed-out");
    let session = started(&scratch, None, cx);
    assert!(session.read_with(cx, |s, _| s.is_live() && s.account().is_none()));
    assert!(
        !scratch.kept_for_the_person(),
        "wiped as the session started"
    );
}

#[gpui::test]
fn starting_signed_in_keeps_the_persons_state(cx: &mut TestAppContext) {
    let scratch = Scratch::new("start-signed-in");
    let session = started(&scratch, Some(ada()), cx);
    assert!(session.read_with(cx, |s, _| s.account().is_some()));
    assert!(scratch.kept_for_the_person(), "theirs: it stays");
}

#[gpui::test]
fn a_browser_sign_in_wipes_the_last_persons_state_first(cx: &mut TestAppContext) {
    let scratch = Scratch::new("sign-in");
    let session = started(&scratch, None, cx);
    let (view, cx) = window(&session, Some(scratch.0.clone()), cx);
    assert_eq!(stage(&view, cx), "onboarding");
    // Someone's state turns up after the launch (another build, say).
    scratch.keep_for_the_person();

    let onboarding = view.read_with(cx, |v, _| match v.stage() {
        Stage::Onboarding(o) => o.clone(),
        _ => panic!("not onboarding"),
    });
    onboarding.update(cx, |_, cx| cx.emit(OnboardingEvent::SignedIn(ada())));
    cx.run_until_parked();
    assert!(
        !scratch.kept_for_the_person(),
        "wiped before the new person"
    );
    let principal = session.read_with(cx, |s, _| s.account().map(|a| a.principal.id.clone()));
    assert_eq!(
        principal.as_deref(),
        Some(ada().principal.id.as_str()),
        "the session has them"
    );
    assert_eq!(stage(&view, cx), "main");
}

#[gpui::test]
fn signing_out_wipes_through_the_sessions_own_prefs(cx: &mut TestAppContext) {
    let scratch = Scratch::new("sign-out");
    let session = started(&scratch, Some(ada()), cx);
    // The window has no `Prefs`: only the session can wipe.
    let (view, cx) = window(&session, None, cx);
    if stage(&view, cx) == "launch" {
        let screen = view.read_with(cx, |v, _| match v.stage() {
            Stage::Launch(s) => s.clone(),
            _ => unreachable!(),
        });
        screen.update(cx, |_, cx| cx.emit(LaunchEvent::WorkOffline));
        cx.run_until_parked();
    }
    let main = view.read_with(cx, |v, _| match v.stage() {
        Stage::Main(m) => m.clone(),
        _ => panic!("not the main view"),
    });
    assert!(scratch.kept_for_the_person());

    main.update(cx, |_, cx| cx.emit(MainEvent::SignOut));
    cx.run_until_parked();
    assert!(
        !scratch.kept_for_the_person(),
        "the session's Prefs reached init_live"
    );
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    assert_eq!(stage(&view, cx), "onboarding");
}

/// A keychain that can't be read now (locked).
struct Locked;

impl Vault for Locked {
    fn load(&self, _: &str) -> Result<Option<StoredSession>, String> {
        Err("locked".into())
    }

    fn save(&self, _: &str, _: &StoredSession) -> Result<(), String> {
        Err("locked".into())
    }

    fn delete(&self, _: &str) -> Result<(), String> {
        Err("locked".into())
    }

    fn device(&self, _: &str) -> Option<String> {
        None
    }

    fn set_device(&self, _: &str, _: &str) {}
}

/// Someone's database at another server, signed in there.
const ELSEWHERE: &str = "https://elsewhere.example.org";

/// The app started on `vault`, with databases kept from earlier runs here and at another
/// server; whether each is left: (here, elsewhere).
fn databases_left_starting_with(vault: Arc<dyn Vault>, cx: &mut TestAppContext) -> (bool, bool) {
    cx.executor().allow_parking();
    support::kit(cx);
    let stores = MemoryStores::default();
    let person = "00000000-0000-7000-8000-000000000001";
    stores.make(CLOSED, person);
    stores.make(ELSEWHERE, person);
    let startup = Startup {
        server: Some(CLOSED.to_owned()),
        vault,
        prefs: None,
        local: Some(Arc::new(stores.clone())),
    };
    let _session = cx.update(|cx| start_session(&startup, cx));
    cx.run_until_parked();
    (stores.has(CLOSED, person), stores.has(ELSEWHERE, person))
}

/// O5: nobody signed in here, as the keychain says: nothing of anyone's at this server stays;
/// another server's (someone may be signed in there, with sends on their way) does.
#[gpui::test]
fn starting_with_nobody_signed_in_wipes_this_server_s_local_databases(cx: &mut TestAppContext) {
    assert_eq!(
        databases_left_starting_with(Arc::new(MemoryVault::default()), cx),
        (false, true)
    );
}

/// A keychain that can't be read (locked, or an entry that doesn't read back) says nothing
/// about who is signed in: nothing is wiped.
#[gpui::test]
fn a_keychain_that_can_t_be_read_wipes_no_local_database(cx: &mut TestAppContext) {
    assert_eq!(
        databases_left_starting_with(Arc::new(Locked), cx),
        (true, true)
    );
}
