//! The channel dialogs in the smallest window (docs/04 §9.9), headless: the person being looked
//! for and those found stay in sight though the form is much longer than its dialog, why
//! someone wasn't added shows over the buttons, and a name Create can't use takes focus, which
//! brings it back into sight.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use std::time::Duration;

use gpui::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{AccessCommand, MemberPage};
use kizuna_desktop::shell::Shell;
use kizuna_session::{
    ApiError, BackendError, Command, DirectoryCommand, DirectoryReply, ErrorCode, Event, Reply,
    Session,
};
use kizuna_ui_kit::focus;
use people_world::member;
use support::steps::{answer, outline, tab_to};
use support::world::{id, shell, shell_window};
use support::{TestServer, activate, find, poke, snapshot, wait};

/// The smallest window, on #general.
fn small(
    cx: &mut TestAppContext,
) -> (
    Entity<Shell>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(360.0), px(480.0)));
    cx.run_until_parked();
    (shell(&view, cx), server, session, cx)
}

/// `query` typed, and Mei and Mel found.
fn search(query: &str, server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    cx.simulate_input(query);
    wait(Duration::from_millis(300), cx);
    let page = MemberPage {
        members: vec![member("mei", "Mei"), member("mel", "Mel")],
        total: 2,
        groups: Vec::new(),
    };
    answer(
        server,
        session,
        |c| matches!(c, Command::Directory(DirectoryCommand::FetchMembers(_))),
        Reply::Directory(DirectoryReply::Members(page)),
        cx,
    );
}

/// Where the thing drawn as `name` is, between the dialog's title and its buttons.
fn in_sight(name: &'static str, button: &'static str, cx: &mut VisualTestContext) -> bool {
    let button = cx.debug_bounds(button).expect("the buttons are drawn");
    let at: Bounds<Pixels> = cx.debug_bounds(name).expect(name);
    at.top() > px(100.0) && at.bottom() <= button.top()
}

#[gpui::test]
fn creating_a_private_channel_keeps_the_people_looked_for_in_sight(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = small(cx);
    let dialogs = shell.read_with(cx, |s, _| s.channel_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| d.create(id("acme"), false, window, cx));
    cx.run_until_parked();
    cx.simulate_input("Not A Name");
    tab_to("Switch", |l| l.starts_with("Private"), cx);
    tab_to("RadioButton", |l| l == "Text", cx);
    activate(cx, "right");
    activate(cx, "right");
    let who_posts = cx.debug_bounds("create-kind-field").expect("drawn");
    let button = cx.debug_bounds("create-channel-create").unwrap();
    assert!(
        who_posts.bottom() <= button.top(),
        "who posts in it shows with the type chosen: {who_posts:?}, {button:?}"
    );
    tab_to("Switch", |l| l.starts_with("Private"), cx);
    activate(cx, "space");
    tab_to("TextInput", |l| l.starts_with("People"), cx);
    assert!(in_sight("field:People", "create-channel-create", cx));
    search("me", &server, &session, cx);
    assert!(in_sight("field:People", "create-channel-create", cx));
    let people = cx.debug_bounds("people-found");
    let button = cx.debug_bounds("create-channel-create").unwrap();
    assert!(
        people.is_some_and(|p| p.bottom() <= button.top()),
        "those found show under it: {people:?}, {button:?}"
    );

    // The name is wrong, far above: Create leads to it.
    tab_to("Button", |l| l == "Create", cx);
    activate(cx, "enter");
    wait(Duration::from_millis(50), cx);
    let focused = cx.update(|window, cx| focus::focused_name(window, cx));
    assert_eq!(focused.as_deref(), Some("field:Channel name"));
    assert!(in_sight("field:Channel name", "create-channel-create", cx));
}

#[gpui::test]
fn why_someone_was_not_added_shows_over_the_buttons(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = small(cx);
    let dialogs = shell.read_with(cx, |s, _| s.channel_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| {
        d.add_people((id("acme"), id("design")), Vec::new(), false, window, cx);
    });
    cx.run_until_parked();
    search("me", &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| matches!(c, Command::Access(AccessCommand::AddToChannel { .. })))
        .expect("asked for");
    let why = "You can't add people to this channel any more. Ask someone who manages it.";
    let error = ApiError::new(ErrorCode::Forbidden, why);
    server.say(Event::Reply(asked, Err(BackendError::Api(error))));
    poke(&session, cx);
    let line = format!("Mei: {why}");
    assert!(
        find(&snapshot(cx), "Alert", |l| l == line).is_some(),
        "{}",
        outline(cx)
    );
    assert!(in_sight("people-refused", "add-people-add", cx));
    let (field, refused) = (
        cx.debug_bounds("field:People").unwrap(),
        cx.debug_bounds("people-refused").unwrap(),
    );
    assert!(
        field.bottom() <= refused.top(),
        "the field stays in sight over it: {field:?}, {refused:?}"
    );
}
