//! Personal invites received (G27), headless: the Inbox shows "Invites" over its list once the
//! person has some ("Mei invited you to Tea Circle", View invites); the dialog lists each with
//! Accept and Decline; Accept joins and opens the workspace, focus on its head (an Accept
//! answered without the join says so under its card); Decline takes it away and says so, keys
//! going to the next card's Accept, or the dialog's × when none is left. A new invite pushed while the app runs posts an OS notification. Clean
//! trees matching their snapshots.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{DirectoryCommand, DirectoryReply, PersonalInvite};
use kizuna_desktop::shell::Place;
use kizuna_session::{Command, Event, Push, Reply, Session, WorkspaceKind};
use support::world::{id, shell, shell_window, workspace};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot};

const DAY_MS: i64 = 86_400_000;

/// Mei's invite to Tea Circle.
fn tea_invite() -> PersonalInvite {
    PersonalInvite {
        code: "8XK2PQ7M4D9R".into(),
        workspace: id("tea"),
        workspace_name: "Tea Circle".into(),
        kind: WorkspaceKind::Community,
        member_count: 42,
        icon_colour: None,
        invited_by: id("mei"),
        invited_by_name: "Mei".into(),
        created_at_ms: NOW_MS - DAY_MS,
        expires_at_ms: Some(NOW_MS + 6 * DAY_MS),
    }
}

/// A second invite, to Book Club.
fn book_invite() -> PersonalInvite {
    PersonalInvite {
        code: "ABCDEFGHJKMN".into(),
        workspace: id("books"),
        workspace_name: "Book Club".into(),
        ..tea_invite()
    }
}

fn focused(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused)
}

/// The server answers the person's invites with `list` (asked for at sign-in).
fn answer_invites(
    server: &TestServer,
    session: &gpui::Entity<Session>,
    list: Vec<PersonalInvite>,
    cx: &mut VisualTestContext,
) {
    let fetch = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchMyInvites));
    let asked = server.sent(fetch).expect("the invites were asked for");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Directory(DirectoryReply::MyInvites(list))),
    ));
    poke(session, cx);
}

fn open_inbox(view: &gpui::Entity<kizuna_desktop::app_view::AppView>, cx: &mut VisualTestContext) {
    let nav = shell(view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
    cx.run_until_parked();
}

fn has(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some()
}

/// Tab until `role` named `name` has focus.
fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        if find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    panic!(
        "{role} {name:?} never took focus:\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn the_inbox_lists_invites_and_accept_joins(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer_invites(&server, &session, vec![tea_invite()], cx);
    open_inbox(&view, cx);
    let tree = snapshot(cx);
    let said = tree
        .root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref() == Some("Mei invited you to Tea Circle"));
    assert!(said, "the Inbox's row:\n{}", tree.root.outline());

    tab_to("Button", "View invites", cx);
    activate(cx, "enter");
    assert!(
        has("Dialog", "Invites", cx),
        "{}",
        snapshot(cx).root.outline()
    );
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("inbox-invites", &tree.root.outline());

    tab_to("Button", "Accept", cx);
    activate(cx, "enter");
    let accept = |c: &Command| match c {
        Command::Directory(DirectoryCommand::AcceptInvite { code }) => code == "8XK2PQ7M4D9R",
        _ => false,
    };
    let asked = server.sent(accept).expect("Accept joins");
    let tea = Reply::Directory(DirectoryReply::Joined(workspace("tea")));
    server.say(Event::Reply(asked, Ok(tea)));
    poke(&session, cx);
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
    assert!(!has("Dialog", "Invites", cx), "the dialog closed");
}

#[gpui::test]
fn decline_takes_the_invite_away(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer_invites(&server, &session, vec![tea_invite()], cx);
    open_inbox(&view, cx);
    tab_to("Button", "View invites", cx);
    activate(cx, "enter");
    tab_to("Button", "Decline", cx);
    activate(cx, "enter");
    let decline = |c: &Command| match c {
        Command::Directory(DirectoryCommand::DeclineInvite { code }) => code == "8XK2PQ7M4D9R",
        _ => false,
    };
    let asked = server.sent(decline).expect("Decline goes to the server");
    // The server answers with what is left.
    let left = Reply::Directory(DirectoryReply::MyInvites(Vec::new()));
    server.say(Event::Reply(asked, Ok(left)));
    poke(&session, cx);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("Declined the invite to Tea Circle."));
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.place()), Some(Place::Inbox));
    assert!(!has("Button", "Accept", cx), "gone from the list");
    assert!(
        focused("Button", "Close", cx),
        "none left: keys on the dialog's ×\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn after_a_decline_keys_go_to_the_next_cards_accept(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer_invites(&server, &session, vec![tea_invite(), book_invite()], cx);
    open_inbox(&view, cx);
    tab_to("Button", "View invites", cx);
    activate(cx, "enter");
    tab_to("Button", "Decline", cx);
    activate(cx, "enter");
    let decline = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::DeclineInvite { code }) if code == "8XK2PQ7M4D9R");
    let asked = server.sent(decline).expect("the first card's Decline");
    let left = Reply::Directory(DirectoryReply::MyInvites(vec![book_invite()]));
    server.say(Event::Reply(asked, Ok(left)));
    poke(&session, cx);
    let tree = snapshot(cx);
    let accepts: Vec<_> = tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Button" && n.label.as_deref() == Some("Accept"))
        .map(|(_, n)| n.focused)
        .collect();
    assert_eq!(
        accepts,
        [true],
        "Book Club's Accept has the keys:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn an_accept_answered_without_the_join_says_so_under_its_card(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer_invites(&server, &session, vec![tea_invite()], cx);
    open_inbox(&view, cx);
    tab_to("Button", "View invites", cx);
    activate(cx, "enter");
    tab_to("Button", "Accept", cx);
    activate(cx, "enter");
    let accept =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. }));
    let asked = server.sent(accept).expect("Accept joins");
    server.say(Event::Reply(asked, Ok(Reply::Pong)));
    poke(&session, cx);
    let tree = snapshot(cx);
    let said = tree.root.walk().into_iter().any(|(_, n)| {
        n.label
            .as_deref()
            .is_some_and(|l| l.contains("didn't confirm the join"))
    });
    assert!(said, "{}", tree.root.outline());
    assert!(
        has("Dialog", "Invites", cx),
        "still open, Accept to try again"
    );
}

#[gpui::test]
fn a_new_invite_posts_an_os_notification(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.update(|_, cx| cx.set_app_identity("app.bitbound.kizuna", "Kizuna"));
    answer_invites(&server, &session, Vec::new(), cx);
    assert!(
        cx.shown_system_notifications().is_empty(),
        "none at sign-in"
    );
    server.say(Event::Pushed(Push::InviteReceived(tea_invite())));
    poke(&session, cx);
    let shown = cx.shown_system_notifications();
    let [posted] = &shown[..] else {
        panic!("one notification, got {shown:?}")
    };
    assert_eq!(posted.title.as_ref(), "Mei invited you to Tea Circle");
    assert_eq!(posted.body.as_ref(), "Accept or decline it in your Inbox.");
}
