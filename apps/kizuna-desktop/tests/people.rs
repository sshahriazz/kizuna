//! People, live (S11), headless: the account strip shows your presence only while connected
//! (F-S2 (8)), keeps its height with no screen reader on, and redraws alone for it; the presence picker opens from the keyboard and sets
//! your presence; a message author's name opens their profile popover, which Esc closes; the
//! full profile and the member list open in the right panel with focus on their close
//! buttons, the member list walked with the arrows and Enter opening a profile; the status
//! editor saves what was typed. Each screen's tree is clean and matches its snapshot.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use gpui::{TestAppContext, bounds, point, px, size};
use kizuna_client_core::backend::PresenceState;
use kizuna_desktop::shell::names::{HEADER_VIEW, MAIN_VIEW, RAIL_VIEW, STATUS_BAR_VIEW};
use kizuna_feature_messaging::ChannelEvent;
use kizuna_feature_people::names::STRIP_VIEW;
use kizuna_feature_people::{PeopleEvent, ToggleMembers};
use kizuna_session::{
    Command, ConversationCommand, ConversationReply, Event, IdentityCommand, RenderCounts, Reply,
    Status,
};
use people_world::{
    ada, answer, answer_members, answer_profiles, click, focused, member, people, said,
    say_presence, settle, shows, wide,
};
use support::world::{id, shell, shell_window};
use support::{activate, baseline, poke, snapshot};

