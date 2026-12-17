//! Guards v1 had in the app (C33): what the server says reaches views, the
//! end of a session wipes what this device kept of the person, and a
//! sign-in is kept (C14: the engine's effects, run with the host's vault).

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
/// them, wired as `init_live` wires the app's (the host supplies the
/// vault and the state folder).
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
    kept.vault.save(BASE, &ada()).unwrap();
    let backend = Injecting::new(MockBackend::connected());
    let inject = backend.inject.clone();
    let vault: Arc<dyn Vault> = kept.vault.clone();
    let host = Host {
        base_url: Some(BASE.into()),
        vault: Some(vault),
        prefs: Some(kept.prefs.clone()),
        identity_host: None,
        local: None,
    };
    let session = live_on(Box::new(backend), Some(ada()), host, cx);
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
    let (session, inject) = signed_in(cx);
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

/// Signing in keeps the session in the vault (with this device's id, kept
/// past signing out); a changed username is kept too. The engine decides;
/// the binding runs it with the host's vault and address.
#[gpui::test]
fn signing_in_keeps_the_session_where_the_host_says(cx: &mut TestAppContext) {
    let vault = Arc::new(MemoryVault::default());
    let shared: Arc<dyn Vault> = vault.clone();
    let host = Host {
        base_url: Some(BASE.into()),
        vault: Some(shared),
        ..Host::default()
    };
    let backend = Injecting::new(MockBackend::connected());
    let session = live_on(Box::new(backend), None, host, cx);
    let (heard, _sub) = listen(&session, cx);
    let kept = session.update(cx, |s, cx| s.sign_in_as(ada(), cx));
    assert_eq!(kept, Ok(()));
    assert_eq!(vault.load(BASE), Ok(Some(ada())));
    assert_eq!(vault.device(BASE).as_deref(), Some("d"));
    assert!(heard.borrow().contains(&SessionEvent::Account));
    assert_eq!(
        session.read_with(cx, |s, _| s.people().me().map(|p| p.id)),
        Some(me())
    );

    let mut principal = ada().principal;
    principal.username = "ada.l".into();
    session.update(cx, |s, cx| s.update_principal(principal.clone(), cx));
    let saved = vault.load(BASE).unwrap().unwrap();
    assert_eq!(saved.principal, principal, "kept too");
}
