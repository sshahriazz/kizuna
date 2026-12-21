//! Workspace settings' layout and the invites page, headless (batch 5a): the settings
//! navigation narrows with the window and scrolls in a short one; the members page keeps its
//! action bar pinned at the foot; the roles hierarchy reorders by dragging; Discover's search
//! waits for a pause and keeps the communities shown; the invites page makes an invite from
//! its own form, shows the link ready to copy, and a row's menu copies a link or asks to
//! revoke it; with none, the empty state offers Create invite.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{
    Bounds, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use kizuna_client_core::backend::{AccessCommand, DiscoverListing, Invite, WorkspaceCategory};
use kizuna_desktop::shell::Place;
use kizuna_feature_admin::Page;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Reply};
use support::admin::{
    answer, choose, fetch_roles, members_page, outline, pause, press, roles, settings, tab_to,
};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, activate, find, poke, snapshot};

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    let selector: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

fn fetch_invites(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }))
}

fn create_invite(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::CreateInvite { .. }))
}

fn invite(code: &str) -> Invite {
    Invite {
        code: code.into(),
        workspace_id: id("acme"),
        created_by: id("ada"),
        created_by_name: "Ada".into(),
        created_at_ms: NOW_MS,
        expires_at_ms: None,
        max_uses: None,
        uses: 0,
        revoked: false,
    }
}

#[gpui::test]
fn the_navigation_narrows_with_the_window_and_scrolls_in_a_short_one(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    settings(&view, Page::Members, cx);
    let wide = bounds(cx, "admin-nav").size.width;
    cx.simulate_resize(size(px(560.), px(360.)));
    cx.run_until_parked();
    let narrow = bounds(cx, "admin-nav");
    let rail = cx.update(|_, cx| kizuna_ui_kit::ActiveTheme::theme(cx).layout.rail);
    assert!(narrow.size.width < wide, "{narrow:?} vs {wide:?}");
    assert_eq!(narrow.size.width, rail, "icons only in a compact window");
    // Every page is still named for screen readers.
    assert!(outline(cx).contains("Button \"Agents\""), "{}", outline(cx));
    // The pages scroll under Back: they run past the navigation's foot, and the wheel over
    // them moves them up while the navigation stays put.
    let pages = bounds(cx, "admin-nav-pages");
    assert!(pages.bottom() > narrow.bottom(), "{pages:?} in {narrow:?}");
    cx.simulate_event(ScrollEvent {
        position: point(narrow.center().x, narrow.bottom() - px(40.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-400.))),
        modifiers: Modifiers::none(),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    assert!(
        bounds(cx, "admin-nav-pages").top() < pages.top(),
        "scrolled"
    );
    assert_eq!(
        bounds(cx, "admin-nav"),
        narrow,
        "the navigation itself stays put"
    );
}

#[gpui::test]
fn the_members_action_bar_stays_at_the_foot(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..30).map(|i| format!("m{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_server, _session, cx) = members_page(&names, 60, cx);
    cx.simulate_resize(size(px(1200.), px(640.)));
    cx.run_until_parked();
    // The settings fill the window's height beside their navigation: the bar ends where the
    // navigation does, under a list taller than the page.
    let nav = bounds(cx, "admin-nav");
    let bar = bounds(cx, "members-bar");
    assert!(
        (bar.bottom() - nav.bottom()).abs() < px(1.),
        "pinned: {bar:?} beside {nav:?}"
    );
    // The bar names who is chosen.
    choose("@m00, Member", cx);
    assert!(outline(cx).contains("@m00's roles"), "{}", outline(cx));
    assert_eq!(bounds(cx, "members-bar").bottom(), bar.bottom());
}

#[gpui::test]
fn a_role_dragged_above_another_reorders_the_hierarchy(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Roles, cx);
    // The person stands above Admin: Admin and Moderator can move.
    answer(&server, &session, fetch_roles, roles(3), cx);
    // Side by side when there is room; the editor drops under the hierarchy when not.
    cx.simulate_resize(size(px(1600.), px(1000.)));
    cx.run_until_parked();
    let (list, editor) = (
        bounds(cx, "roles-hierarchy-column"),
        bounds(cx, "roles-editor-column"),
    );
    assert!(editor.left() >= list.right(), "{list:?} {editor:?}");
    cx.simulate_resize(size(px(900.), px(1000.)));
    cx.run_until_parked();
    let (list, editor) = (
        bounds(cx, "roles-hierarchy-column"),
        bounds(cx, "roles-editor-column"),
    );
    assert!(editor.top() >= list.bottom(), "{list:?} {editor:?}");
    let (admin, moderator) = (
        bounds(cx, "reorder-roles-list-0"),
        bounds(cx, "reorder-roles-list-1"),
    );
    let (start, end) = (moderator.center(), admin.center());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        start + point(px(0.), px(-6.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let reorder = |c: &Command| matches!(c, Command::Access(AccessCommand::ReorderRoles { .. }));
    let sent = server.command(server.sent(reorder).expect("the order went"));
    let Some(Command::Access(AccessCommand::ReorderRoles { order, .. })) = sent else {
        unreachable!()
    };
    assert_eq!(order, [id("Moderator"), id("Admin")]);
    // The hint says how else to move one.
    assert!(
        outline(cx).contains("use Move up and Move down"),
        "{}",
        outline(cx)
    );
}

#[gpui::test]
fn discover_waits_for_a_pause_and_keeps_the_communities_shown(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Discover, cx));
    cx.run_until_parked();
    let discover = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::DiscoverWorkspaces(_))
        )
    };
    let listing = DiscoverListing {
        id: id("books"),
        name: "Book Club".into(),
        description: "Reading together".into(),
        icon_colour: None,
        member_count: 12,
        created_at_ms: 1,
        joined: false,
        category: WorkspaceCategory::ALL[0],
        language: "en".into(),
    };
    let found = DirectoryReply::Discovered {
        listings: vec![listing],
        total: 1,
    };
    answer(&server, &session, discover, Reply::Directory(found), cx);
    let asked = server.all_sent(discover).len();
    tab_to("TextInput", "Find a community", cx);
    cx.simulate_input("bo");
    poke(&session, cx);
    assert_eq!(server.all_sent(discover).len(), asked, "waits for a pause");
    pause(cx);
    assert_eq!(
        server.all_sent(discover).len(),
        asked + 1,
        "then one search"
    );
    assert!(
        outline(cx).contains("Book Club, 12 members"),
        "kept while it comes:\n{}",
        outline(cx)
    );
}

