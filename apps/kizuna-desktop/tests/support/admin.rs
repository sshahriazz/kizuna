//! Workspace settings in a headless window (S18): open a page, find and press its controls
//! from the keyboard, and answer or refuse what it sends.

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, ApiError, ErrorCode, Member, MemberPage, Role, Roles,
};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_admin::Page;
use kizuna_feature_workspaces::OpenWorkspaceSettings;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, Reply, Session};

use super::world::{id, shell, shell_window};
use super::{TestServer, activate, find, poke, snapshot};

pub type Pick = fn(&Command) -> bool;

/// The server answers the last command `which` picks with `reply`.
pub fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    which: Pick,
    reply: Reply,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(which).expect("the command went");
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

/// The server refuses the last command `which` picks, saying `words`.
pub fn refuse(
    server: &TestServer,
    session: &Entity<Session>,
    which: Pick,
    words: &str,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(which).expect("the command went");
    let refused = ApiError::new(ErrorCode::Forbidden, words);
    server.say(Event::Reply(asked, Err(refused.into())));
    poke(session, cx);
}

/// Tab until a node with `role` named `name` has focus.
pub fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    tab_until(role, |l| l == name, cx);
}

/// Tab until a node with `role` whose name `matches` has focus.
pub fn tab_until(role: &str, matches: impl Fn(&str) -> bool, cx: &mut VisualTestContext) {
    for _ in 0..80 {
        let tree = snapshot(cx);
        let found =
            tree.root.walk().into_iter().any(|(_, n)| {
                n.role == role && n.focused && n.label.as_deref().is_some_and(&matches)
            });
        if found {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!("{role} never took focus:\n{}", snapshot(cx).root.outline());
}

/// Tab to the button named `name` and press it.
pub fn press(name: &str, cx: &mut VisualTestContext) {
    tab_to("Button", name, cx);
    activate(cx, "enter");
}

pub fn outline(cx: &mut VisualTestContext) -> String {
    snapshot(cx).root.outline()
}

/// Whether the node with `role` named `name` can take focus (disabled ones can't).
pub fn usable(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    let tree = snapshot(cx);
    find(&tree, role, |l| l == name)
        .unwrap_or_else(|| panic!("no {role} {name:?}:\n{}", tree.root.outline()))
        .focusable
}

pub fn has_state(role: &str, name: &str, state: &str, cx: &mut VisualTestContext) -> bool {
    let tree = snapshot(cx);
    find(&tree, role, |l| l == name)
        .unwrap_or_else(|| panic!("no {role} {name:?}:\n{}", tree.root.outline()))
        .states
        .iter()
        .any(|s| s == state)
}

pub fn role(name: &str, position: i32) -> Role {
    Role {
        id: id(name),
        workspace: id("acme"),
        name: name.into(),
        colour: None,
        position,
        is_base: position == 0,
        hoist: false,
        mentionable: false,
        member_count: 1,
    }
}

/// Admin, Moderator and Member; the person stands at `mine`.
pub fn roles(mine: i32) -> Reply {
    Reply::Access(AccessReply::Roles(Roles {
        workspace: id("acme"),
        roles: vec![role("Admin", 2), role("Moderator", 1), role("Member", 0)],
        grants: Vec::new(),
        my_position: mine,
    }))
}

pub fn member(name: &str) -> Member {
    Member {
        person: id(name),
        username: name.into(),
        display_name: String::new(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: Vec::new(),
        role_until_ms: Some(Vec::new()),
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

pub fn members(names: &[&str], total: u32) -> Reply {
    Reply::Directory(DirectoryReply::Members(MemberPage {
        members: names.iter().map(|n| member(n)).collect(),
        total,
        groups: Vec::new(),
    }))
}

pub fn fetch_roles(c: &Command) -> bool {
    matches!(c, Command::Access(AccessCommand::FetchRoles { .. }))
}

pub fn fetch_members(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::FetchMembers(_)))
}

/// Workspace settings open at `page`.
pub fn settings(view: &Entity<AppView>, page: Page, cx: &mut VisualTestContext) {
    cx.dispatch_action(OpenWorkspaceSettings);
    cx.run_until_parked();
    let screen = shell(view, cx)
        .read_with(cx, |s, _| s.admin_screen())
        .expect("open");
    cx.update(|window, cx| screen.update(cx, |s, cx| s.show(page, window, cx)));
    cx.run_until_parked();
}

/// The members page with `names` listed, the person at Admin.
pub fn members_page<'a>(
    names: &[&str],
    total: u32,
    cx: &'a mut TestAppContext,
) -> (TestServer, Entity<Session>, &'a mut VisualTestContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Members, cx);
    answer(&server, &session, fetch_roles, roles(2), cx);
    answer(&server, &session, fetch_members, members(names, total), cx);
    (server, session, cx)
}

/// Chooses the row listed as `label` (a roving list: one Tab stop, then ↓).
pub fn choose(label: &str, cx: &mut VisualTestContext) {
    tab_until("ListItem", |_| true, cx);
    for _ in 0..10 {
        if find(&snapshot(cx), "ListItem", |l| l == label).is_some_and(|n| n.focused) {
            activate(cx, "enter");
            return;
        }
        cx.simulate_keystrokes("down");
    }
    panic!("{label:?} never took focus:\n{}", outline(cx));
}

/// Opens the chosen member's Roles menu (the button named `menu`, "@tom's roles") and chooses
/// `role` in it (giving or taking it).
pub fn pick_role(menu: &str, role: &str, cx: &mut VisualTestContext) {
    press(menu, cx);
    pick_in_menu(role, cx);
}

/// Chooses `role` in the open Roles menu.
pub fn pick_in_menu(role: &str, cx: &mut VisualTestContext) {
    for _ in 0..12 {
        if find(&snapshot(cx), "MenuItemCheckBox", |l| l == role).is_some_and(|n| n.focused) {
            activate(cx, "enter");
            return;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    panic!("{role:?} never current:\n{}", outline(cx));
}

/// Search as you type: waits out the pause before a search goes.
pub fn pause(cx: &mut VisualTestContext) {
    let wait = cx.update(|_, cx| {
        kizuna_ui_kit::theme::ActiveTheme::theme(cx)
            .motion
            .delay
            .search
    });
    super::wait(wait + std::time::Duration::from_millis(10), cx);
}
