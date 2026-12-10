//! The retry policy by kind of command (C17 review): a latest-wins
//! command (the subscription, a preferences change) goes again only
//! while it is still the latest of its kind, so an older one never undoes
//! a newer one; `INTERNAL` goes again only for what is safe to repeat.

use kizuna_client_core::backend::preferences::Density;
use kizuna_client_core::backend::{ErrorCode, IdentityReply, Preferences, PreferencesPatch, Reply};
use kizuna_client_engine::{Intent, Notice, Outcome};

use super::retry::api;
use crate::support::commands;
use crate::support::*;

fn density(density: Density) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    patch.set.0.density = Some(density.into());
    patch
}

/// Signed in, the preferences loaded (comfortable), the wire read.
fn loaded() -> (Engine, Script) {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    let fetch = script
        .take_sent()
        .into_iter()
        .find(|(_, c)| *c == commands::preferences())
        .map(|(id, _)| id)
        .unwrap();
    let mut p = Preferences::default();
    p.0.density = Some(Density::Comfortable.into());
    p.0.version = 1;
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Identity(IdentityReply::Preferences(p))),
    ));
    e.poll(at(2));
    script.take_sent();
    (e, script)
}

fn update(e: &mut Engine, to: Density, ms: u64) -> CommandId {
    let Outcome::Sent(id) = e.handle(Intent::UpdatePreferences { patch: density(to) }, at(ms))
    else {
        panic!("sent")
    };
    e.poll(at(ms));
    id
}

fn open(e: &mut Engine, channel: &str, ms: u64) {
    e.handle(
        Intent::OpenChannel {
            channel: ch(channel),
        },
        at(ms),
    );
    e.poll(at(ms));
}

/// The subscribe commands sent since last asked, with their ids.
fn subscribes(script: &Script) -> Vec<(CommandId, Command)> {
    script
        .take_sent()
        .into_iter()
        .filter(|(_, c)| {
            matches!(
                c,
                Command::Messaging(
                    kizuna_client_core::backend::MessagingCommand::SubscribeChannels { .. }
                )
            )
        })
        .collect()
}

/// The latest preferences change goes again; with `INTERNAL` it doesn't
/// (it replaces, but the server may have done part of it): the answer at
/// once.
#[test]
fn the_latest_change_goes_again_but_not_after_internal() {
    let (mut e, script) = loaded();
    let compact = update(&mut e, Density::Compact, 10);
    script.take_sent();
    script.say(Event::Reply(compact, Err(api(ErrorCode::Unavailable))));
    let held = e.poll(at(20));
    assert!(held.notices.is_empty());
    assert_eq!(held.next_wake, Some(at(1_020)));
    e.poll(at(1_020));
    assert_eq!(
        script.take_sent(),
        [(
            compact,
            commands::update_preferences(density(Density::Compact))
        )]
    );

    let internal = api(ErrorCode::Internal);
    script.say(Event::Reply(compact, Err(internal.clone())));
    let update = e.poll(at(1_030));
    assert_eq!(update.notices, [Notice::Replied(compact, Err(internal))]);
    assert_eq!(update.next_wake, None);
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty());
}

/// A change superseded while it waits to go again isn't sent again (it
/// would undo the newer one): the newer one carries its fields, and its
/// answer is the newer one's, here Ok once that lands after a retry.
#[test]
fn a_superseded_preferences_change_is_not_sent_again() {
    let (mut e, script) = loaded();
    let compact = update(&mut e, Density::Compact, 10);
    let down = api(ErrorCode::Unavailable);
    script.say(Event::Reply(compact, Err(down.clone())));
    e.poll(at(20));
    let comfortable = update(&mut e, Density::Comfortable, 30);
    assert_eq!(
        script.take_sent(),
        [
            (
                compact,
                commands::update_preferences(density(Density::Compact))
            ),
            (
                comfortable,
                commands::update_preferences(density(Density::Comfortable))
            ),
        ]
    );
    let update = e.poll(at(1_020));
    assert!(update.notices.is_empty(), "waits for the newer one");
    assert!(script.take_sent().is_empty(), "not sent again");
    // The latest, failing, goes again.
    script.say(Event::Reply(comfortable, Err(down)));
    e.poll(at(1_030));
    e.poll(at(2_030));
    assert_eq!(
        script.take_sent(),
        [(
            comfortable,
            commands::update_preferences(density(Density::Comfortable))
        )]
    );
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(
        Preferences::default(),
    )));
    script.say(Event::Reply(comfortable, landed.clone()));
    let update = e.poll(at(2_040));
    assert_eq!(
        update.notices,
        [
            Notice::Replied(comfortable, landed.clone()),
            Notice::Replied(compact, landed),
        ]
    );
    assert_eq!(
        e.unanswered(),
        1,
        "only the workspaces fetch, never answered here"
    );
}

