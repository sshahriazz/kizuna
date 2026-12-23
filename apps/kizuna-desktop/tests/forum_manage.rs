//! Changing a forum (G153, G154), headless: a post's actions on its card (right-click,
//! Shift+F10) and in its thread's header, those you may; Edit post sends only what changed,
//! marks a title that breaks the rule, says a refusal and gives focus back; a pin is announced
//! once the server took it; Manage tags renames, moves, adds and removes, marks the tag that
//! breaks a rule, and sends the whole list.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use forum_world::{
    SEARCH, answer_post, focused, ideas_window, labelled, permissions, tab_to, tag_id, tags,
    to_main,
};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    ForumPostChange, ForumPostUpdated, ForumTag, ForumTags, TagDraft,
};
use kizuna_desktop::shell::Shell;
use kizuna_session::{Command, ConversationCommand, ConversationReply, Reply, Session};
use support::admin::{press, refuse};
use support::steps::{answer, down_to, outline, outline_of};
use support::world::id;
use support::{TestServer, activate, baseline, find, snapshot, wait};

fn update_post(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::UpdateForumPost(_))
    )
}

fn set_tags(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::SetForumTags { .. })
    )
}

/// The last change to a post that went.
fn change(server: &TestServer) -> ForumPostChange {
    match server.sent(update_post).and_then(|id| server.command(id)) {
        Some(Command::Conversation(ConversationCommand::UpdateForumPost(change))) => change,
        other => panic!("no change went: {other:?}"),
    }
}

/// The server took the last change: the pinned post is now this.
fn updated(
    title: &str,
    pinned: bool,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let now = ForumPostUpdated {
        forum: id("ideas"),
        post: id("search"),
        title: title.into(),
        tags: vec![tag_id("Design"), tag_id("Performance")],
        pinned_at_ms: pinned.then_some(1),
    };
    let reply = Reply::Conversation(ConversationReply::ForumPostUpdated(now));
    answer(server, session, update_post, reply, cx);
    faded(cx);
}

/// What closed has faded out.
fn faded(cx: &mut VisualTestContext) {
    wait(std::time::Duration::from_millis(500), cx);
}

/// Shift+F10 on the pinned post's card.
fn card_menu(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    to_main(shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
}

fn choose(item: &str, cx: &mut VisualTestContext) {
    down_to(item, cx);
    activate(cx, "enter");
    faded(cx);
}

fn said(session: &Entity<Session>, cx: &VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

/// The menu's items, while it is open.
fn items(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "MenuItem")
        .filter_map(|(_, n)| n.label.clone())
        .collect()
}

#[gpui::test]
fn a_cards_menu_offers_what_you_may(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(false, &server, &session, cx);
    let no_tags = !labelled(&snapshot(cx), |l| l == "Manage tags");
    assert!(no_tags, "not a manager's");
    card_menu(&shell, cx);
    assert_eq!(items(cx), ["Open post"], "someone else's post");
    choose("Open post", cx);
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    answer_post(&server, &session, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Post actions").is_none(),
        "nor in its thread"
    );
}

#[gpui::test]
fn right_click_opens_a_managers_menu_and_a_pin_is_announced(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    let at = cx
        .debug_bounds("forum-card-0")
        .expect("the first card is drawn")
        .center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    let opened = shell.read_with(cx, |s, _| s.thread_panel().is_some());
    assert!(!opened, "a right-click opens no post");
    let name = format!("Post actions: {SEARCH}");
    baseline::check("forum-card-menu", &outline_of("Menu", &name, cx));
    choose("Unpin post", cx);
    let sent = change(&server);
    assert_eq!(sent.pinned, Some(false));
    assert_eq!((sent.title, sent.tags), (None, None));
    assert_eq!(said(&session, cx), None, "not before the server has it");
    updated(SEARCH, false, &server, &session, cx);
    assert_eq!(said(&session, cx).as_deref(), Some("Post unpinned"));

    // From the keyboard; refused, the server's words are said.
    card_menu(&shell, cx);
    choose("Pin post", cx);
    assert_eq!(change(&server).pinned, Some(true));
    refuse(&server, &session, update_post, "Too many pinned posts.", cx);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Too many pinned posts.")
    );
}

