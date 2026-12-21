//! Workspace settings' changes to members and roles, headless (S18's review): each waits for
//! the server and says why when it is refused. Kick, Ban and Time out keep the dialog (and its
//! reason) open on a failure, and a kick or a ban takes the member off the list in place (no
//! new fetch); Delete role waits in its alert; a matrix box shows the person's choice until
//! its grant is answered, then goes back if refused, and boxes the person can't share are
//! locked; a member's Roles menu waits for each change, and a role held until a time goes
//! back with its end, or is left out once it has lapsed (O8); the search waits for a pause in
//! the typing, keeps the members shown meanwhile, and Load more follows it.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, Ban, Departure, HeldRole, MemberLeft, MemberPage,
    MemberRoles, RoleDeleted, Subject, Timeout, WorkspaceGrant,
};
use kizuna_feature_admin::Page;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, Push, Reply};
use support::admin::{
    Pick, answer, choose, fetch_members, fetch_roles, has_state, member, members, members_page,
    outline, pause, pick_in_menu, pick_role, press, refuse, role, roles, settings, tab_to, usable,
};
use support::world::{id, shell_window};
use support::{NOW_MS, TestServer, activate, find, poke, snapshot};

#[gpui::test]
fn kick_ban_and_time_out_wait_and_a_failure_keeps_the_reason(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom", "ada", "kim"], 3, cx);
    choose("@tom, Member", cx);
    press("Kick", cx);
    assert!(outline(cx).contains("Kick @tom?"), "{}", outline(cx));
    tab_to("TextInput", "Reason (optional)", cx);
    cx.simulate_input("spam links");
    press("Kick", cx);
    let kick: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::KickMember { .. }));
    let sent = server.command(server.sent(kick).unwrap()).unwrap();
    assert!(format!("{sent:?}").contains("spam links"), "{sent:?}");
    // Refused: the dialog stays, saying why, with the reason as typed.
    refuse(&server, &session, kick, "They can't be kicked now.", cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Kick @tom?") && shown.contains("They can't be kicked now."),
        "{shown}"
    );
    assert!(shown.contains("spam links"), "{shown}");
    // Again, and done: the dialog closes and Tom leaves the list, no new fetch.
    let before = server.all_sent(fetch_members).len();
    press("Kick", cx);
    let left = MemberLeft {
        workspace: id("acme"),
        person: id("tom"),
        departure: Departure::Kicked,
        reason: "spam links".into(),
        member_count: 2,
    };
    answer(
        &server,
        &session,
        kick,
        Reply::Directory(DirectoryReply::Left(left)),
        cx,
    );
    let shown = outline(cx);
    assert!(!shown.contains("Kick @tom?"), "{shown}");
    assert!(!shown.contains("@tom, Member"), "off the list:\n{shown}");
    assert!(shown.contains("@ada, Member"), "{shown}");
    assert_eq!(server.all_sent(fetch_members).len(), before);
    // Ban: the dialog waits for the answer.
    choose("@ada, Member", cx);
    press("Ban", cx);
    press("Ban", cx);
    assert!(outline(cx).contains("Ban @ada?"), "waits:\n{}", outline(cx));
    let ban: Pick = |c| matches!(c, Command::Access(AccessCommand::BanMember { .. }));
    let banned = Ban {
        workspace: id("acme"),
        person: id("ada"),
        reason: String::new(),
        banned_by: Some(id("me")),
        banned_at_ms: 1,
        lifted_at_ms: None,
        username: "ada".into(),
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
    let shown = outline(cx);
    assert!(!shown.contains("Ban @ada?"), "{shown}");
    assert!(!shown.contains("@ada, Member"), "off the list:\n{shown}");
    assert_eq!(server.all_sent(fetch_members).len(), before);
    // Time out: the same, and Kim stays.
    choose("@kim, Member", cx);
    press("Time out", cx);
    press("Time out", cx);
    let timeout: Pick = |c| matches!(c, Command::Access(AccessCommand::TimeoutMember { .. }));
    assert!(server.sent(timeout).is_some());
    let timed = Timeout {
        workspace: id("acme"),
        person: id("kim"),
        until_ms: Some(i64::MAX / 2),
        reason: String::new(),
        set_by: Some(id("me")),
    };
    answer(
        &server,
        &session,
        timeout,
        Reply::Access(AccessReply::Timeout(timed)),
        cx,
    );
    assert!(!outline(cx).contains("Time out @kim?"), "{}", outline(cx));
}

