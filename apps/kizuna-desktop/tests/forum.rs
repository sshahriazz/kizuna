//! Forum channels, live (S16), headless: the grid. Opening a forum shows its grid in place of
//! messages (also when its kind arrives with the channel list, after a channel screen showed),
//! which loads (the skeleton) then shows its posts as cards under the tag filters, the sort and
//! New post, with a clean tree matching its snapshot, and no message composer; a tag or a sort
//! asks for the first page again; End at the cards asks for the next page, says it is loading,
//! and a failed one says so with Try again; the keyboard moves between the cards and Enter
//! opens a post as its thread in the right panel, titled by it, with no "Also send to"; a
//! connection update redraws neither the grid nor the new post; a private forum's heading says
//! it is private. The new post:
//! `tests/forum_post.rs`.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use forum_world::{
    SEARCH, answer, answer_post, asked, fetch, focused, forum, ideas_window, labelled, open_ideas,
    page, tab_to, tag_id, to_main,
};
use gpui::TestAppContext;
use kizuna_client_core::backend::{ForumCursor, ForumPage, ForumQuery, ForumSort};
use kizuna_feature_forum::names::{FORUM_VIEW, NEW_POST_VIEW};
use kizuna_session::{
    ChannelKind, ChannelList, Command, ConversationCommand, ConversationReply, Event, Push,
    RenderCounts, Reply, WorkspaceChannels,
};
use support::world::{channel, connected, id, region, shell, shell_window, workspace};
use support::{activate, baseline, find, kit, poke, signed_in, snapshot, stage, window};

#[gpui::test]
fn a_forum_shows_its_grid_which_loads_then_shows_its_cards(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    forum(&server, &session, cx);
    let shell = shell(&view, cx);
    open_ideas(&shell, cx);
    assert!(shell.read_with(cx, |s, cx| s.forum_screen(cx).is_some()));
    assert_eq!(asked(&server), ForumQuery::first(id("ideas")));
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Loading posts"),
        "the skeleton shows while the first page loads:\n{}",
        tree.root.outline()
    );
    answer(&server, &session, page(), cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Group", "Filter by tag"),
        ("Button", "New post"),
        ("List", "Posts"),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(labelled(&tree, |l| l.starts_with("Sort")), "{outline}");
    let card = find(&tree, "Button", |l| l.starts_with(SEARCH)).expect("the pinned card");
    assert!(
        card.label.as_deref().unwrap().starts_with(
            "Search as you type, pinned, by Noah Williams, tags: 🎨 Design, Performance, \
             23 replies, 41 votes, last active "
        ),
        "{:?}",
        card.label
    );
    assert!(
        !labelled(&tree, |l| l.contains("Write your post")),
        "a forum has no message composer of its own:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let list = find(&tree, "List", |l| l == "Posts").unwrap();
    baseline::check("forum-posts", &list.outline());
}

#[gpui::test]
fn a_tag_or_a_sort_asks_for_the_first_page_again(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    let screen = shell.read_with(cx, |s, cx| s.forum_screen(cx)).unwrap();

    screen.update(cx, |s, cx| s.toggle_tag(tag_id("Bug"), cx));
    cx.run_until_parked();
    let query = asked(&server);
    assert_eq!(query.tags, [tag_id("Bug")]);
    let empty = ForumPage {
        tags: forum_world::tags(),
        ..ForumPage::default()
    };
    answer(&server, &session, empty, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l == "No posts with these tags"),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Show every post").is_some(),
        "{outline}"
    );

    screen.update(cx, |s, cx| s.set_sort(ForumSort::Votes, cx));
    cx.run_until_parked();
    let query = asked(&server);
    assert_eq!(query.sort, ForumSort::Votes);
    assert_eq!(query.tags, [tag_id("Bug")], "the filter stays");

    screen.update(cx, |s, cx| s.clear_tags(cx));
    cx.run_until_parked();
    assert!(asked(&server).tags.is_empty());
}

