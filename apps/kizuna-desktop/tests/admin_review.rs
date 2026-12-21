//! Workspace settings after batch 5a's review, headless: the members list's keys (↓ from the
//! search into the list, ↑ ↓ and Page Down choose a member and the action bar follows, Enter
//! goes to their Roles); after a kick or a ban the next member is chosen and focused and it
//! is said; ⌥⇧↑ moves a role in the hierarchy and focus follows it; revoking an invite says
//! so and focus goes to the next invite, or to Create invite with none left; a new invite's
//! link goes when the form opens again or the list no longer has it; the invites skeleton is
//! as tall as the table it waits for.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, Ban, Departure, Invite, MemberLeft,
};
use kizuna_feature_admin::Page;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, Push, Reply, Session};
use support::admin::{
    Pick, answer, choose, fetch_roles, members_page, outline, press, role, roles, settings, tab_to,
    tab_until,
};
use support::world::{id, shell_window};
use support::{NOW_MS, activate, find, poke, snapshot};

fn focused(cx: &mut VisualTestContext) -> String {
    snapshot(cx).focused.unwrap_or_default()
}

fn is_focused(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused)
}

fn said(session: &Entity<Session>, cx: &mut VisualTestContext) -> String {
    session
        .read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
        .unwrap_or_default()
}

fn fetch_invites(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }))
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

fn invites(codes: &[&str]) -> Reply {
    Reply::Directory(DirectoryReply::Invites(
        codes.iter().map(|c| invite(c)).collect(),
    ))
}

#[gpui::test]
fn the_members_keys_choose_a_member_and_enter_goes_to_their_roles(cx: &mut TestAppContext) {
    let (_server, _session, cx) = members_page(&["tom", "ada", "kim"], 3, cx);
    tab_to("TextInput", "Find a member", cx);
    // ↓ from the search: the first member, chosen, with the bar following.
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(
        is_focused("ListItem", "@tom, Member", cx),
        "{}",
        outline(cx)
    );
    assert!(outline(cx).contains("@tom's roles"), "{}", outline(cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(
        is_focused("ListItem", "@ada, Member", cx),
        "{}",
        outline(cx)
    );
    assert!(outline(cx).contains("@ada's roles"), "{}", outline(cx));
    // A screenful down stops at the last.
    cx.simulate_keystrokes("pagedown");
    cx.run_until_parked();
    assert!(
        is_focused("ListItem", "@kim, Member", cx),
        "{}",
        outline(cx)
    );
    assert!(outline(cx).contains("@kim's roles"), "{}", outline(cx));
    activate(cx, "enter");
    assert!(is_focused("Button", "@kim's roles", cx), "{}", focused(cx));
}

#[gpui::test]
fn a_kick_or_a_ban_chooses_the_next_member_and_says_so(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom", "ada", "kim"], 3, cx);
    choose("@tom, Member", cx);
    press("Kick", cx);
    press("Kick", cx);
    let kick: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::KickMember { .. }));
    let left = MemberLeft {
        workspace: id("acme"),
        person: id("tom"),
        departure: Departure::Kicked,
        reason: String::new(),
        member_count: 2,
    };
    answer(
        &server,
        &session,
        kick,
        Reply::Directory(DirectoryReply::Left(left)),
        cx,
    );
    assert_eq!(said(&session, cx), "@tom was kicked.");
    assert!(
        is_focused("ListItem", "@ada, Member", cx),
        "{}",
        focused(cx)
    );
    assert!(outline(cx).contains("@ada's roles"), "{}", outline(cx));
    // The last one banned: the one before it is chosen.
    choose("@kim, Member", cx);
    press("Ban", cx);
    press("Ban", cx);
    let ban: Pick = |c| matches!(c, Command::Access(AccessCommand::BanMember { .. }));
    let banned = Ban {
        workspace: id("acme"),
        person: id("kim"),
        reason: String::new(),
        banned_by: Some(id("me")),
        banned_at_ms: 1,
        lifted_at_ms: None,
        username: "kim".into(),
        display_name: String::new(),
        deleted_messages: 0,
    };
    answer(
        &server,
        &session,
        ban,
        Reply::Access(AccessReply::Ban(banned)),
        cx,
    );
    assert_eq!(said(&session, cx), "@kim was banned.");
    assert!(
        is_focused("ListItem", "@ada, Member", cx),
        "{}",
        focused(cx)
    );
}

