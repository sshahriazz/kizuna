//! Channels, headless (S14): the workspace menu creates a channel, which opens (a forum as its
//! grid); the browser lists the workspace's channels and Enter joins one; the right panel's
//! details ask for the open channel's only while they show, and archive asks first; the
//! header's Pinned messages shows the pins panel; Saved shows its tabs; a channel's menu stars
//! it into Starred at once and a category's header collapses it. All by keyboard, with
//! accessibility baselines; a connection update redraws neither the details, the pins nor
//! Saved.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::{Category, ChannelDetails, LayoutPatch, Pin};
use kizuna_desktop::shell::Place;
use kizuna_feature_channels::{ShowDetails, TogglePins};
use kizuna_session::{
    ChannelKind, ChatMessage, Command, ConversationCommand, ConversationReply, Event,
    IdentityCommand, MessageKind, MessagingCommand, MessagingReply, RenderCounts, Reply,
};
use support::steps::{answer, down_to, me, outline, outline_of, tab_to};
use support::world::{channel, connected, id, shell, shell_window};
use support::{NOW_MS, activate, baseline, find, poke, snapshot};

/// #general's details: Ada may manage it.
fn details(name: &str) -> Reply {
    let mut found = channel("acme", name, 0);
    found.created_by = Some(me());
    Reply::Conversation(ConversationReply::Details(Box::new(ChannelDetails {
        channel: found,
        created_by_name: "Ada".into(),
        can_manage: true,
        everyone: true,
        members: Vec::new(),
        next_post_at_ms: None,
    })))
}

const fn asked_details(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::FetchChannelDetails { .. })
    )
}

#[gpui::test]
fn the_workspace_menu_creates_a_channel_which_opens(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    tab_to("Button", |l| l == "acme: workspace menu", cx);
    activate(cx, "enter");
    down_to("Create channel", cx);
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check(
        "channels-create",
        &outline_of("Dialog", "Create a channel", cx),
    );
    // Focus starts in the name field.
    cx.simulate_input("launch");
    activate(cx, "enter");
    let made = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::CreateChannel { name, private, .. })
                    if name == "launch" && !private
            )
        })
        .expect("the channel was asked for");
    server.say(Event::Reply(
        made,
        Ok(Reply::Conversation(ConversationReply::ChannelCreated(
            channel("acme", "launch", 2),
        ))),
    ));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Channel(id("launch"))));
    assert!(
        find(&snapshot(cx), "Dialog", |_| true).is_none(),
        "the dialog closed"
    );
}

#[gpui::test]
fn a_forum_made_in_the_create_dialog_opens_as_its_grid(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    tab_to("Button", |l| l == "acme: workspace menu", cx);
    activate(cx, "enter");
    down_to("Create channel", cx);
    activate(cx, "enter");
    cx.simulate_input("ideas");
    // The type: Tab lands on the chosen Text; → chooses Forum.
    tab_to("RadioButton", |l| l == "Text", cx);
    activate(cx, "right");
    let tree = snapshot(cx);
    let forum = find(&tree, "RadioButton", |l| l == "Forum").expect("the Forum kind");
    assert!(
        forum.focused && forum.outline().contains("toggled true"),
        "Forum is chosen:\n{}",
        tree.root.outline()
    );
    tab_to("Button", |l| l == "Create", cx);
    activate(cx, "enter");
    let made = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::CreateChannel { name, kind, .. })
                    if name == "ideas" && *kind == ChannelKind::Forum
            )
        })
        .expect("a forum was asked for");
    let mut ideas = channel("acme", "ideas", 2);
    ideas.kind = ChannelKind::Forum;
    server.say(Event::Reply(
        made,
        Ok(Reply::Conversation(ConversationReply::ChannelCreated(
            ideas,
        ))),
    ));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let forum = shell.read_with(cx, |s, cx| s.nav().read(cx).forum());
    assert_eq!(forum, Some(id("ideas")), "it opens as a forum");
    assert!(
        shell.read_with(cx, |s, cx| s.forum_screen(cx).is_some()),
        "the grid shows, not a channel's messages:\n{}",
        outline(cx)
    );
    assert!(
        server
            .sent(|c| matches!(
                c,
                Command::Conversation(ConversationCommand::FetchForumPosts(q))
                    if q.forum == id("ideas")
            ))
            .is_some(),
        "the grid asks for its posts"
    );
}

