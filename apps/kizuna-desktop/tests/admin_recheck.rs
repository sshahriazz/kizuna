//! Workspace settings after batch 5a's re-check, headless: a refused reorder lets go of its
//! landing, so an order pushed later never pulls focus back to the moved role; a revoke whose
//! list then fails to come drops its focus move, so focus doesn't jump once Retry brings it;
//! and after a revoke far down a long list, the row taking its place is focused and in view.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{AccessCommand, AccessPush, Invite};
use kizuna_feature_admin::Page;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, Push, Reply};
use support::admin::{
    Pick, answer, fetch_roles, outline, press, refuse, role, roles, settings, tab_to, tab_until,
};
use support::world::{id, shell_window};
use support::{NOW_MS, activate, find, poke, snapshot};

fn focused(cx: &mut VisualTestContext) -> String {
    snapshot(cx).focused.unwrap_or_default()
}

fn grid_has_focus(cx: &mut VisualTestContext) -> bool {
    let tree = snapshot(cx);
    find(&tree, "Grid", |l| l == "Invites")
        .is_some_and(|g| g.focused || g.walk().into_iter().any(|(_, n)| n.focused))
}

fn fetch_invites(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }))
}

fn revoke(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::RevokeInvite { .. }))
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

fn invites(codes: &[String]) -> Reply {
    Reply::Directory(DirectoryReply::Invites(
        codes.iter().map(|c| invite(c)).collect(),
    ))
}

fn codes(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("INVITE{i:06}")).collect()
}

/// From the grid's cursor row: its menu, Revoke invite…, then the dialog's Revoke invite.
fn revoke_cursor_row(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    activate(cx, "down");
    activate(cx, "enter");
    press("Revoke invite", cx);
}

/// The server says the revoke worked.
fn revoked(
    code: &str,
    server: &support::TestServer,
    session: &gpui::Entity<kizuna_session::Session>,
    cx: &mut VisualTestContext,
) {
    let mut gone = invite(code);
    gone.revoked = true;
    answer(
        server,
        session,
        revoke,
        Reply::Directory(DirectoryReply::Invite(gone)),
        cx,
    );
}

#[gpui::test]
fn a_refused_reorder_lets_go_so_a_later_order_never_pulls_focus(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Roles, cx);
    answer(&server, &session, fetch_roles, roles(3), cx);
    tab_until("ListItem", |_| true, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(focused(cx).contains("Moderator"), "{}", focused(cx));
    cx.simulate_keystrokes("alt-shift-up");
    cx.run_until_parked();
    let reorder: Pick = |c| matches!(c, Command::Access(AccessCommand::ReorderRoles { .. }));
    refuse(&server, &session, reorder, "Roles can't be moved now.", cx);
    // Focus moves on, then the same order arrives from elsewhere: focus stays where it is.
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(focused(cx).contains("Member,"), "{}", focused(cx));
    for moved in [role("Moderator", 2), role("Admin", 1)] {
        server.say(Event::Pushed(Push::Access(AccessPush::RoleUpdated(moved))));
    }
    poke(&session, cx);
    assert!(focused(cx).contains("Member,"), "{}", focused(cx));
}

#[gpui::test]
fn a_revoke_whose_list_fails_drops_its_focus_move(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    let all = codes(2);
    answer(&server, &session, fetch_invites, invites(&all), cx);
    tab_to("Grid", "Invites", cx);
    cx.simulate_keystrokes("down");
    revoke_cursor_row(cx);
    revoked(&all[0], &server, &session, cx);
    refuse(
        &server,
        &session,
        fetch_invites,
        "Invites can't load now.",
        cx,
    );
    // Retry brings the list: focus doesn't jump into it.
    press("Try again", cx);
    answer(&server, &session, fetch_invites, invites(&all[1..]), cx);
    assert!(!grid_has_focus(cx), "{}\n{}", focused(cx), outline(cx));
}

#[gpui::test]
fn after_a_revoke_far_down_the_row_taking_its_place_is_in_view(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    let all = codes(30);
    answer(&server, &session, fetch_invites, invites(&all), cx);
    tab_to("Grid", "Invites", cx);
    // The last row: its menu revokes it.
    cx.simulate_keystrokes("ctrl-end");
    cx.run_until_parked();
    revoke_cursor_row(cx);
    revoked(&all[29], &server, &session, cx);
    answer(&server, &session, fetch_invites, invites(&all[..29]), cx);
    assert!(grid_has_focus(cx), "{}", focused(cx));
    // The new last row (28) is drawn inside the table's frame, not left above its top.
    let table = cx.debug_bounds("invites-table").expect("the table");
    let row = cx
        .debug_bounds("table-cell-28-0")
        .unwrap_or_else(|| panic!("row 28 isn't drawn:\n{}", outline(cx)));
    assert!(
        row.top() >= table.top() && row.bottom() <= table.bottom(),
        "{row:?} in {table:?}"
    );
}
