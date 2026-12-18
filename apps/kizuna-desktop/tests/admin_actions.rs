//! Workspace settings' changes to members and roles, headless (S18's review): each waits for
//! the server and says why when it is refused. Kick, Ban and Time out keep the dialog (and its
//! reason) open on a failure; Delete role waits in its alert; a matrix box shows the person's
//! choice until its grant is answered, then goes back if refused, and boxes the person can't
//! share are locked; a member's role boxes wait for each change, and a role held until a time
//! goes back with its end, or is left out once it has lapsed (O8); Load more follows a new
//! search.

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
    outline, press, refuse, role, roles, settings, tab_to, usable,
};
use support::world::{id, shell_window};
use support::{NOW_MS, TestServer, activate, poke};

#[gpui::test]
fn kick_ban_and_time_out_wait_and_a_failure_keeps_the_reason(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom", "ada"], 2, cx);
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
    // Again, and done: the dialog closes and the list starts again.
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
    assert!(!outline(cx).contains("Kick @tom?"), "{}", outline(cx));
    assert_eq!(server.all_sent(fetch_members).len(), before + 1);
    answer(&server, &session, fetch_members, members(&["ada"], 1), cx);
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
    assert!(!outline(cx).contains("Ban @ada?"), "{}", outline(cx));
    answer(&server, &session, fetch_members, members(&["tom"], 1), cx);
    // Time out: the same.
    choose("@tom, Member", cx);
    press("Time out", cx);
    press("Time out", cx);
    let timeout: Pick = |c| matches!(c, Command::Access(AccessCommand::TimeoutMember { .. }));
    assert!(server.sent(timeout).is_some());
    let timed = Timeout {
        workspace: id("acme"),
        person: id("tom"),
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
    assert!(!outline(cx).contains("Time out @tom?"), "{}", outline(cx));
}

#[gpui::test]
fn a_members_role_boxes_wait_for_each_change(cx: &mut TestAppContext) {
    let (server, session, cx) = members_page(&["tom"], 1, cx);
    choose("@tom, Member", cx);
    tab_to("CheckBox", "Moderator", cx);
    activate(cx, "space");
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
    // On its way: no box can be ticked, so a second change can't undo the first (the box
    // keeps focus, but a press does nothing).
    activate(cx, "space");
    assert_eq!(server.all_sent(set).len(), 1);
    assert!(!usable("CheckBox", "Admin", cx));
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
    assert!(usable("CheckBox", "Moderator", cx));
    assert!(has_state("CheckBox", "Moderator", "toggled true", cx));
    assert!(!usable("CheckBox", "Admin", cx), "at your own role");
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
        assert!(usable("CheckBox", "Moderator", cx), "{}", outline(cx));
        tab_to("CheckBox", "Admin", cx);
        activate(cx, "space");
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
    tab_to("TextInput", "Find a member", cx);
    cx.simulate_input("t");
    poke(&session, cx);
    cx.simulate_input("o");
    poke(&session, cx);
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