#[gpui::test]
fn the_keyboard_opens_a_post_as_its_thread_titled_by_it(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    to_main(&shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Dark mode"));
    cx.simulate_keystrokes("left");
    cx.run_until_parked();

    activate(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    let panel = shell.read_with(cx, |s, _| s.thread_panel().cloned());
    assert!(panel.is_some(), "the post's thread shows");
    assert_eq!(region(&shell, cx), Some("details"));
    answer_post(&server, &session, cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Heading", |l| l == SEARCH).is_some(),
        "the panel is titled by the post:\n{outline}"
    );
    assert!(
        find(&tree, "Label", |l| l == "#ideas · 23 replies").is_some(),
        "{outline}"
    );
    assert!(
        !labelled(&tree, |l| l.starts_with("Also send to")),
        "a forum takes posts only:\n{outline}"
    );
    assert!(
        labelled(&tree, |l| l.contains("Results as each letter goes in.")),
        "the replies show:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

#[gpui::test]
fn a_connection_update_redraws_neither_the_grid_nor_the_new_post(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = ideas_window(cx);
    to_main(&shell, cx);
    tab_to("button:New post", cx);
    activate(cx, "enter");

    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(FORUM_VIEW), "{drawn:?}");
    assert!(drawn.contains_key(NEW_POST_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
}

#[gpui::test]
fn end_at_the_cards_asks_for_the_next_page_and_a_failed_one_says_so(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    forum(&server, &session, cx);
    let shell = shell(&view, cx);
    open_ideas(&shell, cx);
    let mut first = page();
    let last = first.posts.last().unwrap();
    first.next = Some(ForumCursor {
        pinned: false,
        key: last.last_activity_ms,
        post: last.thread.id,
    });
    answer(&server, &session, first, cx);
    to_main(&shell, cx);
    tab_to(&format!("option:{SEARCH}"), cx);

    // End: the last card, near the end, so the next page.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Export to PDF"));
    assert!(asked(&server).after.is_some(), "the next page went");
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Loading more posts…"),
        "{}",
        tree.root.outline()
    );

    let failed = fetch(&server).unwrap();
    let down: kizuna_session::BackendError = kizuna_client_core::backend::ApiError::new(
        kizuna_client_core::backend::ErrorCode::Unavailable,
        "Down.",
    )
    .with_retry_after(kizuna_client_engine::retry::HOLD_MAX.saturating_mul(2))
    .into();
    server.say(Event::Reply(failed, Err(down)));
    poke(&session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l == "Couldn't load more posts."),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "List", |l| l == "Posts").is_some(),
        "the cards stay:\n{outline}"
    );
}

#[gpui::test]
fn the_grid_takes_a_channels_place_when_its_kind_arrives_with_the_list(cx: &mut TestAppContext) {
    // #ideas is opened before the workspace's channels are in: its kind isn't known yet.
    kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("acme"))));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let mut ideas = channel("acme", "ideas", 1);
    open_ideas(&shell, cx);
    let shows = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            (s.channel_screen(cx).is_some(), s.forum_screen(cx).is_some())
        })
    };
    assert_eq!(shows(cx), (true, false), "a channel, as far as is known");

    // The list comes: #ideas is a forum.
    let asked_channels = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        })
        .expect("the shell asked for the channels");
    ideas.kind = ChannelKind::Forum;
    let list = WorkspaceChannels {
        workspace_id: id("acme"),
        categories: Vec::new(),
        channels: vec![channel("acme", "general", 0), ideas],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    };
    server.say(Event::Reply(
        asked_channels,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    poke(&session, cx);
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(
        place,
        Some(kizuna_desktop::shell::Place::Channel(id("ideas")))
    );
    assert_eq!(shows(cx), (false, true), "the grid in its place");
    assert_eq!(asked(&server), ForumQuery::first(id("ideas")));
}

#[gpui::test]
fn a_private_forums_heading_says_it_is_private(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let mut vault = channel("acme", "vault", 2);
    vault.kind = ChannelKind::Forum;
    vault.is_private = true;
    server.say(Event::Pushed(Push::ChannelCreated(vault)));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |n, cx| {
        n.open(kizuna_desktop::shell::Place::Channel(id("vault")), cx)
    });
    cx.run_until_parked();
    // The lock after its name is seen; its name says it (G162).
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Heading", |l| l == "vault, private, All about vault").is_some(),
        "{}",
        tree.root.outline()
    );
}
