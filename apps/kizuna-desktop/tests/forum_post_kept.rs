//! A post is never lost, and a thread says which post it is (G154), headless: a new post
//! closed half way comes back with its title, tags and words (New post again, or ⌘.); a post
//! still on its way, or refused, as the panel closed shows over the form ("Not posted yet"),
//! where Edit takes it back to an empty form; Edit on the one just refused gives its words
//! back; a post's thread keeps its title under another filter, and one opened from outside the
//! grid is headed "Post" until its forum says its title.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use forum_world::{
    SEARCH, answer, answer_post_sent, fetches, focused, forum, ideas_window, labelled,
    open_new_post, page, post_sent, tab_to, tag_id, to_main, write_and_send,
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{Body, ForumPage, MessageHit, MessageMatches};
use kizuna_client_view::forum::PostState;
use kizuna_desktop::shell::{Shell, composer_of};
use kizuna_feature_forum::NewPostPanel;
use kizuna_session::{
    ChatMessage, Command, Event, MessageKind, MessagingCommand, MessagingReply, Reply, Session,
};
use support::admin::press;
use support::steps::outline;
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot, wait};

/// The words in the new post's composer.
fn words(panel: &Entity<NewPostPanel>, cx: &VisualTestContext) -> String {
    panel.read_with(cx, |p, cx| {
        let composer = composer_of(p.composer(), cx).unwrap();
        let editor = composer.read(cx).editor().read(cx);
        editor.editor().plain_text()
    })
}

fn title(panel: &Entity<NewPostPanel>, cx: &VisualTestContext) -> String {
    panel.read_with(cx, |p, cx| {
        p.title().read(cx).editor().read(cx).editor().plain_text()
    })
}

/// Writes `text` in the composer without sending it.
fn write(panel: &Entity<NewPostPanel>, text: &str, cx: &mut VisualTestContext) {
    let composer = panel.read_with(cx, |p, cx| composer_of(p.composer(), cx).unwrap());
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input(text);
    cx.run_until_parked();
}

/// ⌘., and its motion.
fn toggle_panel(cx: &mut VisualTestContext) {
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    wait(std::time::Duration::from_millis(500), cx);
}

fn panel_of(shell: &Entity<Shell>, cx: &VisualTestContext) -> Entity<NewPostPanel> {
    shell
        .read_with(cx, |s, _| s.new_post_panel().cloned())
        .expect("the new post shows")
}

/// "Offline mode" (Bug) sent, refused, and the panel closed.
fn refused_and_closed(
    shell: &Entity<Shell>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let panel = open_new_post(shell, cx);
    cx.simulate_input("Offline mode");
    panel.update(cx, |p, cx| p.toggle_tag(tag_id("Bug"), cx));
    write_and_send(&panel, "Work without a connection.", cx);
    let posted = post_sent(server).expect("the post went");
    toggle_panel(cx);
    answer_post_sent(server, session, posted, Some("You can't post here."), cx);
}

#[gpui::test]
fn a_new_post_closed_half_way_comes_back(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    cx.simulate_input("Offline mode");
    panel.update(cx, |p, cx| p.toggle_tag(tag_id("Bug"), cx));
    write(&panel, "Work without a connection.", cx);
    toggle_panel(cx);
    assert!(shell.read_with(cx, |s, _| s.new_post_panel().is_none()));

    let as_it_was = |panel: &Entity<NewPostPanel>, cx: &VisualTestContext| {
        assert_eq!(title(panel, cx), "Offline mode");
        assert_eq!(words(panel, cx), "Work without a connection.");
        let chosen = panel.read_with(cx, |p, _| p.chosen().to_vec());
        assert_eq!(chosen, [tag_id("Bug")]);
    };
    let again = open_new_post(&shell, cx);
    assert_ne!(again.entity_id(), panel.entity_id());
    as_it_was(&again, cx);

    // ⌘. closes it and shows it again.
    toggle_panel(cx);
    toggle_panel(cx);
    as_it_was(&panel_of(&shell, cx), cx);

    // Emptied, nothing is kept.
    let panel = panel_of(&shell, cx);
    panel.update_in(cx, |p, window, cx| {
        p.toggle_tag(tag_id("Bug"), cx);
        let focus = gpui::Focusable::focus_handle(p.title(), cx);
        window.focus(&focus, cx);
    });
    cx.simulate_keystrokes("secondary-a backspace");
    cx.run_until_parked();
    toggle_panel(cx);
    let panel = open_new_post(&shell, cx);
    assert_eq!(title(&panel, cx), "");
}