/// The newer change failing for good is the superseded one's answer too.
#[test]
fn a_superseded_change_fails_as_the_newer_one_does() {
    let (mut e, script) = loaded();
    let compact = update(&mut e, Density::Compact, 10);
    script.say(Event::Reply(compact, Err(api(ErrorCode::Unavailable))));
    e.poll(at(20));
    let comfortable = update(&mut e, Density::Comfortable, 30);
    script.take_sent();
    // INTERNAL: a latest-wins change doesn't go again.
    let internal = api(ErrorCode::Internal);
    script.say(Event::Reply(comfortable, Err(internal.clone())));
    let update = e.poll(at(40));
    assert_eq!(
        update.notices,
        [
            Notice::Replied(comfortable, Err(internal.clone())),
            Notice::Replied(compact, Err(internal)),
        ]
    );
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty());
    assert_eq!(
        e.unanswered(),
        1,
        "only the workspaces fetch, never answered here"
    );
}

/// A change superseded while it waits isn't lost: the newer one carries
/// it (each change goes with those not confirmed yet), so the server ends
/// with both.
#[test]
fn a_superseded_change_s_fields_go_with_the_newer_one() {
    let (mut e, script) = loaded();
    let compact = update(&mut e, Density::Compact, 10);
    script.take_sent();
    script.say(Event::Reply(compact, Err(api(ErrorCode::Unavailable))));
    e.poll(at(20));
    let mut size = PreferencesPatch::default();
    size.set.0.text_size_percent = Some(120);
    let Outcome::Sent(bigger) = e.handle(Intent::UpdatePreferences { patch: size }, at(30)) else {
        panic!("sent")
    };
    e.poll(at(30));
    let mut both = density(Density::Compact);
    both.set.0.text_size_percent = Some(120);
    assert_eq!(
        script.take_sent(),
        [(bigger, commands::update_preferences(both))]
    );
    let mut server = Preferences::default();
    server.0.density = Some(Density::Compact.into());
    server.0.text_size_percent = Some(120);
    server.0.version = 2;
    script.say(Event::Reply(
        bigger,
        Ok(Reply::Identity(IdentityReply::Preferences(server.clone()))),
    ));
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(server.clone())));
    let update = e.poll(at(40));
    assert_eq!(
        update.notices,
        [
            Notice::Replied(bigger, landed.clone()),
            Notice::Replied(compact, landed),
        ],
        "it landed with the newer one"
    );
    assert_eq!(e.poll(at(1_020)).notices, []);
    assert!(script.take_sent().is_empty(), "not sent again");
    assert_eq!(e.settings().preferences(), &server);
}

/// A change still on its way when the newer one carrying it lands: if
/// its own answer is a failure it would go again for, its answer is the
/// newer one's (it landed).
#[test]
fn a_carried_change_failing_after_the_newer_one_landed_is_answered_ok() {
    let (mut e, script) = loaded();
    let compact = update(&mut e, Density::Compact, 10);
    let bigger = update(&mut e, Density::Comfortable, 20);
    script.take_sent();
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(
        Preferences::default(),
    )));
    script.say(Event::Reply(bigger, landed.clone()));
    e.poll(at(30));
    script.say(Event::Reply(compact, Err(api(ErrorCode::Unavailable))));
    let update = e.poll(at(40));
    assert_eq!(update.notices, [Notice::Replied(compact, landed)]);
    assert_eq!(update.next_wake, None);
}

/// A text-size change to `percent`, sent at `ms`.
fn text_size(e: &mut Engine, percent: u32, ms: u64) -> CommandId {
    let mut patch = PreferencesPatch::default();
    patch.set.0.text_size_percent = Some(percent);
    let Outcome::Sent(id) = e.handle(Intent::UpdatePreferences { patch }, at(ms)) else {
        panic!("sent")
    };
    e.poll(at(ms));
    id
}

