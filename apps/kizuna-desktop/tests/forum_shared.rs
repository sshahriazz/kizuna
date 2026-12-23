//! Changing a forum that isn't all there, or that others change meanwhile, headless: Manage
//! tags is offered only once the forum's tags are known, and its Save keeps what someone else
//! did while it was open; Edit post sends only what this person changed.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use forum_world::{
    SEARCH, answer, fetch, forum, ideas_window, labelled, open_ideas, page, permissions, tab_to,
    tag_id, tags, to_main,
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{
    ApiError, BackendError, ErrorCode, ForumPostChange, ForumPostUpdated, ForumTag, ForumTagId,
    ForumTags, PersonId, Refusal, ServerInfo, SessionStart, Status, TagDraft,
};
use kizuna_client_view::forum::words;
use kizuna_desktop::shell::Shell;
use kizuna_session::{Command, ConversationCommand, Event, Push, Session};
use support::admin::press;
use support::steps::down_to;
use support::world::{connected, id, shell, shell_window};
use support::{TestServer, activate, poke, snapshot, wait};

fn set_tags(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::SetForumTags { .. })
    )
}

/// The tags last sent, if any went.
fn sent_tags(server: &TestServer) -> Option<Vec<TagDraft>> {
    match server.sent(set_tags).and_then(|id| server.command(id)) {
        Some(Command::Conversation(ConversationCommand::SetForumTags { tags, .. })) => Some(tags),
        _ => None,
    }
}

/// The post change last sent, if any went.
fn sent_change(server: &TestServer) -> Option<ForumPostChange> {
    let update = |c: &Command| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::UpdateForumPost(_))
        )
    };
    match server.sent(update).and_then(|id| server.command(id)) {
        Some(Command::Conversation(ConversationCommand::UpdateForumPost(change))) => Some(change),
        _ => None,
    }
}

fn tag(name: &str) -> ForumTag {
    ForumTag {
        id: tag_id(name),
        channel: id("ideas"),
        name: name.into(),
        emoji: String::new(),
        position: 0,
    }
}

/// Someone else set the forum's tags to `now`.
fn tags_now(
    now: Vec<ForumTag>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Pushed(Push::ForumTagsUpdated(ForumTags {
        forum: id("ideas"),
        tags: now,
    })));
    poke(session, cx);
}

/// Someone else changed the pinned post.
fn post_now(
    title: &str,
    tags: &[&str],
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Pushed(Push::ForumPostUpdated(ForumPostUpdated {
        forum: id("ideas"),
        post: id("search"),
        title: title.into(),
        tags: tags.iter().map(|t| tag_id(t)).collect(),
        pinned_at_ms: Some(1),
    })));
    poke(session, cx);
}

fn faded(cx: &mut VisualTestContext) {
    wait(std::time::Duration::from_millis(500), cx);
}

fn is_open(shell: &Entity<Shell>, cx: &VisualTestContext) -> bool {
    shell.read_with(cx, |s, cx| s.forum_dialogs().read(cx).is_open())
}

fn offered(cx: &mut VisualTestContext) -> bool {
    labelled(&snapshot(cx), |l| l == "Manage tags")
}

#[gpui::test]
fn manage_tags_is_offered_once_the_tags_are_known(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1200.0)));
    forum(&server, &session, cx);
    let shell = shell(&view, cx);
    open_ideas(&shell, cx);
    permissions(true, &server, &session, cx);
    assert!(!offered(cx), "the first page is on its way");
    // Nor by any other way in.
    let dialogs = shell.read_with(cx, |s, _| s.forum_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| d.manage_tags(id("ideas"), window, cx));
    cx.run_until_parked();
    assert!(!is_open(&shell, cx), "nothing to change yet");

    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "No.").into();
    server.say(Event::Reply(fetch(&server).unwrap(), Err(refused)));
    poke(&session, cx);
    assert!(!offered(cx), "the first page failed");

    press("Try again", cx);
    answer(&server, &session, page(), cx);
    assert!(offered(cx), "known now");
    // Another sort is on its way: they are still known.
    let screen = shell.read_with(cx, |s, cx| s.forum_screen(cx)).unwrap();
    screen.update(cx, |s, cx| {
        s.set_sort(kizuna_client_view::forum::ForumSort::Newest, cx);
    });
    cx.run_until_parked();
    assert!(offered(cx));
}

#[gpui::test]
fn a_page_arriving_while_manage_tags_is_open_changes_nothing(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    let screen = shell.read_with(cx, |s, cx| s.forum_screen(cx)).unwrap();
    screen.update(cx, |s, cx| {
        s.set_sort(kizuna_client_view::forum::ForumSort::Newest, cx);
    });
    press("Manage tags", cx);
    let mut fresh = page();
    fresh.tags.push(tag("Extra"));
    answer(&server, &session, fresh, cx);
    press("Save", cx);
    faded(cx);
    assert_eq!(sent_tags(&server), None, "nothing was changed here");
    assert!(!is_open(&shell, cx));
}

#[gpui::test]
fn an_untouched_save_keeps_another_managers_tag(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    press("Manage tags", cx);
    let mut now = tags();
    now.push(tag("Extra"));
    tags_now(now, &server, &session, cx);
    press("Save", cx);
    faded(cx);
    assert_eq!(sent_tags(&server), None);
    assert!(!is_open(&shell, cx), "it just closes");
}

