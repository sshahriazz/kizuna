//! Guards v1 had in the app (C33): what the server says reaches views, and
//! the end of a session wipes what this device kept of the person.

use super::*;

/// A closed port: the sign-out call to the server fails at once.
const BASE: &str = "http://127.0.0.1:9";

/// What this device keeps: the session in the vault, and a state folder of
/// the test's own (named, so tests never share one), gone when the test
/// ends, even a failing one.
struct Kept {
    prefs: Prefs,
    vault: Arc<MemoryVault>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.prefs.dir());
    }
}

/// Device state and the person's state, saved; the session signed in with
/// them, wired as `init_live` wires the app's.
fn signed_in_with_prefs(
    name: &str,
    cx: &mut TestAppContext,
) -> (Entity<Session>, Shared<Event>, Kept) {
    let dir = std::env::temp_dir().join(format!("kizuna-session-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let kept = Kept {
        prefs: Prefs::at(dir),
        vault: Arc::new(MemoryVault::default()),
    };
    kept.prefs.save("shell", &true).unwrap();
    kept.prefs
        .account()
        .save("rail", &vec!["acme".to_owned()])
        .unwrap();
    let (session, inject, _) = signed_in(cx);
    session.update(cx, |s, cx| {
        let account = s.account.clone();
        kept.vault.save(BASE, account.as_ref().unwrap()).unwrap();
        let vault: Arc<dyn Vault> = kept.vault.clone();
        s.attach_live(BASE.into(), vault, Some(kept.prefs.clone()), account, cx);
    });
    (session, inject, kept)
}

/// The person's state and kept session went; the device's state stayed.
fn assert_wiped(kept: &Kept) {
    let prefs = &kept.prefs;
    assert_eq!(prefs.account().load::<Vec<String>>("rail"), None);
    assert!(!prefs.account().dir().exists(), "the folder went");
    assert_eq!(
        prefs.load::<bool>("shell"),
        Some(true),
        "the device's stays"
    );
    assert_eq!(kept.vault.load(BASE), Ok(None), "the keychain entry went");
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
    let (session, inject, kept) = signed_in_with_prefs("signed-out", cx);
    let (heard, _sub) = listen(&session, cx);
    inject
        .borrow_mut()
        .push(Event::SignedOut(SignedOutReason::Revoked));
    session.update(cx, |s, cx| s.retry_now(cx));
    cx.run_until_parked();

    assert_wiped(&kept);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    assert!(
        heard
            .borrow()
            .contains(&SessionEvent::SignedOut(SignedOutReason::Revoked))
    );
}

/// Signing out here wipes it too (v1 did it on every Sign out).
#[gpui::test]
fn signing_out_here_wipes_it_too(cx: &mut TestAppContext) {
    let (session, _, kept) = signed_in_with_prefs("sign-out", cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();

    assert_wiped(&kept);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
}
