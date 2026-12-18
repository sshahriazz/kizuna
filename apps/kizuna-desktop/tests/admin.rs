//! Workspace settings and Discover, headless (S18): the workspace menu's "Workspace settings"
//! opens them in place of the sidebar and the main pane, with focus on Overview in their
//! navigation; F6 moves between the navigation and the page; Esc closes them and focus goes
//! back to the menu's button. Roles show the hierarchy, the editor and the matrix; an access
//! push redraws the roles page alone. Discover lists communities, previews one and joins it.
//! With accessibility baselines.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, DiscoverListing, Role, Roles, WorkspaceCategory,
    WorkspaceGrant, WorkspacePreview,
};
use kizuna_desktop::shell::Place;
use kizuna_feature_admin::Page;
use kizuna_feature_workspaces::OpenWorkspaceSettings;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, Push, RenderCounts, Reply, Session,
};
use support::world::{connected, id, region, shell, shell_window, workspace};
use support::{TestServer, activate, baseline, find, poke, snapshot};

/// The server answers the last command `which` picks with `reply`.
fn answer(
    server: &TestServer,
    session: &gpui::Entity<Session>,
    which: impl Fn(&Command) -> bool,
    reply: Reply,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(which).expect("the command went");
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

/// The outline of the node with `role` named `name`, for a baseline.
fn outline_of(role: &str, name: &str, cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    let node = find(&tree, role, |l| l == name)
        .unwrap_or_else(|| panic!("no {role} {name:?}:\n{}", tree.root.outline()));
    node.outline()
}

fn role(name: &str, position: i32, members: u32) -> Role {
    Role {
        id: id(name),
        workspace: id("acme"),
        name: name.into(),
        colour: None,
        position,
        is_base: position == 0,
        hoist: false,
        mentionable: false,
        member_count: members,
    }
}

/// Admin, Moderator and Member; the person holds Moderator.
fn roles() -> Roles {
    Roles {
        workspace: id("acme"),
        roles: vec![
            role("Admin", 2, 1),
            role("Moderator", 1, 2),
            role("Member", 0, 3),
        ],
        grants: vec![WorkspaceGrant {
            workspace: id("acme"),
            capability: "manage_roles".into(),
            to: kizuna_client_core::backend::Subject::Role(id("Moderator")),
            until_ms: None,
        }],
        my_position: 1,
    }
}

/// Opens the settings with the menu's action, from the sidebar's head.
fn open_settings(cx: &mut VisualTestContext) {
    cx.dispatch_action(OpenWorkspaceSettings);
    cx.run_until_parked();
}

/// Shows `page` in the open settings.
fn show(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    page: Page,
    cx: &mut VisualTestContext,
) {
    let screen = shell(view, cx)
        .read_with(cx, |s, _| s.admin_screen())
        .expect("open");
    cx.update(|window, cx| screen.update(cx, |s, cx| s.show(page, window, cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn settings_open_from_the_menu_and_esc_brings_focus_back(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    // The menu, from the keyboard: down to "Workspace settings", then Enter.
    for _ in 0..40 {
        if find(&snapshot(cx), "Button", |l| l == "acme: workspace menu").is_some_and(|n| n.focused)
        {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    activate(cx, "enter");
    for _ in 0..4 {
        let tree = snapshot(cx);
        let item = find(&tree, "MenuItem", |l| l == "Workspace settings").expect("the item");
        if item.focused || item.states.iter().any(|s| s == "selected") {
            break;
        }
        cx.simulate_keystrokes("down");
    }
    activate(cx, "enter");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let nav = find(&tree, "Navigation", |l| l == "acme settings").expect(&outline);
    assert!(nav.outline().contains("Overview"), "{outline}");
    assert!(
        find(&tree, "Main", |l| l == "Overview").is_some(),
        "{outline}"
    );
    // Focus is on the open page's row.
    assert!(
        tree.focused
            .as_deref()
            .is_some_and(|f| f.contains("Overview")),
        "{:?}\n{outline}",
        tree.focused
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("admin-nav", &outline_of("Navigation", "acme settings", cx));
    // The sidebar's channels are gone while they show.
    assert!(
        find(&tree, "Navigation", |l| l == "Sidebar").is_none(),
        "{outline}"
    );
    let shell = shell(&view, cx);
    assert!(shell.read_with(cx, |s, _| s.admin_screen().is_some()));
    // Esc closes them; focus is back on the menu's button.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.admin_screen().is_none()));
    let tree = snapshot(cx);
    let head = find(&tree, "Button", |l| l == "acme: workspace menu").unwrap();
    assert!(head.focused, "{:?}", tree.focused);
}

#[gpui::test]
fn f6_moves_between_the_navigation_and_the_page(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    open_settings(cx);
    let shell = shell(&view, cx);
    assert_eq!(region(&shell, cx), Some("sidebar"));
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("main"));
    // ↓ and Enter in the navigation open another page.
    cx.simulate_keystrokes("shift-f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("sidebar"));
    activate(cx, "down");
    activate(cx, "enter");
    let screen = shell.read_with(cx, |s, _| s.admin_screen()).unwrap();
    assert_eq!(screen.read_with(cx, |s, _| s.page()), Page::Roles);
}

#[gpui::test]
fn roles_show_the_hierarchy_the_editor_and_the_matrix(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_settings(cx);
    show(&view, Page::Roles, cx);
    let fetch = |c: &Command| matches!(c, Command::Access(AccessCommand::FetchRoles { .. }));
    answer(
        &server,
        &session,
        fetch,
        Reply::Access(AccessReply::Roles(roles())),
        cx,
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for row in ["Admin", "Moderator", "Member"] {
        assert!(outline.contains(row), "{row}:\n{outline}");
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("admin-roles", &outline_of("Main", "Roles", cx));
}

#[gpui::test]
fn an_access_push_redraws_the_roles_page_alone(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_settings(cx);
    show(&view, Page::Roles, cx);
    let fetch = |c: &Command| matches!(c, Command::Access(AccessCommand::FetchRoles { .. }));
    answer(
        &server,
        &session,
        fetch,
        Reply::Access(AccessReply::Roles(roles())),
        cx,
    );
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key("admin-roles"), "drawn");
    // A role pushed (a new column in the matrix): the roles page redraws, nothing else.
    let before = counts.snapshot();
    let helper = role("Helper", 1, 0);
    server.say(Event::Pushed(Push::Access(AccessPush::RoleCreated(helper))));
    poke(&session, cx);
    let redrawn: Vec<&str> = counts.since(&before).into_keys().collect();
    assert_eq!(redrawn, ["admin-roles"]);
    // And a connection update redraws the status bar alone.
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn: Vec<&str> = counts.since(&before).into_keys().collect();
    assert_eq!(redrawn, ["status-bar"]);
}

#[gpui::test]
fn every_page_draws_without_problems(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    open_settings(cx);
    for page in Page::ALL {
        show(&view, page, cx);
        let tree = snapshot(cx);
        assert!(
            find(&tree, "Main", |l| l == page.title()).is_some(),
            "{page:?}:\n{}",
            tree.root.outline()
        );
        assert!(
            tree.problems().is_empty(),
            "{page:?}: {:?}",
            tree.problems()
        );
    }
}

#[gpui::test]
fn discover_lists_previews_and_joins_a_community(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Discover, cx));
    cx.run_until_parked();
    let listing = DiscoverListing {
        id: id("books"),
        name: "Book Club".into(),
        description: "Reading together".into(),
        icon_colour: None,
        member_count: 1_284,
        created_at_ms: 1,
        joined: false,
        category: WorkspaceCategory::ALL[0],
        language: "en".into(),
    };
    let discover = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::DiscoverWorkspaces(_))
        )
    };
    let found = DirectoryReply::Discovered {
        listings: vec![listing.clone()],
        total: 1,
    };
    answer(&server, &session, discover, Reply::Directory(found), cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(outline.contains("Find a community"), "{outline}");
    assert!(outline.contains("Book Club, 1,284 members"), "{outline}");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("discover", &outline_of("Main", "Conversation", cx));
    // A card's preview: its channels, then Join.
    for _ in 0..40 {
        if snapshot(cx)
            .focused
            .is_some_and(|f| f.contains("Book Club"))
        {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    activate(cx, "enter");
    let preview = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::PreviewWorkspace { .. })
        )
    };
    let shown = DirectoryReply::Preview(WorkspacePreview {
        listing,
        channel_names: vec!["general".into(), "reading".into()],
        rules_screening: true,
    });
    answer(&server, &session, preview, Reply::Directory(shown), cx);
    let outline = snapshot(cx).root.outline();
    assert!(outline.contains("#reading"), "{outline}");
    assert!(
        outline.contains("Newcomers agree to its rules"),
        "{outline}"
    );
    // Join: once joined, the community opens.
    for _ in 0..20 {
        if find(&snapshot(cx), "Button", |l| l == "Join").is_some_and(|n| n.focused) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    activate(cx, "enter");
    let join = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::JoinWorkspace { .. })
        )
    };
    let mut books = workspace("books");
    books.name = "Book Club".into();
    server.say(Event::Pushed(Push::WorkspaceCreated(books.clone())));
    answer(
        &server,
        &session,
        join,
        Reply::Directory(DirectoryReply::Joined(books)),
        cx,
    );
    let open = nav.read_with(cx, |nav, _| nav.workspace());
    assert_eq!(open, Some(id("books")));
}