#[gpui::test]
fn a_changed_list_is_merged_with_another_managers(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    press("Manage tags", cx);
    press("Actions for Bug", cx);
    down_to("Remove tag", cx);
    activate(cx, "enter");
    faded(cx);
    // Meanwhile someone adds Extra and deletes Docs.
    let changed = |cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        assert!(tree.problems().is_empty(), "{:?}", tree.problems());
        labelled(&tree, |l| l == words::TAGS_CHANGED)
    };
    assert!(!changed(cx));
    let mut now = tags();
    now.retain(|t| t.name != "Docs");
    now.push(tag("Extra"));
    tags_now(now.clone(), &server, &session, cx);
    assert!(changed(cx), "it is said");
    press("Save", cx);
    let sent = sent_tags(&server).expect("it went");
    let ids: Vec<Option<ForumTagId>> = sent.iter().map(|t| t.id).collect();
    let want = ["Design", "Performance", "Mobile", "Web", "Extra"].map(|n| Some(tag_id(n)));
    assert_eq!(ids, want, "Bug alone goes; Extra stays");
    now.retain(|t| t.name != "Bug");
    tags_now(now, &server, &session, cx);
    assert!(
        !changed(cx),
        "this person's own change isn't someone else's"
    );
}

/// Saved offline, or just back, nothing goes and nothing typed is lost: the dialog says why.
/// Once the forum's page is in, Save keeps the tag someone added meanwhile.
#[gpui::test]
fn tags_saved_around_a_drop_wait_in_the_dialog(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    press("Manage tags", cx);
    press("Actions for Bug", cx);
    down_to("Remove tag", cx);
    activate(cx, "enter");
    faded(cx);
    let save = |why: &str, cx: &mut VisualTestContext| {
        press("Save", cx);
        faded(cx);
        let tree = snapshot(cx);
        assert!(tree.problems().is_empty(), "{:?}", tree.problems());
        assert!(labelled(&tree, |l| l == why), "it says why: {why}");
        assert!(is_open(&shell, cx), "it stays open");
        assert!(!labelled(&tree, |l| l == "Actions for Bug"), "as it was");
    };
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    save(words::TAGS_OFFLINE, cx);

    // In the smallest window the list scrolls: the reason is in sight, not under its end.
    cx.simulate_resize(size(px(360.0), px(480.0)));
    cx.run_until_parked();
    let why = cx.debug_bounds("tags-refused").expect("drawn");
    assert!(why.bottom() < px(480.0), "{why:?}");
    cx.simulate_resize(size(px(1600.0), px(1200.0)));
    cx.run_until_parked();

    // Back, in a new session: its page is on its way, and fails.
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: std::time::Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(PersonId::parse(support::arrival::ADA).unwrap()),
        start: SessionStart::New,
        presence_kept: false,
    }));
    server.say(Event::Status(connected(12)));
    poke(&session, cx);
    save(words::TAGS_UNSURE, cx);
    let no: BackendError = ApiError::new(ErrorCode::Forbidden, "No.").into();
    let failed = fetch(&server).unwrap();
    server.say(Event::Reply(failed, Err(no)));
    poke(&session, cx);
    save(words::TAGS_UNSURE, cx);
    assert_ne!(fetch(&server), Some(failed), "Save asks for it again");
    assert_eq!(sent_tags(&server), None, "the old list never went");

    let mut fresh = page();
    fresh.tags.push(tag("Extra"));
    answer(&server, &session, fresh, cx);
    let tree = snapshot(cx);
    assert!(!labelled(&tree, |l| l == words::TAGS_UNSURE), "known now");
    assert!(labelled(&tree, |l| l == words::TAGS_CHANGED));
    press("Save", cx);
    let sent = sent_tags(&server).expect("it went");
    let ids: Vec<Option<ForumTagId>> = sent.iter().map(|t| t.id).collect();
    assert!(ids.contains(&Some(tag_id("Extra"))), "theirs stays");
    assert!(!ids.contains(&Some(tag_id("Bug"))), "Bug goes");

    // The connection drops before the answer: it can't say whether it was done.
    let asked = server.sent(set_tags).unwrap();
    server.say(Event::Reply(asked, Err(Refusal::NotConnected.into())));
    poke(&session, cx);
    faded(cx);
    assert!(is_open(&shell, cx));
    assert!(labelled(&snapshot(cx), |l| l == words::TAGS_DROPPED));
}

#[gpui::test]
fn an_edit_leaves_what_someone_else_changed(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    permissions(true, &server, &session, cx);
    to_main(&shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    down_to("Edit post…", cx);
    activate(cx, "enter");
    faded(cx);
    // Someone renames it and takes a tag off; this person adds one.
    post_now("Search, as you type", &["Design"], &server, &session, cx);
    let form = shell.read_with(cx, |s, cx| s.forum_dialogs().read(cx).post_form().cloned());
    form.unwrap()
        .update(cx, |f, cx| f.toggle_tag(tag_id("Web"), cx));
    press("Save", cx);
    let sent = sent_change(&server).expect("it went");
    assert_eq!(sent.title, None, "the title is theirs");
    assert_eq!(sent.tags, Some(vec![tag_id("Design"), tag_id("Web")]));
}
