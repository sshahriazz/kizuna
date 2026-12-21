//! Workspaces, headless (S12): the sidebar's head is the workspace menu's button and the menu
//! says what each item does; Invite people shows the link and sends personal invites; Leave
//! workspace asks first and the shell opens the next workspace; "Create a workspace" waits for
//! the server's policy, creates and joins, each opening the workspace with focus on its head.
//! All by keyboard, with accessibility baselines, and the page is a cached region a connection
//! update (or another command's answer) never redraws. A button gone with its answer hands
//! focus on.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, ApiError, Departure, ErrorCode, InvitesSent, MemberLeft, PersonFound,
};
use kizuna_desktop::shell::Place;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, IdentityCommand, IdentityReply, Invite,
    PersonId, Profile, Push, RenderCounts, Reply, Session, WorkspacePolicy,
};
use support::world::{connected, id, shell, shell_window, workspace};
use support::{TestServer, activate, baseline, find, poke, snapshot};

/// Ada, the test person ([`kizuna_session::init_as_server`]).
fn me() -> PersonId {
    PersonId::parse("00000000-0000-7000-8000-000000000001").unwrap()
}

/// Tab until the node with `role` named `name` has focus.
fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        let tree = snapshot(cx);
        if find(&tree, role, |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!(
        "{role} {name:?} never took focus:\n{}",
        snapshot(cx).root.outline()
    );
}

/// The outline of the node with `role` (the first), for a baseline.
fn outline_of(role: &str, cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    let node = find(&tree, role, |_| true)
        .unwrap_or_else(|| panic!("no {role}:\n{}", tree.root.outline()));
    node.outline()
}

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

/// Whether the button named `name` has focus.
fn focused(name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Button", |l| l == name).is_some_and(|n| n.focused)
}

/// Opens the workspace menu from the keyboard.
fn open_menu(cx: &mut VisualTestContext) {
    tab_to("Button", "acme: workspace menu", cx);
    activate(cx, "enter");
}

#[gpui::test]
fn the_head_opens_the_workspace_menu_which_says_what_each_item_does(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = shell_window(cx);
    let tree = snapshot(cx);
    let head = find(&tree, "Button", |l| l == "acme: workspace menu").expect("the head");
    assert!(
        head.states.iter().any(|s| s == "collapsed"),
        "{:?}",
        head.states
    );
    assert!(
        find(&tree, "Heading", |l| l == "acme").is_some(),
        "{}",
        tree.root.outline()
    );
    open_menu(cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for item in [
        "Invite people",
        "Create channel",
        "Workspace settings",
        "Leave workspace",
    ] {
        assert!(
            find(&tree, "MenuItem", |l| l == item).is_some(),
            "{item}:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("workspaces-menu", &outline_of("Menu", cx));
    // Esc closes it, and focus is back on the head.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(find(&tree, "Menu", |_| true).is_none());
    let head = find(&tree, "Button", |l| l == "acme: workspace menu").unwrap();
    assert!(head.focused, "{}", tree.root.outline());
}

#[gpui::test]
fn invite_people_shows_your_link_and_sends_personal_invites(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    open_menu(cx);
    // Opened from the keyboard: the first item, Invite people, is current.
    activate(cx, "enter");
    let link = Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: id("acme"),
        created_by: me(),
        created_by_name: "Ada".into(),
        uses: 0,
        max_uses: Some(25),
        expires_at_ms: None,
        created_at_ms: 1,
        revoked: false,
    };
    let fetch =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }));
    let invites = DirectoryReply::Invites(vec![link]);
    answer(&server, &session, fetch, Reply::Directory(invites), cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Dialog", |l| l == "Invite people").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Label", |l| l == "Never expires · 0 / 25 uses").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Invite by email").is_some(),
        "{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    // Focus starts in the search: type a name.
    cx.simulate_input("mei");
    cx.run_until_parked();
    let mei = PersonFound {
        profile: Profile::new(id("mei"), "mei", "Mei Chen"),
        member: false,
        invited: false,
    };
    let search = |c: &Command| matches!(c, Command::Identity(IdentityCommand::SearchPeople { .. }));
    let found = Reply::Identity(IdentityReply::People(vec![mei]));
    answer(&server, &session, search, found, cx);
    baseline::check("workspaces-invite", &outline_of("Dialog", cx));
    tab_to("ListBox", "People on this server", cx);
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Remove Mei Chen").is_some(),
        "{}",
        tree.root.outline()
    );
    tab_to("Button", "Send invites", cx);
    activate(cx, "enter");
    let sent = InvitesSent {
        invited: vec![id("mei")],
        members: Vec::new(),
        invited_before: Vec::new(),
        not_invited: Vec::new(),
    };
    let invite = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::InviteMembers { .. })
        )
    };
    answer(
        &server,
        &session,
        invite,
        Reply::Directory(DirectoryReply::InvitesSent(sent)),
        cx,
    );
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("Invite sent."));
    cx.run_until_parked();
    assert!(
        find(&snapshot(cx), "Dialog", |_| true).is_none(),
        "closed once sent"
    );
}