#[gpui::test]
fn your_avatar_shows_your_presence_only_while_connected(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    say_presence(&server, &session, ada(), PresenceState::Online, cx);
    let tree = snapshot(cx);
    assert!(
        shows(&tree, "Button", "You: Ada, online"),
        "{}",
        tree.root.outline()
    );

    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    let tree = snapshot(cx);
    assert!(
        shows(&tree, "Button", "You: Ada, offline"),
        "offline while the app isn't connected:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn the_strip_has_its_height_with_no_screen_reader_on(cx: &mut TestAppContext) {
    // A cached view is laid out from its style alone; with no screen reader on the sidebar
    // caches the strip, which once got no height and so never showed (2026-12-21).
    let (_view, server, session, cx) = shell_window(cx);
    say_presence(&server, &session, ada(), PresenceState::Online, cx);
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let strip = cx.debug_bounds("account-strip").expect("the strip drew");
    let window = cx.update(|window, _| window.viewport_size());
    assert!(
        strip.size.height > px(30.) && strip.size.width > px(180.),
        "the strip spans the sidebar: {strip:?}"
    );
    // Laid out with no room, it drew below the window's bottom edge.
    assert!(
        strip.bottom() <= window.height,
        "the strip {strip:?} is inside the window ({window:?})"
    );
}

#[gpui::test]
fn a_presence_change_redraws_the_strip_not_the_rest(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    say_presence(&server, &session, ada(), PresenceState::Online, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key(STRIP_VIEW));

    let before = counts.snapshot();
    say_presence(&server, &session, ada(), PresenceState::Idle, cx);
    let redrawn = counts.since(&before);
    assert!(redrawn.contains_key(STRIP_VIEW), "{redrawn:?}");
    for quiet in [RAIL_VIEW, HEADER_VIEW, MAIN_VIEW, STATUS_BAR_VIEW] {
        assert!(!redrawn.contains_key(quiet), "{quiet} redrew: {redrawn:?}");
    }
}

#[gpui::test]
fn the_presence_picker_opens_from_the_keyboard_and_sets_your_presence(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    say_presence(&server, &session, ada(), PresenceState::Online, cx);
    let shell = shell(&view, cx);
    let strip = cx.update(|_, cx| shell.read(cx).account_strip(cx));
    let button = strip.read_with(cx, |s, _| s.focus().clone());
    cx.update(|window, cx| window.focus(&button, cx));
    activate(cx, "enter");

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Menu", "Your account"),
        ("MenuItemRadio", "Online"),
        ("MenuItemRadio", "Away"),
        ("MenuItemRadio", "Do not disturb"),
        ("MenuItemRadio", "Appear offline"),
        ("MenuItem", "Set a status…"),
        ("MenuItem", "Do not disturb schedule…"),
        ("MenuItem", "Sign out"),
    ] {
        assert!(
            shows(&tree, role, name),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("people-picker", &outline);

    // Opened from the keyboard, Online is highlighted: ↓ to Away, Enter.
    activate(cx, "down");
    activate(cx, "enter");
    let sent = server.sent(|c| {
        matches!(c, Command::Identity(IdentityCommand::SetPresence(change))
            if change.state == Some(PresenceState::Idle))
    });
    assert!(sent.is_some(), "Away was sent");
    assert!(
        cx.update(|window, _| button.is_focused(window)),
        "focus is back on your avatar"
    );
}

#[gpui::test]
fn an_authors_name_opens_their_profile_which_esc_closes(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    wide(cx);
    let shell = shell(&view, cx);
    let screen = cx
        .update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("#general is open");
    // What the name link in a message's row says when pressed.
    let at = bounds(point(px(420.0), px(240.0)), size(px(60.0), px(20.0)));
    screen.update(cx, |_, cx| {
        cx.emit(ChannelEvent::Profile {
            person: id("mateo"),
            at,
        });
    });
    cx.run_until_parked();
    let people = people(&shell, cx);
    assert!(
        people.read_with(cx, |p, _| p.card().is_some()),
        "the popover opened"
    );

    answer_profiles(&server, &session, cx);
    answer_members(true, vec![member("mateo", "Mateo")], &server, &session, cx);
    say_presence(&server, &session, id("mateo"), PresenceState::Online, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Heading", "Mateo"),
        ("Link", "View full profile"),
        ("Button", "Message"),
        ("Button", "Copy username"),
    ] {
        assert!(
            shows(&tree, role, name),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(
        said(&tree, |l| l.contains("local time")),
        "their local time shows:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("people-card", &outline);

    activate(cx, "escape");
    assert!(
        people.read_with(cx, |p, _| p.card().is_none()),
        "Esc closed it"
    );
}

#[gpui::test]
fn the_full_profile_opens_in_the_right_panel_and_closes(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    wide(cx);
    let shell = shell(&view, cx);
    let people = people(&shell, cx);
    cx.update(|window, cx| {
        people.update(cx, |p, cx| {
            let event = PeopleEvent::FullProfile {
                person: id("mateo"),
                workspace: Some(id("acme")),
            };
            p.ask(event, window, cx);
        });
    });
    settle(cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close profile"));

    answer_profiles(&server, &session, cx);
    answer_members(true, vec![member("mateo", "Mateo")], &server, &session, cx);
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchCommonChannels { .. })
            )
        },
        Reply::Conversation(ConversationReply::CommonChannels(vec![id("general")])),
        cx,
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Heading", "Profile"),
        ("Heading", "Mateo"),
        ("Button", "Close profile"),
        ("Heading", "Channels in common"),
    ] {
        assert!(
            shows(&tree, role, name),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(said(&tree, |l| l.contains("Asia/Tokyo")), "{outline}");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("people-profile", &outline);

    // Its close button closes the panel; ⌘. then shows the details again.
    activate(cx, "enter");
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    settle(cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close details"));
}

#[gpui::test]
fn the_member_list_opens_from_the_header_and_walks_with_the_keys(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    wide(cx);
    let shell = shell(&view, cx);
    cx.dispatch_action(ToggleMembers);
    settle(cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close members"));
    let tree = snapshot(cx);
    assert!(
        shows(&tree, "Button", "Members, 3") && said(&tree, |l| l == "Loading members"),
        "the list loads, the header's button pressed:\n{}",
        tree.root.outline()
    );

    let members = vec![
        member("ada", "Ada"),
        member("mateo", "Mateo"),
        member("lars", "Lars"),
    ];
    answer_members(false, members, &server, &session, cx);
    say_presence(&server, &session, id("mateo"), PresenceState::Online, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(shows(&tree, "TextInput", "Find a member"), "{outline}");
    assert!(shows(&tree, "ListItem", "Mateo, online"), "{outline}");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("people-members", &outline);

    // Tab to the find field, ↓ into the list, ↓ to the next member, Enter: their profile.
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("list:Members"));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    activate(cx, "enter");
    let people = people(&shell, cx);
    assert!(
        people.read_with(cx, |p, _| p.card().is_some()),
        "Enter opened the member's profile"
    );

    // The Members button again closes the panel.
    activate(cx, "escape");
    cx.dispatch_action(ToggleMembers);
    settle(cx);
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
}

#[gpui::test]
fn the_status_editor_saves_what_was_typed(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let people = people(&shell, cx);
    cx.update(|window, cx| people.update(cx, |p, cx| p.edit_status(window, cx)));
    cx.run_until_parked();
    assert!(people.read_with(cx, |p, _| p.editing_status()));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Dialog", "Set a status"),
        ("Button", "Emoji: 💬"),
        ("TextInput", "Status"),
        ("ComboBox", "Clear after"),
        ("Button", "Save"),
        ("Button", "Cancel"),
    ] {
        assert!(
            shows(&tree, role, name),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("people-status", &outline);

    // Focus is in the field: type, then Save.
    cx.simulate_input("Focus time");
    click(cx, "status-save");
    let sent = server.sent(
        |c| matches!(c, Command::Identity(IdentityCommand::SetStatus(s)) if s.text == "Focus time"),
    );
    assert!(sent.is_some(), "the status was sent");
}
