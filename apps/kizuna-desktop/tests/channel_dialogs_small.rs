//! The channel dialogs in the smallest window (docs/04 §9.9), headless: the person being looked
//! for and those found stay in sight though the form is much longer than its dialog, why
//! someone wasn't added shows over the buttons, and a name Create can't use takes focus, which
//! brings it back into sight.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use std::time::Duration;

use gpui::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use kizuna_client_core::backend::{AccessCommand, MemberPage};
use kizuna_desktop::shell::Shell;
use kizuna_session::{
    ApiError, BackendError, Command, ConversationCommand, DirectoryCommand, DirectoryReply,
    ErrorCode, Event, Reply, Session,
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

/// Whether Create a channel's type is `label`.
fn chosen(label: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "RadioButton", |l| l == label)
        .is_some_and(|n| n.states.iter().any(|s| s == "toggled true"))
}

#[gpui::test]
fn a_click_on_a_type_whose_hint_is_cut_off_chooses_it(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = small(cx);
    let dialogs = shell.read_with(cx, |s, _| s.channel_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| d.create(id("acme"), false, window, cx));
    cx.run_until_parked();
    // Drawn again, as the entrance and the caret do: the rules over and under the body show.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    // By the wheel, until the types show and their hint is cut off by the buttons.
    let button = cx.debug_bounds("create-channel-create").unwrap();
    let field = cx.debug_bounds("create-kind-field").unwrap();
    cx.simulate_event(ScrollEvent {
        position: point(px(180.0), px(200.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), button.top() + px(5.0) - field.bottom())),
        ..Default::default()
    });
    cx.run_until_parked();
    let field = cx.debug_bounds("create-kind-field").unwrap();
    let forum = cx.debug_bounds("radio:Forum").unwrap();
    assert!(
        field.bottom() > button.top() && forum.bottom() < button.top() - px(20.0),
        "{field:?}, {forum:?}, {button:?}"
    );

    let at = forum.center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let down = cx.debug_bounds("radio:Forum").unwrap();
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(
        chosen("Forum", cx),
        "it was at {forum:?}, and moved to {down:?} under the press\n{}",
        outline(cx)
    );
}

#[gpui::test]
fn create_by_the_mouse_still_leads_to_a_name_scrolled_away(cx: &mut TestAppContext) {
    let (shell, _server, _session, cx) = small(cx);
    let dialogs = shell.read_with(cx, |s, _| s.channel_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| d.create(id("acme"), false, window, cx));
    cx.run_until_parked();
    cx.simulate_input("Not A Name");
    cx.simulate_event(ScrollEvent {
        position: point(px(180.0), px(200.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-250.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(!in_sight("field:Channel name", "create-channel-create", cx));
    let create = cx.debug_bounds("create-channel-create").unwrap().center();
    cx.simulate_mouse_move(create, None, Modifiers::none());
    cx.simulate_click(create, Modifiers::none());
    wait(Duration::from_millis(50), cx);
    assert!(in_sight("field:Channel name", "create-channel-create", cx));
}

/// Create a channel open with a name it can use, Create pressed, and the server asked; focus
/// where `then` puts it before the server refuses.
fn refused_after(
    then: impl FnOnce(&mut VisualTestContext),
    cx: &mut VisualTestContext,
    at: (&Entity<Shell>, &TestServer, &Entity<Session>),
) -> Option<String> {
    let (shell, server, session) = at;
    let dialogs = shell.read_with(cx, |s, _| s.channel_dialogs().clone());
    dialogs.update_in(cx, |d, window, cx| d.create(id("acme"), false, window, cx));
    cx.run_until_parked();
    cx.simulate_input("studio-news");
    tab_to("Button", |l| l == "Create", cx);
    activate(cx, "enter");
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::CreateChannel { .. })
            )
        })
        .expect("asked for");
    then(cx);
    let error = ApiError::new(ErrorCode::Conflict, "Another channel has that name.");
    server.say(Event::Reply(asked, Err(BackendError::Api(error))));
    poke(session, cx);
    wait(Duration::from_millis(50), cx);
    assert!(
        outline(cx).contains("Another channel has that name."),
        "it is said: {}",
        outline(cx)
    );
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map(Into::into)
}

#[gpui::test]
fn a_late_refusal_leads_from_create_to_the_name(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = small(cx);
    let focused = refused_after(|_| (), cx, (&shell, &server, &session));
    assert_eq!(focused.as_deref(), Some("field:Channel name"));
}

#[gpui::test]
fn a_late_refusal_leaves_focus_where_the_person_went(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = small(cx);
    let to_topic = |cx: &mut VisualTestContext| tab_to("TextInput", |l| l == "Topic", cx);
    let focused = refused_after(to_topic, cx, (&shell, &server, &session));
    assert_eq!(focused.as_deref(), Some("field:Topic"));
}