#[gpui::test]
fn the_browser_lists_the_channels_and_enter_joins_one(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::BrowseChannels, cx));
    });
    cx.run_until_parked();
    let mut random = channel("acme", "random", 2);
    random.joined = false;
    let found = vec![
        channel("acme", "design", 1),
        channel("acme", "general", 0),
        random,
    ];
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::BrowseChannels { query, .. })
                    if query.is_empty()
            )
        },
        Reply::Conversation(ConversationReply::Browsed {
            workspace: id("acme"),
            channels: found,
        }),
        cx,
    );
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("channels-browse", &outline_of("Main", "Conversation", cx));
    tab_to("ListBoxOption", |l| l.starts_with("design"), cx);
    for _ in 0..3 {
        if find(&snapshot(cx), "ListBoxOption", |l| l.starts_with("random"))
            .is_some_and(|n| n.focused)
        {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    let joined = server.sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::JoinChannel { channel })
                if *channel == id("random")
        )
    });
    assert!(joined.is_some(), "{}", outline(cx));
}

#[gpui::test]
fn the_details_ask_only_while_they_show_and_archive_asks_first(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    });
    cx.run_until_parked();
    assert!(
        server.sent(asked_details).is_none(),
        "not asked while hidden"
    );
    cx.dispatch_action(ShowDetails);
    cx.run_until_parked();
    answer(&server, &session, asked_details, details("design"), cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    assert!(
        find(&tree, "Button", |l| l == "Edit channel").is_some(),
        "{}",
        tree.root.outline()
    );
    baseline::check(
        "channels-details",
        &outline_of("Complementary", "Details", cx),
    );
    tab_to("Button", |l| l == "Archive channel", cx);
    activate(cx, "enter");
    assert!(
        find(&snapshot(cx), "AlertDialog", |l| l == "Archive #design?").is_some(),
        "{}",
        outline(cx)
    );
    // Focus starts on Cancel; Archive channel is next.
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    activate(cx, "enter");
    let archived = server.sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::ArchiveChannel { channel })
                if *channel == id("design")
        )
    });
    assert!(archived.is_some(), "{}", outline(cx));
}

#[gpui::test]
fn pinned_messages_show_in_the_right_panel(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    cx.dispatch_action(TogglePins);
    cx.run_until_parked();
    let message = ChatMessage::new(
        id("general"),
        id("pinned"),
        4,
        me(),
        MessageKind::Text(kizuna_client_core::backend::Body::plain("Launch is Friday")),
        NOW_MS - 3_600_000,
    );
    let pins = vec![Pin {
        message,
        pinned_by: Some(me()),
        pinned_at_ms: NOW_MS - 60_000,
    }];
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchPins { channel })
                    if *channel == id("general")
            )
        },
        Reply::Messaging(MessagingReply::Pins(pins)),
        cx,
    );
    // A connection update redraws only the status bar, not the pins (counted before the tree
    // is read: reading it turns on the test platform's accessibility).
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key("channel-pins"), "drawn");
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check(
        "channels-pins",
        &outline_of("Complementary", "Pinned messages", cx),
    );

    // Pinned messages again closes the panel.
    cx.dispatch_action(TogglePins);
    cx.run_until_parked();
    assert!(find(&snapshot(cx), "Complementary", |_| true).is_none());
}

