//! The Agents page, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext,
};
use kizuna_ui_kit::focus;

use super::*;
use crate::model::ActionKind;

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map_or_else(|| "nothing".into(), |n| n.to_string())
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

/// Tab (the shell's root moves focus; the page stands alone here).
fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

/// The page in a window, focus on its navigation, showing `screen`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    screen: &str,
) -> (Entity<AgentsPage>, &'a mut VisualTestContext) {
    cx.update(kizuna_ui_kit::init);
    let (view, cx) = cx.add_window_view(AgentsPage::new);
    let screen = screen.to_owned();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| assert!(v.select(&screen, window, cx)));
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

fn events<V: EventEmitter<E>, E: Clone + 'static>(
    view: &Entity<V>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<E>>>, gpui::Subscription) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let sub =
        cx.update(|_, cx| cx.subscribe(view, move |_, e: &E, _| log.borrow_mut().push(e.clone())));
    (seen, sub)
}

fn waiting(view: &Entity<AgentsPage>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |v, cx| v.model().read(cx).approvals().len())
}

#[test]
fn the_inventory_and_urls() {
    assert!(SCREENS.iter().all(|s| s.area == "Agents (Phase 19)"));
    assert!(SCREENS.iter().all(|s| s.place == Place::Page));
    assert!(connect::url_problem("https://agents.example.com/hook").is_none());
    assert!(connect::url_problem("http://agents.example.com").is_some());
    assert!(connect::url_problem("https://localhost").is_some());
    assert!(connect::url_problem("").is_some());
    assert_eq!(model::ago(0), "now");
    assert_eq!(model::ago(90), "1 h ago");
}

#[gpui::test]
fn every_screen_is_selected_and_the_page_closes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.connect");
    let (seen, _sub) = events::<_, AgentsEvent>(&view, cx);
    for screen in SCREENS {
        let shown =
            cx.update(|window, cx| view.update(cx, |v, cx| v.select(screen.id, window, cx)));
        assert!(shown);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.current()), screen.id);
        let selector: &'static str = Box::leak(format!("{}:populated", screen.id).into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some(), "{} drawn", screen.id);
    }
    let unknown =
        cx.update(|window, cx| view.update(cx, |v, cx| v.select("agents.nope", window, cx)));
    assert!(!unknown);
    assert_eq!(
        view.read_with(cx, |v, cx| v.consent().read(cx).agent().name.to_string()),
        "Release assistant",
        "consent for a sample agent"
    );

    // The navigation, with the approvals count; consent sits under Connect.
    assert!(cx.debug_bounds("approvals-badge").is_some());
    let first =
        cx.update(|window, cx| view.update(cx, |v, cx| v.select("agents.consent", window, cx)));
    assert!(first);
    let nav = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&nav, cx));
    assert_eq!(focused(cx), "option:Connect agent");
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.activity");
    key(cx, "end");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.kill-switch");
    key(cx, "p");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.approvals");

    back(cx);
    assert_eq!(focused(cx), "button:Close agents");
    press(cx, "enter");
    key(cx, "escape");
    assert_eq!(*seen.borrow(), [AgentsEvent::Close, AgentsEvent::Close]);
}

