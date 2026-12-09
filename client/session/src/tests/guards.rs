//! Guards v1 had in the app (C33): what the server says reaches views, and
//! the end of a session wipes what this device kept of the person.

use super::*;

/// A fresh state folder for one test (named, so tests never share one).
fn temp_prefs(name: &str) -> Prefs {
    let dir = std::env::temp_dir().join(format!("kizuna-session-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Prefs::at(dir)
}

/// Device state and the person's state, saved; the session signed in with
/// them.
fn signed_in_with_prefs(
    name: &str,
    cx: &mut TestAppContext,
) -> (Entity<Session>, Shared<Event>, Prefs) {
    let prefs = temp_prefs(name);
    prefs.save("shell", &true).unwrap();
    prefs
        .account()
        .save("rail", &vec!["acme".to_owned()])
        .unwrap();
    let (session, inject, _) = signed_in(cx);
    session.update(cx, |s, _| s.prefs = Some(prefs.clone()));
    (session, inject, prefs)
}

/// The person's state went; the device's stayed.
fn assert_wiped(prefs: &Prefs) {
    assert_eq!(prefs.account().load::<Vec<String>>("rail"), None);
    assert!(!prefs.dir().join("account").exists(), "the folder went");
    assert_eq!(
        prefs.load::<bool>("shell"),
        Some(true),
        "the device's stays"
    );
}

/// A build too old for the server: views hear it once, with what to show,
/// and the person stays signed in.
#[gpui::test]
fn update_required_reaches_views(cx: &mut TestAppContext) {
    let (session, inject, _) = signed_in(cx);
    let (heard, _sub) = listen(&session, cx);
    inject.borrow_mut().push(Event::UpdateRequired {
        min_client_version: "0.3.0".into(),
        release_url: "https://example.invalid/kizuna/0.3.0".into(),
    });
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();

    let updates: Vec<_> = heard
        .borrow()
        .iter()
        .filter(|e| matches!(e, SessionEvent::UpdateRequired { .. }))
        .cloned()
        .collect();
    assert_eq!(
        updates,
        vec![SessionEvent::UpdateRequired {
            min_client_version: "0.3.0".into(),
            release_url: "https://example.invalid/kizuna/0.3.0".into(),
        }]
    );
    assert!(session.read_with(cx, |s, _| s.account().is_some()));
    assert!(
        !heard
            .borrow()
            .iter()
            .any(|e| matches!(e, SessionEvent::SignedOut(_))),
        "an update notice doesn't sign out"
    );
}

/// The server ended the session: views hear it, and what this device kept
/// of the person goes with it.
#[gpui::test]
fn signed_out_wipes_the_person_s_local_state(cx: &mut TestAppContext) {
    let (session, inject, prefs) = signed_in_with_prefs("signed-out", cx);
    let (heard, _sub) = listen(&session, cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();

    assert_wiped(&prefs);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    assert!(
        heard
            .borrow()
            .contains(&SessionEvent::SignedOut(SignedOutReason::Revoked))
    );
    let _ = std::fs::remove_dir_all(prefs.dir());
}

/// Signing out here wipes it too (v1 did it on every Sign out).
#[gpui::test]
fn signing_out_here_wipes_it_too(cx: &mut TestAppContext) {
    let (session, _, prefs) = signed_in_with_prefs("sign-out", cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();

    assert_wiped(&prefs);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    let _ = std::fs::remove_dir_all(prefs.dir());
}
