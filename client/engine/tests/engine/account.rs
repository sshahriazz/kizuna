//! Signing in and who is signed in (moved from `kizuna-session`, C14):
//! the session is kept by the host ([`Effect::KeepSession`]), the
//! connection goes on as the new person, and what was known before goes.

use kizuna_client_core::backend::Push;
use kizuna_client_engine::{Effect, Intent, Outcome, Topic};

use crate::support::*;

#[test]
fn signing_in_keeps_the_session_and_starts_afresh() {
    let (mut e, script) = signed_out();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    assert_eq!(
        e.handle(Intent::SignedIn { account: account() }, at(2)),
        Outcome::Done
    );
    let update = e.poll(at(2));
    assert_eq!(
        update.topics,
        [
            Topic::Account,
            Topic::People,
            Topic::Subscriptions,
            Topic::Messages(ch("general"))
        ]
    );
    assert_eq!(update.effects, [Effect::KeepSession { account: account() }]);
    assert_eq!(e.account(), Some(&account()));
    assert_eq!(e.people().me().map(|p| p.id), Some(ada()));
    assert_eq!(
        script.0.borrow().session,
        Some(Some("secret".into())),
        "reconnects as them"
    );
    // The token never shows in a log.
    assert!(!format!("{:?}", update.effects).contains("\"secret\""));
}

#[test]
fn the_simulation_has_nobody_to_sign_in() {
    let (mut e, script) = engine_in(connected(), Mode::Sample);
    assert_eq!(
        e.handle(Intent::SignedIn { account: account() }, at(1)),
        Outcome::Unchanged
    );
    quiet(&mut e, at(1));
    assert_eq!(script.0.borrow().session, None);
}

#[test]
fn a_changed_principal_is_kept_and_an_unchanged_one_is_nothing() {
    let (mut e, _) = signed_in();
    let same = account().principal;
    assert_eq!(
        e.handle(Intent::PrincipalChanged { principal: same }, at(1)),
        Outcome::Unchanged
    );
    quiet(&mut e, at(1));

    let mut renamed = account().principal;
    renamed.display_name = "Ada L.".into();
    assert_eq!(
        e.handle(
            Intent::PrincipalChanged {
                principal: renamed.clone()
            },
            at(2)
        ),
        Outcome::Done
    );
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Account, Topic::People]);
    let mut kept = account();
    kept.principal = renamed;
    assert_eq!(update.effects, [Effect::KeepSession { account: kept }]);
    assert_eq!(e.people().name(ada()), "Ada L.");

    // Nobody signed in: nothing to change.
    let (mut e, _) = signed_out();
    assert_eq!(
        e.handle(
            Intent::PrincipalChanged {
                principal: account().principal
            },
            at(1)
        ),
        Outcome::Unchanged
    );
}

#[test]
fn the_server_ending_the_session_forgets_the_lists_too() {
    let (mut e, script) = signed_in();
    e.handle(Intent::FetchSessions, at(1));
    let session = kizuna_client_core::backend::DeviceSession {
        id: id("mac"),
        device_name: "Mac".into(),
        platform: kizuna_client_core::backend::Platform::Macos,
        app_version: "1".into(),
        place: String::new(),
        last_seen_at_ms: 1,
        is_current: true,
    };
    script.say(Event::Reply(
        1,
        Ok(kizuna_client_core::backend::Reply::Identity(
            kizuna_client_core::backend::IdentityReply::Sessions(vec![session]),
        )),
    ));
    e.poll(at(1));
    assert!(e.sessions().loaded());
    script.say(Event::SignedOut(
        kizuna_client_core::backend::SignedOutReason::Revoked,
    ));
    let update = e.poll(at(2));
    assert!(update.topics.contains(&Topic::Sessions));
    assert!(!e.sessions().loaded() && !e.sessions().wanted());
    // A push for the old person changes nothing now.
    script.say(Event::Pushed(Push::SessionRevoked { id: id("mac") }));
    quiet(&mut e, at(3));
}
