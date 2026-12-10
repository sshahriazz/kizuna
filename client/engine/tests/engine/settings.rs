//! The person's sessions and preferences (C14's two new topics): each
//! intent and event marks exactly [`Topic::Sessions`] or
//! [`Topic::Preferences`], and what goes is what the store wants.

use kizuna_client_core::backend::preferences::{BAD_TEXT_SIZE, Density};
use kizuna_client_core::backend::{
    ApiError, BackendError, DeviceSession, ErrorCode, IdentityReply, Platform, Preferences,
    PreferencesPatch, Push, Refusal, Reply, RevokeTarget,
};
use kizuna_client_engine::{Intent, Outcome, Topic};

use crate::support::commands;
use crate::support::*;

fn device(name: &str, current: bool) -> DeviceSession {
    DeviceSession {
        id: id(name),
        device_name: name.into(),
        platform: Platform::Macos,
        app_version: "1".into(),
        place: String::new(),
        last_seen_at_ms: 1,
        is_current: current,
    }
}

fn sessions(list: Vec<DeviceSession>) -> Result<Reply, BackendError> {
    Ok(Reply::Identity(IdentityReply::Sessions(list)))
}

fn prefs(density: Density, version: i64) -> Preferences {
    let mut p = Preferences::default();
    p.0.density = Some(density.into());
    p.0.version = version;
    p
}

fn compact() -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.density = Some(Density::Compact.into());
    patch
}

/// Signed in, the list fetched: this Mac, a phone and a tablet.
fn listed() -> (Engine, Script) {
    let (mut e, script) = signed_in();
    assert_eq!(e.handle(Intent::FetchSessions, at(1)), Outcome::Sent(1));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Sessions]);
    script.say(Event::Reply(
        1,
        sessions(vec![
            device("phone", false),
            device("mac", true),
            device("tablet", false),
        ]),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Sessions]);
    script.take_sent();
    (e, script)
}

#[test]
fn the_sessions_list_comes_this_device_first_and_only_when_asked() {
    let (e, _) = listed();
    let names: Vec<&str> = e
        .sessions()
        .list()
        .iter()
        .map(|s| s.device_name.as_str())
        .collect();
    assert_eq!(names, ["mac", "phone", "tablet"]);

    // Nobody signed in: nothing to ask.
    let (mut e, script) = signed_out();
    assert_eq!(e.handle(Intent::FetchSessions, at(1)), Outcome::Unchanged);
    quiet(&mut e, at(1));
    assert!(script.take_sent().is_empty());
}

#[test]
fn signing_others_out_shows_at_once_and_a_refusal_asks_again() {
    let (mut e, script) = listed();
    let Outcome::Sent(revoke) = e.handle(
        Intent::RevokeSessions {
            target: RevokeTarget::AllOthers,
        },
        at(3),
    ) else {
        panic!("sent")
    };
    assert_eq!(e.poll(at(3)).topics, [Topic::Outbox, Topic::Sessions]);
    assert_eq!(e.sessions().list().len(), 1, "off at once");
    assert_eq!(
        script.take_sent(),
        [(revoke, commands::revoke_sessions(RevokeTarget::AllOthers))]
    );
    // Nothing left to sign out.
    assert_eq!(
        e.handle(
            Intent::RevokeSessions {
                target: RevokeTarget::AllOthers
            },
            at(4)
        ),
        Outcome::Unchanged
    );
    // Refused (not a failure the policy retries).
    let down = Err(BackendError::Api(ApiError::new(
        ErrorCode::Forbidden,
        "down",
    )));
    script.say(Event::Reply(revoke, down));
    let update = e.poll(at(5));
    assert_eq!(update.topics, [Topic::Outbox, Topic::Sessions]);
    assert_eq!(
        script
            .take_sent()
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>(),
        [commands::sessions()],
        "what is still signed in comes back"
    );
}

/// C14 review: a revoke made while a fetch of the list is on its way;
/// the fetch's answer (the server's list from before the revoke) doesn't
/// bring the revoked session back.
#[test]
fn a_fetch_on_its_way_never_brings_a_revoked_session_back() {
    let (mut e, script) = listed();
    let Outcome::Sent(fetch) = e.handle(Intent::FetchSessions, at(3)) else {
        panic!("sent")
    };
    let Outcome::Sent(revoke) = e.handle(
        Intent::RevokeSessions {
            target: RevokeTarget::One(id("phone")),
        },
        at(3),
    ) else {
        panic!("sent")
    };
    e.poll(at(3));
    let names = |e: &Engine| -> Vec<String> {
        e.sessions()
            .list()
            .iter()
            .map(|s| s.device_name.clone())
            .collect()
    };
    assert_eq!(names(&e), ["mac", "tablet"], "off at once");
    script.say(Event::Reply(
        fetch,
        sessions(vec![
            device("mac", true),
            device("phone", false),
            device("tablet", false),
        ]),
    ));
    let update = e.poll(at(4));
    assert_eq!(update.topics, [Topic::Outbox], "the list didn't change");
    assert_eq!(names(&e), ["mac", "tablet"]);
    script.say(Event::Reply(
        revoke,
        Ok(Reply::Identity(IdentityReply::SessionsRevoked(1))),
    ));
    e.poll(at(5));
    assert_eq!(names(&e), ["mac", "tablet"]);
}