#[gpui::test]
fn a_members_roles_menu_waits_for_each_change(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom"], 1, cx);
    choose("@tom, Member", cx);
    pick_role("@tom's roles", "Moderator", cx);
    let set: Pick = |c| matches!(c, Command::Access(AccessCommand::SetMemberRoles { .. }));
    let sent = server.command(server.sent(set).unwrap()).unwrap();
    let Command::Access(AccessCommand::SetMemberRoles { roles, .. }) = sent else {
        unreachable!()
    };
    assert_eq!(
        roles,
        [HeldRole {
            role: id("Moderator"),
            until_ms: None
        }]
    );
    // On its way: the menu has closed and Roles waits, so a second change can't undo the
    // first.
    press("@tom's roles", cx);
    assert!(
        find(&snapshot(cx), "Menu", |_| true).is_none(),
        "waits:\n{}",
        outline(cx)
    );
    assert_eq!(server.all_sent(set).len(), 1);
    let now = MemberRoles {
        workspace: id("acme"),
        person: id("tom"),
        roles: roles.clone(),
    };
    answer(
        &server,
        &session,
        set,
        Reply::Access(AccessReply::MemberRoles(now)),
        cx,
    );
    press("@tom's roles", cx);
    assert!(has_state(
        "MenuItemCheckBox",
        "Moderator",
        "toggled true",
        cx
    ));
    // Admin, at your own role, can't be chosen (it stays listed, saying why).
    pick_in_menu("Admin", cx);
    assert_eq!(server.all_sent(set).len(), 1, "at your own role");
    // It stays open on a role that can't be chosen; the row shows the role it now holds.
    assert!(
        find(&snapshot(cx), "Menu", |_| true).is_some(),
        "{}",
        outline(cx)
    );
    activate(cx, "escape");
    assert!(outline(cx).contains("@tom, Moderator"), "{}", outline(cx));
}

#[gpui::test]
fn a_timed_role_goes_back_with_its_end_and_a_lapsed_one_is_left_out(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Members, cx);
    // The person stands above Admin; the page says when each role ends (O8): Kim's Moderator
    // in an hour, Lee's at this very minute.
    answer(&server, &session, fetch_roles, roles(3), cx);
    let timed = |name: &str, until_ms: i64| {
        let mut m = member(name);
        m.roles = vec![id("Moderator")];
        m.role_until_ms = Some(vec![Some(until_ms)]);
        m
    };
    let page = MemberPage {
        members: vec![timed("kim", NOW_MS + 3_600_000), timed("lee", NOW_MS)],
        total: 2,
        groups: Vec::new(),
    };
    let page = Reply::Directory(DirectoryReply::Members(page));
    answer(&server, &session, fetch_members, page, cx);
    let set: Pick = |c| matches!(c, Command::Access(AccessCommand::SetMemberRoles { .. }));
    let held = |role: &str, until_ms: Option<i64>| HeldRole {
        role: id(role),
        until_ms,
    };
    for (name, kept) in [
        (
            "@kim, Moderator",
            Some(held("Moderator", Some(NOW_MS + 3_600_000))),
        ),
        ("@lee, Moderator", None),
    ] {
        choose(name, cx);
        // Editable on a fresh open: the ends are known.
        let menu = format!("{}'s roles", &name[..4]);
        assert!(usable("Button", &menu, cx), "{}", outline(cx));
        pick_role(&menu, "Admin", cx);
        let sent = server.command(server.sent(set).unwrap()).unwrap();
        let Command::Access(AccessCommand::SetMemberRoles { roles, person, .. }) = sent else {
            unreachable!()
        };
        let mut want = vec![held("Admin", None)];
        want.extend(kept);
        assert_eq!(roles, want, "{name}");
        let now = MemberRoles {
            workspace: id("acme"),
            person,
            roles,
        };
        answer(
            &server,
            &session,
            set,
            Reply::Access(AccessReply::MemberRoles(now)),
            cx,
        );
    }
}

#[gpui::test]
fn load_more_follows_a_new_search(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom", "ada"], 5, cx);
    let asked = server.all_sent(fetch_members).len();
    tab_to("TextInput", "Find a member", cx);
    cx.simulate_input("t");
    poke(&session, cx);
    cx.simulate_input("o");
    poke(&session, cx);
    // Nothing goes while the typing goes on, and the members shown stay (no skeleton).
    assert_eq!(server.all_sent(fetch_members).len(), asked);
    pause(cx);
    assert_eq!(
        server.all_sent(fetch_members).len(),
        asked + 1,
        "one search"
    );
    let shown = outline(cx);
    assert!(
        shown.contains("@tom, Member") && shown.contains("@ada, Member"),
        "kept:\n{shown}"
    );
    let query = |server: &TestServer| {
        let Some(Command::Directory(DirectoryCommand::FetchMembers(q))) =
            server.command(server.sent(fetch_members).unwrap())
        else {
            unreachable!()
        };
        (q.query, q.offset)
    };
    let all: Vec<_> = server
        .all_sent(fetch_members)
        .into_iter()
        .map(|i| server.command(i))
        .collect();
    assert_eq!(query(&server), ("to".to_owned(), 0), "{all:?}");
    answer(&server, &session, fetch_members, members(&["tom"], 3), cx);
    press("Load more", cx);
    assert_eq!(query(&server), ("to".to_owned(), 1));
}