#[gpui::test]
fn leaving_asks_first_then_the_shell_opens_the_next_workspace(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("beta"))));
    poke(&session, cx);
    open_menu(cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    let tree = snapshot(cx);
    let cancel = find(&tree, "Button", |l| l == "Cancel").expect("the safe choice");
    assert!(
        cancel.focused,
        "focus starts on Cancel:\n{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "AlertDialog", |l| l == "Leave acme?").is_some(),
        "{}",
        tree.root.outline()
    );
    baseline::check("workspaces-leave", &outline_of("AlertDialog", cx));
    tab_to("Button", "Leave workspace", cx);
    activate(cx, "enter");
    let left = MemberLeft {
        workspace: id("acme"),
        person: me(),
        departure: Departure::Left,
        reason: String::new(),
        member_count: 2,
    };
    let leave = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::LeaveWorkspace { .. })
        )
    };
    answer(
        &server,
        &session,
        leave,
        Reply::Directory(DirectoryReply::Left(left)),
        cx,
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(find(&tree, "AlertDialog", |_| true).is_none(), "{outline}");
    assert!(
        find(&tree, "ListBoxOption", |l| l == "acme").is_none(),
        "off the rail:\n{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "beta: workspace menu").is_some(),
        "{outline}"
    );
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("beta")));
}

/// The shell on "Create a workspace", the server's policy answered `policy`.
fn create_page(
    policy: WorkspacePolicy,
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<kizuna_desktop::shell::Nav>,
    TestServer,
    gpui::Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::NewWorkspace, cx));
    cx.run_until_parked();
    let fetch = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchMyWorkspaces));
    let mine = DirectoryReply::MyWorkspaces {
        workspaces: vec![workspace("acme")],
        policy,
    };
    answer(&server, &session, fetch, Reply::Directory(mine), cx);
    (nav, server, session, cx)
}

const EVERYONE: WorkspacePolicy = WorkspacePolicy {
    admins_only: false,
    may_create: true,
};

#[gpui::test]
fn creating_a_workspace_opens_it(cx: &mut TestAppContext) {
    let (nav, server, session, cx) = create_page(EVERYONE, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("TextInput", "Workspace name"),
        ("RadioGroup", "Kind"),
        ("Button", "Create workspace"),
        ("Heading", "Join with an invite"),
        ("TextInput", "Invite link or code"),
        ("Button", "Join workspace"),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?}:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("workspaces-create", &outline_of("Main", cx));
    // Enter with no name: the rule beside the field, nothing sent.
    tab_to("TextInput", "Workspace name", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let create = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::CreateWorkspace { .. })
        )
    };
    assert!(server.sent(create).is_none());
    cx.simulate_input("Tea Circle");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let made = Reply::Directory(DirectoryReply::WorkspaceCreated(workspace("tea")));
    answer(&server, &session, create, made, cx);
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
    assert!(
        focused("tea: workspace menu", cx),
        "focus lands on the new workspace's head:\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn joining_reads_the_link_and_opens_the_workspace(cx: &mut TestAppContext) {
    let (nav, server, session, cx) = create_page(EVERYONE, cx);
    tab_to("TextInput", "Invite link or code", cx);
    cx.simulate_input("8XK2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let join = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. }));
    assert!(server.sent(join).is_none(), "unfinished: nothing sent");
    cx.simulate_input("-PQ7M-4D9R");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let joined = Reply::Directory(DirectoryReply::Joined(workspace("tea")));
    answer(&server, &session, join, joined, cx);
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("Joined tea."));
    assert!(
        focused("tea: workspace menu", cx),
        "{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn only_admins_hear_why_and_can_still_join(cx: &mut TestAppContext) {
    let admins = WorkspacePolicy {
        admins_only: true,
        may_create: false,
    };
    let (_nav, _server, _session, cx) = create_page(admins, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "TextInput", |l| l == "Workspace name").is_none(),
        "{outline}"
    );
    let says = tree.root.walk().into_iter().any(|(_, n)| {
        n.label
            .as_deref()
            .is_some_and(|l| l.starts_with("Only admins can create workspaces"))
    });
    assert!(says, "{outline}");
    assert!(
        find(&tree, "Button", |l| l == "Join workspace").is_some(),
        "{outline}"
    );
}