#[gpui::test]
fn option_shift_arrows_move_a_role_and_focus_follows_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Roles, cx);
    answer(&server, &session, fetch_roles, roles(3), cx);
    assert!(
        outline(cx).contains("Drag to reorder, or press ⌥⇧↑ / ⌥⇧↓."),
        "{}",
        outline(cx)
    );
    tab_until("ListItem", |_| true, cx);
    for _ in 0..4 {
        if focused(cx).contains("Moderator") {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    assert!(focused(cx).contains("Moderator"), "{}", focused(cx));
    cx.simulate_keystrokes("alt-shift-up");
    cx.run_until_parked();
    let reorder: Pick = |c| matches!(c, Command::Access(AccessCommand::ReorderRoles { .. }));
    let sent = server.command(server.sent(reorder).expect("the order went"));
    let Some(Command::Access(AccessCommand::ReorderRoles { order, .. })) = sent else {
        unreachable!()
    };
    assert_eq!(order, [id("Moderator"), id("Admin")]);
    // The server answers, then pushes each role at its new place.
    answer(&server, &session, reorder, roles(3), cx);
    for moved in [role("Moderator", 2), role("Admin", 1)] {
        server.say(Event::Pushed(Push::Access(AccessPush::RoleUpdated(moved))));
    }
    poke(&session, cx);
    // Moderator is now first, and focus stayed on it: ↓ goes to Admin.
    let shown = outline(cx);
    let at = |name: &str| {
        shown
            .find(&format!("ListItem \"{name}, 1 member\""))
            .unwrap()
    };
    assert!(at("Moderator") < at("Admin"), "{shown}");
    assert!(focused(cx).contains("Moderator"), "{}", focused(cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(focused(cx).contains("Admin"), "{}", focused(cx));
}

/// Revokes the focused grid's first invite through its row menu.
fn revoke_first(code: &str, cx: &mut VisualTestContext) {
    tab_to("Grid", "Invites", cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    activate(cx, "down");
    activate(cx, "enter");
    let title = format!("Revoke invite {code}?");
    assert!(outline(cx).contains(&title), "{}", outline(cx));
    assert!(
        outline(cx).contains("The link stops working at once. People who joined with it stay."),
        "{}",
        outline(cx)
    );
    press("Revoke invite", cx);
}

#[gpui::test]
fn revoking_says_so_and_focus_goes_to_the_next_invite_or_create(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    answer(
        &server,
        &session,
        fetch_invites,
        invites(&["ABCDEFGHJKMN", "PQRSTVWXYZ23"]),
        cx,
    );
    let revoke: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::RevokeInvite { .. }));
    revoke_first("ABCD-EFGH-JKMN", cx);
    let mut gone = invite("ABCDEFGHJKMN");
    gone.revoked = true;
    answer(
        &server,
        &session,
        revoke,
        Reply::Directory(DirectoryReply::Invite(gone)),
        cx,
    );
    assert_eq!(said(&session, cx), "Invite ABCD-EFGH-JKMN revoked.");
    answer(
        &server,
        &session,
        fetch_invites,
        invites(&["PQRSTVWXYZ23"]),
        cx,
    );
    let tree = snapshot(cx);
    let grid = find(&tree, "Grid", |l| l == "Invites").expect("the grid");
    let inside = grid.walk().into_iter().any(|(_, n)| n.focused);
    assert!(
        grid.focused || inside,
        "{:?}\n{}",
        tree.focused,
        tree.root.outline()
    );
    // The last one: focus goes to Create invite.
    revoke_first("PQRS-TVWX-YZ23", cx);
    let mut gone = invite("PQRSTVWXYZ23");
    gone.revoked = true;
    answer(
        &server,
        &session,
        revoke,
        Reply::Directory(DirectoryReply::Invite(gone)),
        cx,
    );
    answer(&server, &session, fetch_invites, invites(&[]), cx);
    assert!(is_focused("Button", "Create invite", cx), "{}", focused(cx));
    let shown = outline(cx);
    assert!(
        shown.contains("No invites") && shown.contains("Create an invite to bring people in."),
        "{shown}"
    );
}

#[gpui::test]
fn a_new_link_goes_when_the_form_opens_or_the_list_drops_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    answer(&server, &session, fetch_invites, invites(&[]), cx);
    let create: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::CreateInvite { .. }));
    let make = |code: &str, cx: &mut VisualTestContext| {
        press("Create invite", cx);
        press("Create", cx);
        answer(
            &server,
            &session,
            create,
            Reply::Directory(DirectoryReply::Invite(invite(code))),
            cx,
        );
        assert!(outline(cx).contains("is ready"), "{}", outline(cx));
    };
    make("ABCDEFGHJKMN", cx);
    assert_eq!(said(&session, cx), "Invite ABCD-EFGH-JKMN created");
    // The list came back without it (revoked elsewhere): the link goes.
    answer(&server, &session, fetch_invites, invites(&[]), cx);
    assert!(!outline(cx).contains("is ready"), "{}", outline(cx));
    assert!(is_focused("Button", "Create invite", cx), "{}", focused(cx));
    // Opening the form again puts the last link away.
    make("PQRSTVWXYZ23", cx);
    answer(
        &server,
        &session,
        fetch_invites,
        invites(&["PQRSTVWXYZ23"]),
        cx,
    );
    assert!(outline(cx).contains("is ready"), "kept while listed");
    press("Create invite", cx);
    assert!(!outline(cx).contains("is ready"), "{}", outline(cx));
}

#[gpui::test]
fn the_invites_skeleton_is_as_tall_as_three_invites(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    let (row, line) = cx.update(|_, cx| {
        let theme = kizuna_ui_kit::ActiveTheme::theme(cx);
        (theme.size.row_table, theme.size.row_line)
    });
    let waiting = cx.debug_bounds("invites-table").expect("drawn").size.height;
    assert_eq!(waiting, line + row * 3.);
    answer(
        &server,
        &session,
        fetch_invites,
        invites(&["ABCDEFGHJKMN", "PQRSTVWXYZ23", "BCDFGHJKLMNP"]),
        cx,
    );
    let loaded = cx.debug_bounds("invites-table").expect("drawn").size.height;
    assert_eq!(loaded, waiting, "nothing jumps");
}