#[gpui::test]
fn edit_post_sends_what_changed_and_gives_focus_back(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    let dialogs = shell.read_with(cx, |s, _| s.forum_dialogs().clone());
    let card = format!("option:{SEARCH}");
    card_menu(&shell, cx);
    choose("Edit post…", cx);
    assert_eq!(focused(cx).as_deref(), Some("field:Title"));
    baseline::check("forum-edit-post", &outline_of("Dialog", "Edit post", cx));
    assert!(snapshot(cx).problems().is_empty());

    // Nothing changed: Save closes, nothing goes.
    press("Save", cx);
    faded(cx);
    assert!(!dialogs.read_with(cx, |d, _| d.is_open()));
    assert!(server.sent(update_post).is_none());
    assert_eq!(focused(cx).as_deref(), Some(card.as_str()));

    // No title: said, and nothing goes.
    card_menu(&shell, cx);
    choose("Edit post…", cx);
    cx.simulate_keystrokes("secondary-a backspace enter");
    cx.run_until_parked();
    assert!(server.sent(update_post).is_none());
    assert!(outline(cx).contains("Give the post a title."));

    // A new title, by Enter; refused, it says why and stays; taken, it closes.
    cx.simulate_input("Search while typing");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = change(&server);
    assert_eq!(sent.title.as_deref(), Some("Search while typing"));
    assert_eq!((sent.tags, sent.pinned), (None, None));
    refuse(&server, &session, update_post, "Not now.", cx);
    assert!(outline(cx).contains("Not now."), "{}", outline(cx));
    assert!(dialogs.read_with(cx, |d, _| d.is_open()));
    press("Save", cx);
    assert_eq!(server.all_sent(update_post).len(), 2);
    updated("Search while typing", true, &server, &session, cx);
    assert!(!dialogs.read_with(cx, |d, _| d.is_open()));
    assert_eq!(
        focused(cx).as_deref(),
        Some("option:Search while typing"),
        "focus is back on its card, renamed"
    );
}

#[gpui::test]
fn a_posts_thread_has_its_actions(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);
    activate(cx, "enter");
    answer_post(&server, &session, cx);
    press("Post actions", cx);
    assert_eq!(items(cx), ["Edit post…", "Unpin post"]);
    choose("Edit post…", cx);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Search while typing");
    press("Save", cx);
    assert_eq!(
        change(&server).title.as_deref(),
        Some("Search while typing")
    );
    updated("Search while typing", true, &server, &session, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Post actions").is_some_and(|n| n.focused),
        "focus is back on the button:\n{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "Heading", |l| l == "Search while typing").is_some(),
        "the thread takes the new title:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn manage_tags_sends_the_whole_list(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    let dialogs = shell.read_with(cx, |s, _| s.forum_dialogs().clone());
    to_main(&shell, cx);
    press("Manage tags", cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("forum-tags", &outline_of("Dialog", "Manage tags", cx));
    assert_eq!(focused(cx).as_deref(), Some("field:Tag 1 name"));

    // Down one: said, and its fields are named by their new places.
    press("Actions for Design", cx);
    choose("Move down", cx);
    assert_eq!(said(&session, cx).as_deref(), Some("Design, 2 of 6"));
    // Off the list: the next one's menu has focus.
    press("Actions for Bug", cx);
    choose("Remove tag", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Actions for Docs").is_some_and(|n| n.focused),
        "{}",
        tree.root.outline()
    );
    // One more, named as one there: marked, nothing goes.
    press("Add tag", cx);
    assert_eq!(focused(cx).as_deref(), Some("field:Tag 6 name"));
    cx.simulate_input("mobile");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(server.sent(set_tags).is_none(), "nothing went");
    assert_eq!(focused(cx).as_deref(), Some("field:Tag 6 name"));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Desktop");
    press("Save", cx);

    let kept = |name: &str, emoji: &str| TagDraft {
        id: Some(tag_id(name)),
        name: name.into(),
        emoji: emoji.into(),
    };
    let want = vec![
        kept("Performance", ""),
        kept("Design", "🎨"),
        kept("Docs", ""),
        kept("Mobile", ""),
        kept("Web", ""),
        TagDraft {
            id: None,
            name: "Desktop".into(),
            emoji: String::new(),
        },
    ];
    let sent = server.sent(set_tags).and_then(|id| server.command(id));
    match sent {
        Some(Command::Conversation(ConversationCommand::SetForumTags { forum, tags })) => {
            assert_eq!((forum, tags), (id("ideas"), want));
        }
        other => panic!("no tags went: {other:?}"),
    }
    assert!(dialogs.read_with(cx, |d, _| d.is_open()), "until answered");
    let mut now: Vec<ForumTag> = tags();
    now.retain(|t| t.name != "Bug");
    let now = ForumTags {
        forum: id("ideas"),
        tags: now,
    };
    let reply = Reply::Conversation(ConversationReply::ForumTags(now));
    answer(&server, &session, set_tags, reply, cx);
    faded(cx);
    assert!(!dialogs.read_with(cx, |d, _| d.is_open()));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Manage tags").is_some_and(|n| n.focused),
        "focus is back:\n{}",
        tree.root.outline()
    );
    assert!(!labelled(&tree, |l| l == "Bug"), "the filters follow");
}

#[gpui::test]
fn a_tags_emoji_is_picked_and_removed(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    press("Manage tags", cx);
    press("Emoji for Bug: none", cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Choose a tag emoji"),
        "{}",
        tree.root.outline()
    );
    cx.simulate_input("bug");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    faded(cx);
    let tree = snapshot(cx);
    let button = find(&tree, "Button", |l| {
        l.starts_with("Emoji for Bug: ") && !l.ends_with("none")
    });
    assert!(
        button.is_some_and(|n| n.focused),
        "picked, focus back on it:\n{}",
        tree.root.outline()
    );
    press("Actions for Design", cx);
    choose("Remove emoji", cx);
    assert!(labelled(&snapshot(cx), |l| l == "Emoji for Design: none"));
}
