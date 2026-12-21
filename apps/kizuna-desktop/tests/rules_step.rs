//! The newcomer's rules step (G26), headless: in a workspace whose admins turned rules
//! screening on, someone who hasn't agreed sees "Before you post" in the composer's place, the
//! rules channel to open and Agree to the rules; agreeing brings the composer back and says so.
//! With screening off, or agreed already, the composer shows. A clean tree matching its
//! snapshot.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{AccessCommand, AccessReply, RulesScreening};
use kizuna_session::{Command, Event, Reply, Session};
use support::world::{id, shell_window};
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

fn composer_shown(cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "MultilineTextInput", |l| {
        l == "Message #general"
    })
    .is_some()
}

#[gpui::test]
fn a_newcomer_agrees_to_the_rules_before_posting(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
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

    support::arrival::tab_to("Button", "Agree to the rules", cx);
    activate(cx, "enter");
    let agree = |c: &AccessCommand| matches!(c, AccessCommand::AgreeToRules { .. });
    answer(&server, &session, agree, screening(false), cx);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("You can post in acme now."));
    assert!(composer_shown(cx), "the composer is back");
}

#[gpui::test]
fn agreed_already_the_composer_shows(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    answer(&server, &session, fetch, screening(false), cx);
    assert!(composer_shown(cx));
    assert!(find(&snapshot(cx), "Region", |l| l == "Before you post").is_none());
}