#[gpui::test]
fn a_post_refused_after_the_panel_closed_waits_over_the_form(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    refused_and_closed(&shell, &server, &session, cx);

    let panel = open_new_post(&shell, cx);
    assert_eq!(title(&panel, cx), "", "the form is a new one");
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let form = find(&tree, "Complementary", |l| l == "New post").unwrap();
    baseline::check("new-post-waiting", &form.outline());

    // Another one half written: Edit waits, and says why.
    cx.simulate_input("Dark mode");
    press("Edit", cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l
            == "Send or clear the post you're writing first."),
        "{}",
        tree.root.outline()
    );
    assert_eq!(title(&panel, cx), "Dark mode", "nothing is replaced");

    // Cleared, Edit takes it back; sent again it is a new send, and only that one.
    panel.update_in(cx, |p, window, cx| {
        let focus = gpui::Focusable::focus_handle(p.title(), cx);
        window.focus(&focus, cx);
    });
    cx.simulate_keystrokes("secondary-a backspace");
    cx.run_until_parked();
    press("Edit", cx);
    assert_eq!(title(&panel, cx), "Offline mode");
    assert_eq!(words(&panel, cx), "Work without a connection.");
    assert_eq!(
        panel.read_with(cx, |p, _| p.chosen().to_vec()),
        [tag_id("Bug")]
    );
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
    assert!(!outline(cx).contains("Not posted yet"), "{}", outline(cx));
    write_and_send(&panel, "", cx);
    assert_eq!(
        panel.read_with(cx, |p, _| p.state().clone()),
        PostState::Sending
    );
}

#[gpui::test]
fn try_again_and_discard_work_from_the_waiting_list(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    refused_and_closed(&shell, &server, &session, cx);
    let _panel = open_new_post(&shell, cx);
    press("Try again", cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close new post"));
    assert!(labelled(&snapshot(cx), |l| l == "Posting…"));
    let posted = post_sent(&server).unwrap();
    answer_post_sent(&server, &session, posted, Some("Still no."), cx);
    press("Discard", cx);
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
    assert!(!outline(cx).contains("Not posted yet"), "{}", outline(cx));
    assert!(
        shell.read_with(cx, |s, _| s.sizes().right_open),
        "the form stays"
    );
}

#[gpui::test]
fn edit_gives_a_refused_posts_words_back(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    cx.simulate_input("Offline mode");
    write_and_send(&panel, "Work without a connection.", cx);
    let posted = post_sent(&server).unwrap();
    answer_post_sent(&server, &session, posted, Some("Too soon."), cx);
    press("Edit", cx);
    assert_eq!(
        panel.read_with(cx, |p, _| p.state().clone()),
        PostState::Writing
    );
    assert_eq!(title(&panel, cx), "Offline mode");
    assert_eq!(words(&panel, cx), "Work without a connection.");
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
}

#[gpui::test]
fn a_posts_thread_keeps_its_title_under_another_filter(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    to_main(&shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);
    activate(cx, "enter");
    let grid = shell.read_with(cx, |s, cx| s.forum_screen(cx)).unwrap();
    grid.update(cx, |s, cx| s.toggle_tag(tag_id("Bug"), cx));
    cx.run_until_parked();
    let none = ForumPage {
        tags: forum_world::tags(),
        ..ForumPage::default()
    };
    answer(&server, &session, none, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Heading", |l| l == SEARCH).is_some(),
        "{}",
        tree.root.outline()
    );
}

/// ⌘F finds a reply in the pinned post of #ideas; Enter opens it.
fn open_found_reply(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    cx.simulate_input("letter");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_))))
        .unwrap();
    let kind = MessageKind::Text(Body::plain("Results as each letter goes in."));
    let hit = MessageHit {
        message: ChatMessage::new(id("search"), id("r1"), 2, id("mateo"), kind, NOW_MS),
        snippet: "Results as each letter goes in.".into(),
        highlights: Vec::new(),
        channel: id("ideas"),
    };
    let matches = MessagingReply::Matches(MessageMatches {
        hits: vec![hit],
        next_cursor: None,
    });
    server.say(Event::Reply(asked, Ok(Reply::Messaging(matches))));
    poke(session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn a_post_opened_from_search_is_headed_post_then_its_title(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    forum(&server, &session, cx);
    let shell = shell(&view, cx);
    assert!(fetches(&server).is_empty());
    open_found_reply(&server, &session, cx);
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    let headed = |name: &str, cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        let found = find(&tree, "Heading", |l| l == name).is_some();
        assert!(found, "headed {name:?}:\n{}", tree.root.outline());
    };
    headed("Post", cx);
    assert_eq!(fetches(&server).len(), 1, "its forum's posts, asked once");
    answer(&server, &session, page(), cx);
    headed(SEARCH, cx);
}
