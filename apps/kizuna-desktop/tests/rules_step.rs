//! The newcomer's rules step (G26), headless: in a workspace whose admins turned rules
//! screening on, someone who hasn't agreed sees "Before you post" in the composer's place, the
//! rules channel to open and Agree to the rules; agreeing brings the composer back with the
//! keys and says so. A list asking for the composer (Esc, Reply) lands on the step's Agree
//! while it shows. A thread's composer has the step in its place too. A post the server
//! refuses until the rules are agreed to asks for the screening again, so the step shows.
//! With screening off, or agreed already, the composer shows. A clean tree matching its
//! snapshot.

#![allow(clippy::unwrap_used)]

mod support;
mod threads_world;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::access::limits::AGREE_FIRST;
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, ApiError, ErrorCode, MessagingCommand, RulesScreening,
};
use kizuna_desktop::shell::Gated;
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_session::{Command, Event, Reply, Session};
use support::world::{id, shell, shell_window};
use support::{TestServer, activate, baseline, find, poke, snapshot};

/// acme's screening: on, the person `awaiting` or not.
fn screening(awaiting: bool) -> RulesScreening {
    RulesScreening {
        workspace: id("acme"),
        enabled: true,
        rules_channel: None,
        awaiting,
        agreed_at_ms: (!awaiting).then_some(1),
    }
}

/// The server answers the last access command `which` picks with `screening`.
fn answer(
    server: &TestServer,
    session: &gpui::Entity<Session>,
    which: impl Fn(&AccessCommand) -> bool,
    screening: RulesScreening,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| matches!(c, Command::Access(a) if which(a)))
        .expect("the command went");
    let reply = Reply::Access(AccessReply::Screening(screening));
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

fn fetch(c: &AccessCommand) -> bool {
    matches!(c, AccessCommand::FetchRulesScreening { workspace } if *workspace == id("acme"))
}

/// Whether `role` named `name` is under `node`.
fn find_in(node: &kizuna_ui_kit::a11y::Node, role: &str, name: &str) -> bool {
    node.walk()
        .into_iter()
        .any(|(_, n)| n.role == role && n.label.as_deref() == Some(name))
}

/// Whether the Agree under `node` has the keys.
fn agree_focused(node: &kizuna_ui_kit::a11y::Node) -> bool {
    node.walk().into_iter().any(|(_, n)| {
        n.role == "Button" && n.label.as_deref() == Some("Agree to the rules") && n.focused
    })
}

/// `screen`'s list asks for the composer, as Esc in it does.
fn ask_compose(screen: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    screen.update(cx, |_, cx| cx.emit(ChannelEvent::Compose));
    cx.run_until_parked();
}

fn composer_shown(cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "MultilineTextInput", |l| {
        l == "Message #general"
    })
    .is_some()
}

#[gpui::test]
fn a_newcomer_agrees_to_the_rules_before_posting(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    answer(&server, &session, fetch, screening(true), cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Region", |l| l == "Before you post").is_some(),
        "{outline}"
    );
    assert!(!composer_shown(cx), "the step in the composer's place");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let step = find(&tree, "Region", |l| l == "Before you post").unwrap();
    baseline::check("rules-step", &step.outline());

    // The list asks for the composer: the keys go to the step's Agree, not the hidden field.
    let list = shell(&view, cx)
        .read_with(cx, |s, cx| s.channel_screen(cx))
        .expect("the channel's list");
    ask_compose(&list, cx);
    assert!(
        agree_focused(&snapshot(cx).root),
        "{}",
        snapshot(cx).root.outline()
    );

    support::arrival::tab_to("Button", "Agree to the rules", cx);
    activate(cx, "enter");
    let agree = |c: &AccessCommand| matches!(c, AccessCommand::AgreeToRules { .. });
    answer(&server, &session, agree, screening(false), cx);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("You can post in acme now."));
    assert!(composer_shown(cx), "the composer is back");
    let field = find(&snapshot(cx), "MultilineTextInput", |l| {
        l == "Message #general"
    })
    .is_some_and(|n| n.focused);
    assert!(
        field,
        "keys in the composer after Agree:\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn a_threads_composer_has_the_step_in_its_place(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer(&server, &session, fetch, screening(true), cx);
    threads_world::people(&server, &session, cx);
    threads_world::open_plan(&server, &session, cx);
    let shell = shell(&view, cx);
    let panel_view = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .expect("the thread shows");
    let gated = panel_view
        .read_with(cx, |p, _| p.composer().clone())
        .downcast::<Gated>()
        .expect("the thread's composer, gated");
    assert!(gated.read_with(cx, |g, cx| g.rules_shown(cx)));
    let tree = snapshot(cx);
    let panel = find(&tree, "Complementary", |l| l == "Thread").expect("the thread panel");
    assert!(
        find_in(panel, "Region", "Before you post"),
        "the thread's step:\n{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "MultilineTextInput", |l| l.starts_with("Reply")).is_none(),
        "no reply field while the step shows"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());

    // Its replies ask for the composer: the keys go to the thread's Agree.
    let replies = panel_view
        .read_with(cx, |p, _| p.replies().clone())
        .downcast::<ChannelScreen>()
        .expect("the thread's replies");
    ask_compose(&replies, cx);
    let tree = snapshot(cx);
    let thread = find(&tree, "Complementary", |l| l == "Thread").expect("the thread panel");
    assert!(agree_focused(thread), "{}", tree.root.outline());

    // Agree from the thread's step: its composer is back, with the keys.
    cx.update(|window, cx| Gated::focus_in(&gated, window, cx));
    cx.run_until_parked();
    activate(cx, "enter");
    let agree = |c: &AccessCommand| matches!(c, AccessCommand::AgreeToRules { .. });
    answer(&server, &session, agree, screening(false), cx);
    assert!(!gated.read_with(cx, |g, cx| g.rules_shown(cx)));
    let field = find(&snapshot(cx), "MultilineTextInput", |l| {
        l.starts_with("Reply")
    })
    .is_some_and(|n| n.focused);
    assert!(
        field,
        "keys in the thread's composer:\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn a_post_refused_until_the_rules_are_agreed_shows_the_step(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    // The screening as last known: agreed (since turned on again, say).
    answer(&server, &session, fetch, screening(false), cx);
    assert!(composer_shown(cx));
    let asked_before = server
        .all_sent(|c| matches!(c, Command::Access(a) if fetch(a)))
        .len();
    support::arrival::tab_to("MultilineTextInput", "Message #general", cx);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })))
        .expect("the post went");
    let refused = ApiError::new(ErrorCode::Forbidden, AGREE_FIRST);
    server.say(Event::Reply(sent, Err(refused.into())));
    poke(&session, cx);
    let asked = server
        .all_sent(|c| matches!(c, Command::Access(a) if fetch(a)))
        .len();
    assert_eq!(asked, asked_before + 1, "the screening asked for again");
    answer(&server, &session, fetch, screening(true), cx);
    assert!(find(&snapshot(cx), "Region", |l| l == "Before you post").is_some());
    assert!(!composer_shown(cx));
}

#[gpui::test]
fn agreed_already_the_composer_shows(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    answer(&server, &session, fetch, screening(false), cx);
    assert!(composer_shown(cx));
    assert!(find(&snapshot(cx), "Region", |l| l == "Before you post").is_none());
}
