//! A DM's and a group's details in the right panel (G151), headless: the person with their
//! presence, username and status, or everyone in the group; their buttons open the profile,
//! the pins, the files and the DM dialogs; its people are watched only while it shows, and a
//! change to one redraws it alone.

#![allow(clippy::unwrap_used)]

mod dms_world;
mod support;

use std::time::Duration;

use dms_world::{dm_window, presence};
use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{CustomStatus, MediaCommand, PresenceState};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_channels::ShowDetails;
use kizuna_feature_channels::names::DM_DETAILS_VIEW;
use kizuna_session::{
    Command, Event, IdentityCommand, MessagingCommand, Push, RenderCounts, Session,
};
use support::admin::press;
use support::steps::{outline, outline_of};
use support::world::{connected, id, shell};
use support::{NOW_MS, TestServer, baseline, find, poke, snapshot, wait};

/// `channel` open with its details beside it.
fn open<'a>(
    channel: &str,
    cx: &'a mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &'a mut VisualTestContext,
) {
    let (view, server, session, cx) = dm_window(cx);
    let mut aiko = kizuna_session::Profile::new(id("aiko"), "aiko", "Aiko");
    aiko.status = Some(CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: Some(NOW_MS + 30_000),
    });
    server.say(Event::Pushed(Push::ProfileUpdated(aiko)));
    poke(&session, cx);
    let at = id(channel);
    shell(&view, cx).update(cx, |s, cx| {
        s.nav().update(cx, |nav, cx| nav.open(Place::Dm(at), cx));
    });
    cx.dispatch_action(ShowDetails);
    wait(Duration::from_secs(2), cx);
    (view, server, session, cx)
}

fn has(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some()
}

#[gpui::test]
fn a_dms_details_say_who_it_is_and_lead_on(cx: &mut TestAppContext) {
    let (view, server, session, cx) = open("with-aiko", cx);
    // A presence change draws it; a connection update doesn't (counted before the tree is
    // read, which turns accessibility on).
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    server.say(Event::Pushed(Push::PresenceChanged(presence(
        "aiko",
        PresenceState::Online,
    ))));
    poke(&session, cx);
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    assert_eq!(support::regions(counts.since(&before)), ["status-bar"]);
    let before = counts.snapshot();
    server.say(Event::Pushed(Push::PresenceChanged(presence(
        "aiko",
        PresenceState::Idle,
    ))));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert_eq!(redrawn.get(DM_DETAILS_VIEW), Some(&1), "{redrawn:?}");

    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let all = outline_of("Complementary", "Details", cx);
    for words in ["Aiko", "@aiko", "Away · 🎧 Heads down"] {
        assert!(all.contains(words), "{words}:\n{all}");
    }
    baseline::check("dm-details", &all);

    // The status runs out by itself while it shows... its server time is the clock's: fixed
    // here, so only that nothing is asked as minutes pass.
    let sent = server.all_sent(|_| true).len();
    wait(Duration::from_secs(180), cx);
    let asked = server.all_sent(|_| true).len() - sent;
    assert!(asked <= 3, "minutes ask nothing of the server: {asked}");

    press("Files", cx);
    wait(Duration::from_secs(2), cx);
    let files = server.sent(|c| {
        matches!(c, Command::Media(MediaCommand::FetchChannelFiles(q)) if q.channel == id("with-aiko"))
    });
    assert!(
        files.is_some() && has("Complementary", "Files", cx),
        "{}",
        outline(cx)
    );
    cx.dispatch_action(ShowDetails);
    wait(Duration::from_secs(2), cx);
    press("Pinned messages", cx);
    wait(Duration::from_secs(2), cx);
    let pins = server.sent(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchPins { channel }) if *channel == id("with-aiko"))
    });
    assert!(pins.is_some(), "{}", outline(cx));
    cx.dispatch_action(ShowDetails);
    wait(Duration::from_secs(2), cx);
    press("View full profile", cx);
    wait(Duration::from_secs(2), cx);
    assert!(has("Button", "Close profile", cx), "{}", outline(cx));
    let open = shell(&view, cx).read_with(cx, |s, _| s.sizes().right_open);
    assert!(open);
}

#[gpui::test]
fn a_groups_details_list_everyone_and_change_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = open("plans", cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check(
        "dm-details-group",
        &outline_of("Complementary", "Details", cx),
    );
    for (button, dialog) in [
        ("Add people", "Add people"),
        ("Rename group", "Rename group"),
    ] {
        let details = "Complementary";
        assert!(has(details, "Details", cx));
        press_in_details(button, cx);
        assert!(has("Dialog", dialog, cx), "{button}:\n{}", outline(cx));
        assert_eq!(
            has("Label", "They can read everything already said here.", cx),
            button == "Add people",
            "{}",
            outline(cx)
        );
        cx.simulate_keystrokes("escape");
        wait(Duration::from_secs(2), cx);
    }

    // Its people are watched while it shows, and not once it is closed.
    let watched = |server: &TestServer| {
        let last = server
            .sent(|c| {
                matches!(
                    c,
                    Command::Identity(IdentityCommand::SubscribePresence { .. })
                )
            })
            .unwrap();
        match server.command(last) {
            Some(Command::Identity(IdentityCommand::SubscribePresence { people })) => people,
            _ => panic!("a watch"),
        }
    };
    assert!(watched(&server).contains(&id("priya")));
    shell(&view, cx).update(cx, |s, cx| {
        s.nav()
            .update(cx, |nav, cx| nav.open(Place::Channel(id("general")), cx));
    });
    wait(Duration::from_secs(2), cx);
    poke(&session, cx);
    assert!(
        find(&snapshot(cx), "List", |l| l == "People in it").is_none(),
        "{}",
        outline(cx)
    );
}

/// Presses the details panel's button `name` (the header may have one of the same name).
fn press_in_details(name: &str, cx: &mut VisualTestContext) {
    support::steps::tab_to("Button", |l| l == "Close details", cx);
    for _ in 0..20 {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        let here = snapshot(cx)
            .root
            .walk()
            .into_iter()
            .any(|(_, n)| n.focused && n.label.as_deref() == Some(name));
        if here {
            support::activate(cx, "enter");
            return;
        }
    }
    panic!("{name} never took focus:\n{}", outline(cx));
}

/// Add people in a 1:1 DM starts a group of its own: nothing said here is shown to anyone.
#[gpui::test]
fn adding_to_a_dm_says_nothing_of_its_past(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = open("with-aiko", cx);
    press_in_details("Add people", cx);
    assert!(has("Dialog", "New message", cx), "{}", outline(cx));
    assert!(!outline(cx).contains("They can read"), "{}", outline(cx));
}