/// Three changes, the second landing before the third goes: the first
/// was saved with the second, and keeps that answer though the third
/// (which no longer carries it) fails.
#[test]
fn a_change_saved_by_a_second_keeps_ok_when_a_third_fails() {
    let (mut e, script) = loaded();
    let first = update(&mut e, Density::Compact, 10);
    let second = text_size(&mut e, 120, 20);
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(
        Preferences::default(),
    )));
    script.say(Event::Reply(second, landed.clone()));
    e.poll(at(30));
    let third = text_size(&mut e, 130, 40);
    script.take_sent();
    script.say(Event::Reply(first, Err(api(ErrorCode::Unavailable))));
    let update = e.poll(at(50));
    assert_eq!(update.notices, [Notice::Replied(first, landed)]);
    let internal = api(ErrorCode::Internal);
    script.say(Event::Reply(third, Err(internal.clone())));
    let update = e.poll(at(60));
    assert_eq!(update.notices, [Notice::Replied(third, Err(internal))]);
}

/// Three changes all on their way, the first waiting for the third that
/// carries it: the second, which carried it too, lands, and the first is
/// answered so then (it was saved), whatever the third does.
#[test]
fn a_change_carried_by_two_is_saved_when_either_lands() {
    let (mut e, script) = loaded();
    let first = update(&mut e, Density::Compact, 10);
    let second = text_size(&mut e, 120, 20);
    let third = text_size(&mut e, 130, 30);
    script.take_sent();
    script.say(Event::Reply(first, Err(api(ErrorCode::Unavailable))));
    assert_eq!(e.poll(at(40)).notices, [], "it waits for its carrier");
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(
        Preferences::default(),
    )));
    script.say(Event::Reply(second, landed.clone()));
    let update = e.poll(at(50));
    assert_eq!(
        update.notices,
        [
            Notice::Replied(second, landed.clone()),
            Notice::Replied(first, landed),
        ]
    );
    let internal = api(ErrorCode::Internal);
    script.say(Event::Reply(third, Err(internal.clone())));
    let update = e.poll(at(60));
    assert_eq!(update.notices, [Notice::Replied(third, Err(internal))]);
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty(), "nothing went again");
}

/// A carried change's own `INTERNAL` (which a latest-wins change never
/// goes again for) waits for its carrier too: its fields went with it.
#[test]
fn a_carried_change_s_own_internal_waits_for_its_carrier() {
    let (mut e, script) = loaded();
    let first = update(&mut e, Density::Compact, 10);
    let second = text_size(&mut e, 120, 20);
    script.take_sent();
    script.say(Event::Reply(first, Err(api(ErrorCode::Internal))));
    assert_eq!(e.poll(at(30)).notices, []);
    let landed = Ok(Reply::Identity(IdentityReply::Preferences(
        Preferences::default(),
    )));
    script.say(Event::Reply(second, landed.clone()));
    assert_eq!(
        e.poll(at(40)).notices,
        [
            Notice::Replied(second, landed.clone()),
            Notice::Replied(first, landed),
        ]
    );
}

/// A subscription superseded while it waits to go again is answered
/// with its failure, not sent again.
#[test]
fn a_superseded_subscription_is_not_sent_again() {
    let (mut e, script) = signed_in();
    open(&mut e, "general", 0);
    let [(first, _)] = subscribes(&script)[..] else {
        panic!("one subscribe")
    };
    let down = api(ErrorCode::Unavailable);
    script.say(Event::Reply(first, Err(down.clone())));
    e.poll(at(10));
    open(&mut e, "random", 20);
    let [(second, _)] = subscribes(&script)[..] else {
        panic!("one subscribe")
    };
    assert_ne!(first, second);
    let update = e.poll(at(1_010));
    assert!(update.notices.contains(&Notice::Replied(first, Err(down))));
    assert!(subscribes(&script).is_empty(), "not sent again");
}

/// The latest subscription goes again as what is wanted now (the
/// channels, in their order now), not as it first went.
#[test]
fn the_latest_subscription_goes_again_as_wanted_now() {
    let (mut e, script) = signed_in();
    open(&mut e, "general", 0);
    open(&mut e, "random", 1);
    let [(_, _), (latest, ref went)] = subscribes(&script)[..] else {
        panic!("two subscribes")
    };
    assert_eq!(
        *went,
        commands::subscribe(vec![ch("random"), ch("general")])
    );
    script.say(Event::Reply(latest, Err(api(ErrorCode::Unavailable))));
    e.poll(at(10));
    // The same set, the other open now: no new subscription.
    open(&mut e, "general", 20);
    assert!(subscribes(&script).is_empty());
    e.poll(at(1_010));
    assert_eq!(
        subscribes(&script),
        [(
            latest,
            commands::subscribe(vec![ch("general"), ch("random")])
        )]
    );
}