#[gpui::test]
fn saved_shows_its_tabs_and_asks_for_each(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav().update(cx, |n, cx| n.open(Place::Saved, cx))
    });
    cx.run_until_parked();
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchSaved(query)) if !query.done
            )
        },
        Reply::Messaging(MessagingReply::SavedPage(Default::default())),
        cx,
    );

    // A connection update never redraws it (counted before the tree is read).
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key("saved"), "drawn");
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("channels-saved", &outline_of("Main", "Conversation", cx));

    tab_to("Tab", |l| l == "Saved", cx);
    cx.simulate_keystrokes("right right");
    cx.run_until_parked();
    let scheduled =
        server.sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchScheduled)));
    assert!(scheduled.is_some(), "{}", outline(cx));
}

#[gpui::test]
fn a_channels_menu_stars_it_at_once(cx: &mut TestAppContext) {
    let (_view, server, _session, cx) = shell_window(cx);
    tab_to("TreeItem", |l| l == "general", cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-f10");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "MenuItem", |l| l == "Star").is_some(),
        "{}",
        tree.root.outline()
    );
    down_to("Star", cx);
    activate(cx, "enter");
    let starred = server.sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdateLayout(_))));
    assert!(starred.is_some(), "{}", outline(cx));
    // Shown at once: #design under Starred.
    let tree = snapshot(cx);
    assert!(
        find(&tree, "TreeItem", |l| l.starts_with("Starred")).is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_categorys_header_collapses_it(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    let product = Category {
        id: id("product"),
        workspace_id: id("acme"),
        name: "Product".into(),
        position: 0,
    };
    let mut roadmap = channel("acme", "roadmap", 2);
    roadmap.category_id = Some(id("product"));
    session.update(cx, |s, cx| {
        s.handle(
            kizuna_session::Intent::FetchChannels {
                workspace: id("acme"),
            },
            cx,
        );
    });
    let list = kizuna_session::WorkspaceChannels {
        workspace_id: id("acme"),
        categories: vec![product],
        channels: vec![
            channel("acme", "general", 0),
            channel("acme", "design", 1),
            roadmap,
        ],
        channel_list: kizuna_session::ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: true,
    };
    answer(
        &server,
        &session,
        |c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        },
        Reply::Conversation(ConversationReply::Channels(list)),
        cx,
    );
    assert!(
        find(&snapshot(cx), "TreeItem", |l| l == "roadmap").is_some(),
        "{}",
        outline(cx)
    );
    tab_to("TreeItem", |l| l == "general", cx);
    for _ in 0..4 {
        if find(&snapshot(cx), "TreeItem", |l| l.starts_with("Product")).is_some_and(|n| n.focused)
        {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    let folded = server.sent(|c| {
        matches!(c, Command::Identity(IdentityCommand::UpdateLayout(patch)) if *patch != LayoutPatch::default())
    });
    assert!(folded.is_some(), "{}", outline(cx));
    let tree = snapshot(cx);
    let header = find(&tree, "TreeItem", |l| l.starts_with("Product")).unwrap();
    assert!(
        header.states.iter().any(|s| s == "collapsed"),
        "{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "TreeItem", |l| l == "roadmap").is_none(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn the_saved_shortcut_opens_saved(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    // The sidebar's rows are one Tab stop: Saved is two above #general, over Browse channels.
    tab_to("TreeItem", |l| l == "general", cx);
    cx.simulate_keystrokes("up up");
    cx.run_until_parked();
    activate(cx, "enter");
    let shell = shell(&view, cx);
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Saved));
}

#[gpui::test]
fn the_browse_channels_shortcut_opens_the_browser(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    tab_to("TreeItem", |l| l == "general", cx);
    // Up from the first channel: the shortcuts, the last of them Browse channels (G146).
    let on = |cx: &mut gpui::VisualTestContext| {
        snapshot(cx)
            .root
            .walk()
            .into_iter()
            .any(|(_, n)| n.focused && n.label.as_deref() == Some("Browse channels"))
    };
    for _ in 0..6 {
        if on(cx) {
            break;
        }
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
    }
    assert!(on(cx), "{}", outline(cx));
    activate(cx, "enter");
    let place = shell(&view, cx).read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::BrowseChannels));
}
