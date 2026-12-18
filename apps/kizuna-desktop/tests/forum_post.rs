//! Forum channels, live (S16), headless: the new post. New post opens the right panel with
//! focus on Title, matching its snapshot; the composer's send makes the post with its title and
//! tags, the panel says it is posting until the server has it, then closes with focus back on
//! New post; a send without a title sends nothing and the Title field says why, with focus; a
//! refused post keeps its title and tags and says why, with Try again (the same send again;
//! focus on Close new post, and back on New post once the post goes) and Discard (the composer
//! back, with focus); Close new post gives focus back to New post. The grid: `tests/forum.rs`.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use forum_world::{
    answer_post_sent, focused, ideas_window, labelled, open_new_post, post_sent, tag_id,
    write_and_send,
};
use gpui::TestAppContext;
use kizuna_client_core::backend::NewPost;
use kizuna_client_view::forum::PostState;
use kizuna_session::{Command, MessagingCommand};
use support::world::{id, region};
use support::{activate, baseline, find, snapshot};

#[gpui::test]
fn new_post_starts_one_which_closes_once_the_server_has_it(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(region(&shell, cx), Some("details"));
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let region_node =
        find(&tree, "Complementary", |l| l == "New post").expect("the new post's panel");
    for (role, name) in [
        ("Heading", "New post"),
        ("Button", "Close new post"),
        ("Group", "Tags"),
    ] {
        assert!(
            find(&tree, role, |l| l.starts_with(name)).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(labelled(&tree, |l| l == "#ideas"), "{outline}");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("new-post", &region_node.outline());

    cx.simulate_input("Offline mode");
    panel.update(cx, |p, cx| {
        p.toggle_tag(tag_id("Web"), cx);
        p.toggle_tag(tag_id("Design"), cx);
    });
    write_and_send(&panel, "Work without a connection.", cx);

    let want = NewPost {
        title: "Offline mode".into(),
        tags: vec![tag_id("Design"), tag_id("Web")],
    };
    let posted = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::SendMessage { channel, options, .. })
                if *channel == id("ideas") && options.new_post.as_ref() == Some(&want)
        )
    });
    let posted = posted.expect("the post went with its title and tags");
    assert!(
        shell.read_with(cx, |s, _| s.sizes().right_open),
        "the panel stays while the post is on its way"
    );
    assert_eq!(
        panel.read_with(cx, |p, _| p.state().clone()),
        PostState::Sending
    );
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Posting…"),
        "{}",
        tree.root.outline()
    );

    answer_post_sent(&server, &session, posted, None, cx);
    assert!(
        !shell.read_with(cx, |s, _| s.sizes().right_open),
        "the panel closes once the server has the post"
    );
    assert_eq!(focused(cx).as_deref(), Some("button:New post"));
}

#[gpui::test]
fn a_send_without_a_title_sends_nothing_and_the_title_says_why(cx: &mut TestAppContext) {
    let (shell, server, _session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    write_and_send(&panel, "No title on this one.", cx);
    assert!(post_sent(&server).is_none(), "nothing went");
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
    let error = panel.read_with(cx, |p, cx| {
        p.title().read(cx).editor().read(cx).error().cloned()
    });
    assert_eq!(error.as_deref(), Some("Give the post a title."));
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("Give the post a title.")),
        "the field says why:\n{}",
        tree.root.outline()
    );
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));

    // Typing fixes it: the error goes.
    cx.simulate_input("Dark mode");
    let error = panel.read_with(cx, |p, cx| {
        p.title().read(cx).editor().read(cx).error().cloned()
    });
    assert_eq!(error, None);
}

#[gpui::test]
fn a_refused_post_says_why_with_try_again_and_discard(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    cx.simulate_input("Offline mode");
    panel.update(cx, |p, cx| p.toggle_tag(tag_id("Bug"), cx));
    write_and_send(&panel, "Work without a connection.", cx);
    let posted = post_sent(&server).expect("the post went");
    answer_post_sent(&server, &session, posted, Some("You can't post here."), cx);

    assert!(shell.read_with(cx, |s, _| s.sizes().right_open), "it stays");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l == "Couldn't post. You can't post here."),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Discard").is_some(),
        "{outline}"
    );
    assert_eq!(
        panel.read_with(cx, |p, _| p.chosen().to_vec()),
        [tag_id("Bug")]
    );

    // Try again: on its way again (under the same command, so never posted twice: the
    // engine's and the view model's tests).
    forum_world::tab_to("button:Try again", cx);
    activate(cx, "enter");
    assert_eq!(
        panel.read_with(cx, |p, _| p.state().clone()),
        PostState::Sending
    );
    assert_eq!(
        focused(cx).as_deref(),
        Some("button:Close new post"),
        "Try again gave way to \"Posting…\""
    );
    answer_post_sent(&server, &session, posted, Some("Still no."), cx);

    // Refused again; Discard: the composer comes back; the title and tags stay.
    forum_world::tab_to("button:Discard", cx);
    activate(cx, "enter");
    assert_eq!(
        panel.read_with(cx, |p, _| p.state().clone()),
        PostState::Writing
    );
    assert_eq!(
        focused(cx).as_deref(),
        Some("field:Write your post…"),
        "the composer is back, with focus"
    );
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Form", |l| l == "Start a post").is_some(),
        "the composer is back:\n{}",
        tree.root.outline()
    );
    assert_eq!(
        panel.read_with(cx, |p, _| p.chosen().to_vec()),
        [tag_id("Bug")]
    );
}

#[gpui::test]
fn close_new_post_gives_focus_back_to_new_post(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = ideas_window(cx);
    let _panel = open_new_post(&shell, cx);
    cx.simulate_keystrokes("shift-tab");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("button:Close new post"));
    activate(cx, "enter");
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(focused(cx).as_deref(), Some("button:New post"));

    // The panel open already, on a post's thread opened from its card: New post takes its
    // place, and closing gives focus back to New post (not to the card).
    forum_world::to_main(&shell, cx);
    forum_world::tab_to(&format!("option:{}", forum_world::SEARCH), cx);
    activate(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    let _panel = open_new_post(&shell, cx);
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_none()));
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(focused(cx).as_deref(), Some("button:New post"));
}

#[gpui::test]
fn a_post_that_goes_on_try_again_closes_with_focus_back_on_new_post(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    let panel = open_new_post(&shell, cx);
    cx.simulate_input("Offline mode");
    write_and_send(&panel, "Work without a connection.", cx);
    let posted = post_sent(&server).expect("the post went");
    answer_post_sent(&server, &session, posted, Some("Busy."), cx);
    forum_world::tab_to("button:Try again", cx);
    activate(cx, "enter");
    answer_post_sent(&server, &session, posted, None, cx);
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(focused(cx).as_deref(), Some("button:New post"));
}