#[gpui::test]
fn delete_role_waits_in_its_alert_and_says_why_it_failed(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Roles, cx);
    answer(&server, &session, fetch_roles, roles(2), cx);
    choose("Moderator, 1 member", cx);
    press("Delete role", cx);
    assert!(outline(cx).contains("Delete Moderator?"), "{}", outline(cx));
    press("Delete role", cx);
    let delete: Pick = |c| matches!(c, Command::Access(AccessCommand::DeleteRole { .. }));
    assert!(server.sent(delete).is_some());
    assert!(
        outline(cx).contains("Delete Moderator?"),
        "waits:\n{}",
        outline(cx)
    );
    refuse(
        &server,
        &session,
        delete,
        "That role isn't there any more.",
        cx,
    );
    let shown = outline(cx);
    assert!(
        shown.contains("Delete Moderator?") && shown.contains("That role isn't there any more."),
        "{shown}"
    );
    press("Delete role", cx);
    let gone = RoleDeleted {
        workspace: id("acme"),
        role: id("Moderator"),
    };
    answer(
        &server,
        &session,
        delete,
        Reply::Access(AccessReply::RoleDeleted(gone)),
        cx,
    );
    assert!(
        !outline(cx).contains("Delete Moderator?"),
        "{}",
        outline(cx)
    );
}

#[gpui::test]
fn a_matrix_box_waits_for_its_grant_and_a_refusal_puts_it_back(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Roles, cx);
    answer(&server, &session, fetch_roles, roles(1), cx);
    // The person holds Manage roles only: the other rows are locked.
    let rights: Pick = |c| {
        matches!(
            c,
            Command::Access(AccessCommand::FetchEffectivePermissions { .. })
        )
    };
    let permissions = kizuna_client_core::backend::EffectivePermissions {
        workspace: id("acme"),
        owner: false,
        my_position: 1,
        capabilities: vec!["manage_roles".into()],
        denied: Vec::new(),
        channels: Vec::new(),
    };
    answer(
        &server,
        &session,
        rights,
        Reply::Access(AccessReply::Permissions(permissions)),
        cx,
    );
    assert!(
        outline(cx).contains("You can only share what you can do yourself."),
        "{}",
        outline(cx)
    );
    tab_to("Grid", "Who can do what, by role", cx);
    let grant: Pick = |c| matches!(c, Command::Access(AccessCommand::Grant(_)));
    // Manage workspace, Member: locked, nothing goes.
    cx.simulate_keystrokes("right right space");
    cx.run_until_parked();
    assert!(server.sent(grant).is_none());
    // Manage roles, Member: ticked at once, and stays ticked while the grant is on its way.
    cx.simulate_keystrokes("down space");
    cx.run_until_parked();
    assert!(server.sent(grant).is_some());
    let cell = "Manage roles, Member";
    assert!(has_state("CheckBox", cell, "toggled true", cx));
    refuse(
        &server,
        &session,
        grant,
        "You can only share what you can do yourself!",
        cx,
    );
    assert!(has_state("CheckBox", cell, "toggled false", cx), "put back");
    assert!(outline(cx).contains("You can only share what you can do yourself!"));
    // Again, granted: it stays.
    tab_to("Grid", "Who can do what, by role", cx);
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    // While on its way the box is locked: another press sends nothing.
    let sent = server.all_sent(grant).len();
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    assert_eq!(server.all_sent(grant).len(), sent);
    // A role pushed meanwhile makes the matrix again: the box keeps the person's tick.
    server.say(Event::Pushed(Push::Access(AccessPush::RoleCreated(role(
        "Helper", 1,
    )))));
    poke(&session, cx);
    assert!(outline(cx).contains("Manage roles, Helper"));
    assert!(has_state("CheckBox", cell, "toggled true", cx), "kept");
    let given = WorkspaceGrant {
        workspace: id("acme"),
        capability: "manage_roles".into(),
        to: Subject::Role(id("Member")),
        until_ms: None,
    };
    answer(
        &server,
        &session,
        grant,
        Reply::Access(AccessReply::Granted(given)),
        cx,
    );
    assert!(has_state("CheckBox", cell, "toggled true", cx));
}
