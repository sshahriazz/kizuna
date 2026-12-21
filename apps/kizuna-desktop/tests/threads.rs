//! Threads, live (S9), headless: ⌘⇧A shows the threads inbox, which loads (the skeleton),
//! then shows its cards with a clean tree matching its snapshot; the keyboard moves between
//! the cards and Enter opens one in the right panel, focus on Close thread, its root over its
//! replies and S5's composer, matching its snapshot; a reply goes to the thread, and to its
//! channel too with "Also send to"; Close thread closes the panel and the thread; Mark all read
//! reads every thread; a connection update redraws neither the inbox nor the thread.

#![allow(clippy::unwrap_used)]

mod support;
mod threads_world;

use gpui::TestAppContext;
use kizuna_desktop::shell::Place;
use kizuna_desktop::shell::names::DETAILS_VIEW;
use kizuna_feature_composer::ComposerView;
use kizuna_feature_messaging::names::{REPLIES_LIST_VIEW, REPLIES_VIEW};
use kizuna_feature_threads::names::{INBOX_VIEW, PANEL_VIEW};
use kizuna_session::{Command, Event, MessagingCommand, RenderCounts};
use support::world::{connected, id, region, shell, shell_window};
use support::{activate, baseline, find, poke, snapshot};
use threads_world::{
    PLAN, answer_inbox, answer_replies, focused, into_the_cards, labelled, open_inbox, people,
};

#[gpui::test]
fn the_shortcut_shows_the_inbox_which_loads_then_shows_its_cards(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Loading threads"),
        "the skeleton shows while the first page loads:\n{}",
        tree.root.outline()
    );
    answer_inbox(&server, &session, cx);
    let shell = shell(&view, cx);
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Threads));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Heading", |l| l == "Threads").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Label", |l| l == "1 with new replies").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Mark all read").is_some(),
        "{outline}"
    );
    let list = find(&tree, "List", |l| l == "Threads you're in").expect("the cards' list");
    let card = find(&tree, "Button", |l| l.starts_with(PLAN)).expect("the newest card");
    assert_eq!(
        card.label.as_deref(),
        Some(
            "#general, Mei Chen: Shall we move the launch to Friday?, 2 replies, \
             last reply 3 minutes ago, unread"
        )
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("threads-inbox", &list.outline());
}

#[gpui::test]
fn the_keyboard_opens_a_thread_in_the_right_panel_and_close_thread_closes_it(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_inbox(&server, &session, cx);
    let shell = shell(&view, cx);
    for _ in 0..3 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    assert_eq!(region(&shell, cx), Some("main"));
    into_the_cards(cx);
    assert_eq!(focused(cx), Some(format!("option:{PLAN}")));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(
        focused(cx).as_deref(),
        Some("option:#general, Mei Chen: Lunch at noon?")
    );
    cx.simulate_keystrokes("up");
    cx.run_until_parked();

    // Enter: the thread shows in the right panel, which opens with focus on Close thread.
    activate(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    assert_eq!(region(&shell, cx), Some("details"));
    assert_eq!(focused(cx).as_deref(), Some("button:Close thread"));
    answer_replies(&server, &session, cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let panel = find(&tree, "Complementary", |l| l == "Thread").expect("the thread's panel");
    for (role, name) in [
        ("Heading", "Thread"),
        ("Label", "#general · 2 replies"),
        ("Button", "Close thread"),
        ("Group", "Mei Chen"),
        ("List", "Replies"),
        ("CheckBox", "Also send to #general"),
    ] {
        assert!(
            find(&tree, role, |l| l.starts_with(name)).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(
        labelled(&tree, |l| l.contains("Friday it is.")),
        "the replies show:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("thread-panel", &panel.outline());

    // Close thread: the panel closes, focus goes back to the card, the thread goes.
    activate(cx, "enter");
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_none()));
    assert_eq!(focused(cx), Some(format!("option:{PLAN}")));
    // ⌘. brings the thread back (owner decision 16), focus on its close button.
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("button:Close thread"));
}

#[gpui::test]
fn mark_all_read_reads_every_thread(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_inbox(&server, &session, cx);
    for _ in 0..3 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    // Tab reaches Mark all read (round the window from the cards, at the latest).
    into_the_cards(cx);
    for _ in 0..40 {
        if focused(cx).as_deref() == Some("button:Mark all read") {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    assert_eq!(focused(cx).as_deref(), Some("button:Mark all read"));
    activate(cx, "enter");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Label", |l| l == "All caught up").is_some(),
        "{outline}"
    );
    assert!(
        !labelled(&tree, |l| l.ends_with(", unread")),
        "no card is unread:\n{outline}"
    );
}

#[gpui::test]
fn a_connection_update_redraws_neither_the_inbox_nor_the_thread(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_inbox(&server, &session, cx);
    for _ in 0..3 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    into_the_cards(cx);
    activate(cx, "enter");
    answer_replies(&server, &session, cx);

    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(INBOX_VIEW), "{drawn:?}");
    assert!(drawn.contains_key(PANEL_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    // An open thread is drawn thin at rest (the panel and the thread arrange again, their
    // replies and composer reused), as the views over the message list are.
    let thin = [DETAILS_VIEW, PANEL_VIEW, REPLIES_VIEW, REPLIES_LIST_VIEW];
    let redrawn: Vec<&str> = support::regions(counts.since(&before))
        .into_iter()
        .filter(|v| !thin.contains(v))
        .collect();
    assert_eq!(redrawn, ["status-bar"]);
}

#[gpui::test]
fn a_reply_goes_to_the_thread_and_to_its_channel_when_asked(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_inbox(&server, &session, cx);
    let shell = shell(&view, cx);
    for _ in 0..3 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    into_the_cards(cx);
    activate(cx, "enter");
    answer_replies(&server, &session, cx);
    let panel = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .expect("the thread shows");
    let composer = panel
        .read_with(cx, |p, _| p.composer().clone())
        .downcast::<ComposerView>()
        .expect("S5's composer");
    assert_eq!(composer.read_with(cx, |c, _| c.channel()), Some(id("plan")));
    let replied = |also: bool| {
        server.sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::SendMessage { channel, options, .. })
                    if *channel == id("plan") && options.also_to_channel == also
            )
        })
    };

    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input("Friday works");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(replied(false).is_some(), "the reply went to the thread");

    panel.update_in(cx, |p, window, cx| p.set_also_send(true, window, cx));
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input("Moving it");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(replied(true).is_some(), "and to #general too");
}