#[gpui::test]
fn a_connection_update_never_redraws_the_create_page(cx: &mut TestAppContext) {
    let (_nav, server, session, cx) = create_page(EVERYONE, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key("new-workspace"), "drawn");
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
}

#[gpui::test]
fn another_commands_answer_never_redraws_the_create_page(cx: &mut TestAppContext) {
    let (_nav, server, session, cx) = create_page(EVERYONE, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let before = counts.snapshot();
    let rights = |c: &Command| {
        matches!(
            c,
            Command::Access(AccessCommand::FetchEffectivePermissions { .. })
        )
    };
    let asked = server.sent(rights).expect("the head asked for your rights");
    let refused = ApiError::new(ErrorCode::Forbidden, "Not yours.");
    server.say(Event::Reply(asked, Err(refused.into())));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert!(!redrawn.contains_key("new-workspace"), "{redrawn:?}");
    // The failed ask is forgotten: the next change to the list asks again.
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("beta"))));
    poke(&session, cx);
    assert_eq!(server.all_sent(rights).len(), 2);
}

#[gpui::test]
fn the_invite_dialogs_buttons_hand_focus_on_as_they_go(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    open_menu(cx);
    activate(cx, "enter");
    let fetch =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }));
    let none = DirectoryReply::Invites(Vec::new());
    answer(&server, &session, fetch, Reply::Directory(none), cx);
    tab_to("Button", "Create link", cx);
    activate(cx, "enter");
    let link = Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: id("acme"),
        created_by: me(),
        created_by_name: "Ada".into(),
        uses: 0,
        max_uses: Some(25),
        expires_at_ms: None,
        created_at_ms: 1,
        revoked: false,
    };
    let create =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::CreateInvite { .. }));
    let made = DirectoryReply::Invite(link.clone());
    answer(&server, &session, create, Reply::Directory(made), cx);
    assert!(
        focused("Copy", cx),
        "Create link went: its link's Copy:\n{}",
        snapshot(cx).root.outline()
    );
    tab_to("Button", "Revoke link", cx);
    activate(cx, "enter");
    assert!(focused("Revoke link", cx), "asked first, in place");
    activate(cx, "enter");
    let revoke =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::RevokeInvite { .. }));
    let gone = DirectoryReply::Invite(Invite {
        revoked: true,
        ..link
    });
    answer(&server, &session, revoke, Reply::Directory(gone), cx);
    assert!(
        focused("Create link", cx),
        "Revoke went: Create link:\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn opening_another_workspace_never_leaves_focus_on_nothing(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("beta"))));
    poke(&session, cx);
    let shell = shell(&view, cx);
    // Focus in acme's open channel: the composer's field, which goes with it.
    let field = shell.read_with(cx, |s, cx| s.composer().read(cx).focus_handle(cx));
    cx.update(|window, cx| window.focus(&field, cx));
    cx.run_until_parked();
    assert_eq!(
        support::world::region(&shell, cx),
        Some(kizuna_desktop::shell::names::COMPOSER)
    );

    // Another workspace, not through the rail (a notification, the switcher): beta's channels
    // aren't in yet, so the composer has gone.
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open_workspace(id("beta"), cx));
    cx.run_until_parked();
    let drawn = cx.update(|window, cx| window.focused(cx).is_some_and(|h| h.is_rendered(window)));
    assert!(drawn, "focus is on something drawn, not nothing");
    assert!(support::world::region(&shell, cx).is_some(), "in a pane");
}