#[test]
fn other_devices_signing_in_and_out_change_the_list() {
    let (mut e, script) = listed();
    script.say(Event::Pushed(Push::SessionOpened(device("laptop", false))));
    assert_eq!(e.poll(at(3)).topics, [Topic::Sessions]);
    script.say(Event::Pushed(Push::SessionRevoked { id: id("phone") }));
    assert_eq!(e.poll(at(4)).topics, [Topic::Sessions]);
    // This device never leaves the list here.
    script.say(Event::Pushed(Push::SessionRevoked { id: id("mac") }));
    quiet(&mut e, at(5));
}

#[test]
fn once_asked_for_the_list_comes_again_on_each_signed_in_connection() {
    let (mut e, script) = listed();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(3));
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(sent.contains(&commands::sessions()));
    assert!(sent.contains(&commands::preferences()));
}

#[test]
fn preferences_change_at_once_and_take_the_server_s_answer() {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    let fetch = script
        .take_sent()
        .into_iter()
        .find(|(_, c)| *c == commands::preferences())
        .map(|(id, _)| id)
        .unwrap();
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Identity(IdentityReply::Preferences(prefs(
            Density::Comfortable,
            2,
        )))),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Preferences]);
    assert!(e.settings().loaded());

    let Outcome::Sent(update) = e.handle(Intent::UpdatePreferences { patch: compact() }, at(3))
    else {
        panic!("sent")
    };
    assert_eq!(e.poll(at(3)).topics, [Topic::Outbox, Topic::Preferences]);
    assert_eq!(e.settings().preferences().density(), Density::Compact);
    assert_eq!(
        script.take_sent(),
        [(update, commands::update_preferences(compact()))]
    );
    // So already: nothing goes.
    assert_eq!(
        e.handle(Intent::UpdatePreferences { patch: compact() }, at(4)),
        Outcome::Unchanged
    );
    // A broken rule: refused here.
    let mut huge = PreferencesPatch::default();
    huge.set.0.text_size_percent = Some(400);
    assert_eq!(
        e.handle(Intent::UpdatePreferences { patch: huge }, at(4)),
        Outcome::Refused(Refusal::Invalid(BAD_TEXT_SIZE.into()))
    );
    quiet(&mut e, at(4));

    // The answer: the same, with the server's version.
    script.say(Event::Reply(
        update,
        Ok(Reply::Identity(IdentityReply::Preferences(prefs(
            Density::Compact,
            3,
        )))),
    ));
    assert_eq!(e.poll(at(5)).topics, [Topic::Outbox, Topic::Preferences]);
    assert_eq!(e.settings().preferences(), &prefs(Density::Compact, 3));

    // Another device's change, whole; an older one is ignored.
    script.say(Event::Pushed(Push::PreferencesUpdated(prefs(
        Density::Comfortable,
        4,
    ))));
    assert_eq!(e.poll(at(6)).topics, [Topic::Preferences]);
    script.say(Event::Pushed(Push::PreferencesUpdated(prefs(
        Density::Compact,
        3,
    ))));
    quiet(&mut e, at(7));
}

#[test]
fn signing_out_forgets_the_preferences() {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    let fetch = script
        .take_sent()
        .into_iter()
        .find(|(_, c)| *c == commands::preferences())
        .map(|(id, _)| id)
        .unwrap();
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Identity(IdentityReply::Preferences(prefs(
            Density::Compact,
            2,
        )))),
    ));
    e.poll(at(2));
    assert!(e.settings().loaded());

    assert_eq!(e.handle(Intent::SignOut, at(3)), Outcome::Done);
    let update = e.poll(at(3));
    assert!(update.topics.contains(&Topic::Preferences), "{update:?}");
    assert!(!e.settings().loaded());
    assert_eq!(e.settings().preferences(), &Preferences::default());
    // Signed out already: nothing more to forget.
    assert_eq!(e.handle(Intent::SignOut, at(4)), Outcome::Done);
    assert!(!e.poll(at(4)).topics.contains(&Topic::Preferences));
}