#[gpui::test]
fn an_invite_is_made_on_the_page_and_its_link_is_ready_to_copy(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    answer(
        &server,
        &session,
        fetch_invites,
        Reply::Directory(DirectoryReply::Invites(Vec::new())),
        cx,
    );
    // None yet: the empty state offers Create invite.
    assert!(
        outline(cx).contains("No invite links work right now."),
        "{}",
        outline(cx)
    );
    press("Create invite", cx);
    let shown = outline(cx);
    assert!(shown.contains("New invite"), "{shown}");
    assert!(
        shown.contains("Expires after") && shown.contains("Max uses"),
        "{shown}"
    );
    press("Create", cx);
    let sent = server.command(server.sent(create_invite).expect("the invite went"));
    assert!(matches!(
        sent,
        Some(Command::Directory(DirectoryCommand::CreateInvite { .. }))
    ));
    let before = server.all_sent(fetch_invites).len();
    answer(
        &server,
        &session,
        create_invite,
        Reply::Directory(DirectoryReply::Invite(invite("ABCDEFGHJKMN"))),
        cx,
    );
    // Ready to copy, focus on its Copy; the list asked again.
    let tree = snapshot(cx);
    let shown = tree.root.outline();
    assert!(shown.contains("is ready"), "{shown}");
    assert!(
        tree.focused.as_deref().is_some_and(|f| f.contains("Copy")),
        "{:?}",
        tree.focused
    );
    assert_eq!(server.all_sent(fetch_invites).len(), before + 1);
    answer(
        &server,
        &session,
        fetch_invites,
        Reply::Directory(DirectoryReply::Invites(vec![invite("ABCDEFGHJKMN")])),
        cx,
    );
    // A row's menu: Copy link, then Revoke invite… asks first.
    tab_to("Grid", "Invites", cx);
    activate(cx, "shift-f10");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Menu", |_| true).is_some(),
        "{}",
        tree.root.outline()
    );
    activate(cx, "enter");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert!(
        copied.is_some_and(|t| t.contains("ABCD-EFGH-JKMN")),
        "copied"
    );
    tab_to("Grid", "Invites", cx);
    activate(cx, "shift-f10");
    activate(cx, "down");
    activate(cx, "enter");
    assert!(
        outline(cx).contains("Revoke this invite?"),
        "{}",
        outline(cx)
    );
}

#[gpui::test]
fn a_few_invites_take_only_their_rows_height(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    answer(
        &server,
        &session,
        fetch_invites,
        Reply::Directory(DirectoryReply::Invites(vec![invite("ABCDEFGHJKMN")])),
        cx,
    );
    let (panel, row, line) = cx.update(|_, cx| {
        let theme = kizuna_ui_kit::ActiveTheme::theme(cx);
        (
            theme.layout.panel,
            theme.size.row_table,
            theme.size.row_line,
        )
    });
    let table = bounds(cx, "invites-table").size.height;
    assert_eq!(table, line + row, "a header and one row, no empty frame");
    assert!(table < panel);
}