#[gpui::test]
fn a_custom_agent_is_checked_then_granted(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.connect");
    let connect = view.read_with(cx, |v, _| v.connect().clone());
    tab(cx);
    assert_eq!(focused(cx), "agent:Release assistant");
    key(cx, "right");
    assert_eq!(connect.read_with(cx, |c, _| c.selected()), 1);
    key(cx, "end");
    assert_eq!(focused(cx), "agent:Custom agent");
    assert!(cx.debug_bounds("custom-agent").is_some());

    // Continue with nothing filled in: both fields say what's wrong.
    tab(cx);
    assert_eq!(focused(cx), "field:Agent name");
    tab(cx);
    assert_eq!(focused(cx), "field:Endpoint URL");
    tab(cx);
    assert_eq!(focused(cx), "button:Continue");
    press(cx, "enter");
    let (name, url) = connect.read_with(cx, |c, cx| c.errors(cx));
    assert!(name.is_some() && url.is_some());
    assert_eq!(focused(cx), "field:Agent name");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.connect");

    type_text(cx, "Build bot");
    assert!(
        connect.read_with(cx, |c, cx| c.errors(cx)).0.is_none(),
        "clears as you type"
    );
    tab(cx);
    type_text(cx, "http://bots.example.com");
    key(cx, "enter");
    assert_eq!(
        connect.read_with(cx, |c, cx| c.errors(cx)).1.as_deref(),
        Some("The URL must start with https://")
    );
    assert_eq!(focused(cx), "field:Endpoint URL");
    key(cx, "secondary-a");
    type_text(cx, "https://bots.example.com/hook");
    key(cx, "enter");

    // The consent screen.
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.consent");
    let consent = view.read_with(cx, |v, _| v.consent().clone());
    assert_eq!(
        consent.read_with(cx, |c, _| c.agent().name.to_string()),
        "Build bot"
    );
    assert!(cx.debug_bounds("agents.consent:populated").is_some());
    assert_eq!(focused(cx), "checkbox:Read messages in chosen channels");
    assert_eq!(
        consent.read_with(cx, |c, _| c.scopes()),
        [Scope::ReadMessages, Scope::PostMessages]
    );
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "checkbox:Add reactions");
    press(cx, "space");
    tab(cx);
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "checkbox:#announcements");
    key(cx, "right");
    key(cx, "right");
    assert_eq!(focused(cx), "checkbox:#design");
    press(cx, "space");
    assert_eq!(
        consent.read_with(cx, |c, _| c.channels()),
        ["general", "design"]
    );
    tab(cx);
    assert_eq!(focused(cx), "option:30 days");
    key(cx, "right");
    assert_eq!(
        consent.read_with(cx, |c, _| c.expiry()),
        Expiry::UntilRevoked
    );
    tab(cx);
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Grant access");
    press(cx, "enter");

    // Granted: connected, recorded, its first post waits; on to Activity.
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.activity");
    assert!(view.read_with(cx, |v, cx| v.model().read(cx).is_connected("Build bot")));
    assert_eq!(waiting(&view, cx), 4);
    let newest = view.read_with(cx, |v, cx| {
        let a = &v.model().read(cx).activity()[..2];
        (a[0].kind, a[1].kind, a[0].agent.to_string())
    });
    assert_eq!(
        newest,
        (
            ActionKind::AskedApproval,
            ActionKind::Connected,
            "Build bot".into()
        )
    );
    assert_eq!(
        focused(cx),
        "activity:Build bot asked to post an introduction in #general"
    );
}

#[gpui::test]
fn consent_needs_a_scope_and_cancel_goes_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.consent");
    let consent = view.read_with(cx, |v, _| v.consent().clone());
    let first = consent.read_with(cx, |c, cx| c.focus_handle(cx));
    cx.update(|window, cx| window.focus(&first, cx));
    press(cx, "space");
    tab(cx);
    press(cx, "space");
    assert!(consent.read_with(cx, |c, _| c.scopes()).is_empty());
    let problem = cx.update(|window, cx| {
        consent.update(cx, |c, cx| {
            c.grant(window, cx);
            c.problem()
        })
    });
    assert_eq!(problem, Some("Choose at least one thing it can do."));
    cx.run_until_parked();
    assert!(cx.debug_bounds("consent-problem").is_some());
    assert_eq!(focused(cx), "checkbox:Read messages in chosen channels");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.consent");

    // Reading with no channel chosen.
    press(cx, "space");
    assert!(cx.debug_bounds("consent-problem").is_none(), "cleared");
    let deploys = kizuna_client_core::mock::channels()
        .position(|c| c.id == "deploys")
        .unwrap();
    cx.update(|_, cx| consent.update(cx, |c, cx| c.toggle_channel(deploys, cx)));
    assert!(consent.read_with(cx, |c, _| c.channels()).is_empty());
    let problem = cx.update(|window, cx| {
        consent.update(cx, |c, cx| {
            c.grant(window, cx);
            c.problem()
        })
    });
    assert_eq!(problem, Some("Choose at least one channel it can work in."));
    cx.run_until_parked();

    // Cancel: back to the catalogue, nothing granted.
    for _ in 0..9 {
        tab(cx);
        if focused(cx) == "button:Cancel" {
            break;
        }
    }
    assert_eq!(focused(cx), "button:Cancel");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "agents.connect");
    assert_eq!(focused(cx), "agent:Release assistant");
    assert_eq!(waiting(&view, cx), 3);
}

#[gpui::test]
fn activity_opens_rows_and_filters_by_agent(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.activity");
    let feed = view.read_with(cx, |v, _| v.activity().clone());
    tab(cx);
    assert_eq!(focused(cx), "button:Agent: All agents");
    tab(cx);
    assert_eq!(
        focused(cx),
        "activity:Release assistant asked to post release notes in #deploys"
    );
    press(cx, "enter");
    assert!(feed.read_with(cx, |f, _| f.is_open(9)));
    assert!(cx.debug_bounds("activity-details-9").is_some());
    key(cx, "left");
    assert!(!feed.read_with(cx, |f, _| f.is_open(9)));
    key(cx, "right");
    assert!(feed.read_with(cx, |f, _| f.is_open(9)));
    key(cx, "down");
    assert_eq!(focused(cx), "activity:Notes taker read #design");
    key(cx, "r");
    assert_eq!(
        focused(cx),
        "activity:Release assistant reacted 🎉 in #deploys"
    );

    // Only one agent's.
    back(cx);
    assert_eq!(focused(cx), "button:Agent: All agents");
    press(cx, "enter");
    assert!(feed.read_with(cx, |f, _| f.menu_open()));
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(
        feed.read_with(cx, |f, _| f.filter().map(ToString::to_string)),
        Some("Notes taker".into())
    );
    let agents: Vec<String> = feed.read_with(cx, |f, cx| {
        f.shown(cx).iter().map(|a| a.agent.to_string()).collect()
    });
    assert_eq!(agents.len(), 3);
    assert!(agents.iter().all(|a| a == "Notes taker"));
    assert_eq!(focused(cx), "button:Agent: Notes taker");
}

#[gpui::test]
fn approvals_are_approved_or_denied_with_a_reason(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.approvals");
    let approvals = view.read_with(cx, |v, _| v.approvals().clone());
    assert_eq!(waiting(&view, cx), 3);
    tab(cx);
    assert_eq!(focused(cx), "button:Deny");

    // Deny, with a reason (Enter in the field denies).
    press(cx, "enter");
    assert!(approvals.read_with(cx, |a, _| a.dialog_open()));
    assert_eq!(focused(cx), "field:Reason (optional)");
    type_text(cx, "Not until the release is tagged");
    key(cx, "enter");
    assert!(!approvals.read_with(cx, |a, _| a.dialog_open()));
    assert_eq!(waiting(&view, cx), 2);
    let denied = view.read_with(cx, |v, cx| v.model().read(cx).activity()[0].clone());
    assert_eq!(denied.kind, ActionKind::Denied);
    assert_eq!(
        denied.details.last().map(String::as_str),
        Some("Denied by you: Not until the release is tagged")
    );
    assert_eq!(focused(cx), "button:Approve", "on to the next request");

    // Approve: it happens.
    press(cx, "enter");
    assert_eq!(waiting(&view, cx), 1);
    let done = view.read_with(cx, |v, cx| v.model().read(cx).activity()[0].clone());
    assert_eq!(
        (done.kind, done.summary.as_str()),
        (ActionKind::Posted, "posted in #design")
    );

    // Deny with the dialog's button and no reason.
    assert_eq!(focused(cx), "button:Approve");
    back(cx);
    assert_eq!(focused(cx), "button:Deny");
    press(cx, "enter");
    key(cx, "tab");
    key(cx, "tab");
    press(cx, "enter");
    assert_eq!(waiting(&view, cx), 0);
    let last = view.read_with(cx, |v, cx| v.model().read(cx).activity()[0].clone());
    assert_eq!(
        (last.kind, last.summary.as_str()),
        (
            ActionKind::Denied,
            "was denied: create a thread in #dev-ops"
        )
    );
    assert!(cx.debug_bounds("agents.approvals:empty").is_some());
    assert!(cx.debug_bounds("approvals-badge").is_none());
}

#[gpui::test]
fn the_kill_switch_asks_then_stops_everything(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "agents.kill-switch");
    let kill = view.read_with(cx, |v, _| v.kill_switch().clone());
    let stopped =
        |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.model().read(cx).stopped());
    tab(cx);
    assert_eq!(focused(cx), "button:Stop all agents");

    // Cancel is the safe default.
    press(cx, "enter");
    assert!(kill.read_with(cx, |k, _| k.dialog_open()));
    press(cx, "enter");
    assert!(!stopped(cx));
    assert_eq!(focused(cx), "button:Stop all agents");

    press(cx, "enter");
    key(cx, "tab");
    press(cx, "enter");
    assert!(stopped(cx));
    assert!(cx.debug_bounds("agents-stopped").is_some());
    assert_eq!(focused(cx), "button:Resume agents");

    // One agent's switch.
    tab(cx);
    assert_eq!(focused(cx), "switch:Pause Release assistant");
    press(cx, "space");
    assert!(view.read_with(cx, |v, cx| {
        v.model().read(cx).is_paused("Release assistant")
    }));

    back(cx);
    press(cx, "enter");
    assert!(!stopped(cx));
    assert!(cx.debug_bounds("agents-stopped").is_none());
    assert_eq!(focused(cx), "button:Stop all agents");
}
