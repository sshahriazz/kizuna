//! Slice 1.11's checks: under each simulation of Developer → Network (and
//! Restart server) the views show the right banners and states, and screen
//! readers hear each change of the connection.

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_feature_messaging::{Delivery, Id, MessagePane};

use super::status_bar::{self, Tone};
use super::views::tests::{open, press};
use super::{Route, ShellView};

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

/// The shell, connected to the simulated server.
fn connected(cx: &mut TestAppContext) -> (Entity<ShellView>, &mut VisualTestContext) {
    let (view, cx) = open(cx);
    wait(cx, 300);
    (view, cx)
}

fn pick(view: &Entity<ShellView>, cx: &mut VisualTestContext, id: &str) {
    view.update_in(cx, |v, window, cx| v.me_menu_pick(id, window, cx));
    cx.run_until_parked();
}

fn pane(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> Entity<MessagePane> {
    view.read_with(cx, |v, _| v.pane.clone())
}

/// Writes `text` in the composer and sends it; returns the new message.
fn post(view: &Entity<ShellView>, cx: &mut VisualTestContext, text: &str) -> Id {
    let pane = pane(view, cx);
    pane.update_in(cx, |p, window, cx| {
        p.composer()
            .update(cx, |t, cx| t.update_editor(cx, |ed| ed.insert_text(text)));
        p.send(window, cx);
    });
    cx.run_until_parked();
    pane.read_with(cx, |p, _| p.log().messages.last().map(|m| m.id))
        .expect("a message")
}

fn delivery(view: &Entity<ShellView>, cx: &mut VisualTestContext, id: Id) -> Option<Delivery> {
    let pane = pane(view, cx);
    pane.read_with(cx, |p, _| p.delivery(id))
}

fn bar(cx: &mut VisualTestContext) -> status_bar::Parts {
    cx.update(|_, cx| status_bar::parts(cx))
}

fn heard(cx: &mut VisualTestContext) -> Option<(String, bool)> {
    cx.update(|_, cx| {
        kizuna_session::session(cx)?
            .read(cx)
            .announcement()
            .map(|a| (a.text.to_string(), a.urgent))
    })
}

fn drawn(cx: &mut VisualTestContext, selector: String) -> bool {
    cx.debug_bounds(Box::leak(selector.into_boxed_str()))
        .is_some()
}

/// At start: connecting, then connected with its round trip; screens show
/// content all along; nothing is announced.
#[gpui::test]
fn it_connects_at_start(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(bar(cx).pill, "Connecting…");
    assert!(cx.debug_bounds("messaging.list:populated").is_some());
    wait(cx, 300);
    let parts = bar(cx);
    assert_eq!(
        (parts.pill.as_str(), parts.rtt, parts.tone),
        ("Connected", Some(12), Tone::Good)
    );
    assert_eq!(heard(cx), None);
    assert_eq!(
        view.read_with(cx, |v, _| v.route()),
        Route::Channel("design")
    );
}

/// Offline: every screen shows the offline banner, the composer says
/// posts are queued, a post waits (and says so); back online it goes out.
/// Each change is announced.
#[gpui::test]
fn offline_then_back(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:network:offline");
    assert!(
        cx.debug_bounds("messaging.list:offline").is_some(),
        "the banner"
    );
    assert!(cx.debug_bounds("composer-offline").is_some());
    let parts = bar(cx);
    assert_eq!((parts.pill.as_str(), parts.tone), ("Offline", Tone::Danger));
    let (said, urgent) = heard(cx).unwrap();
    assert!(said.starts_with("You're offline."), "{said}");
    assert!(!urgent);

    let id = post(&view, cx, "Sent from the train");
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Queued));
    assert!(drawn(cx, format!("queued-{id}")));
    assert_eq!(bar(cx).sync, "1 change waiting to send");

    pick(&view, cx, "dev:network:normal");
    assert_eq!(bar(cx).pill, "Connecting…");
    assert!(
        cx.debug_bounds("messaging.list:reconnecting").is_some(),
        "back from offline: reconnecting until it is up"
    );
    wait(cx, 300);
    assert_eq!(
        heard(cx).unwrap().0,
        "Connected again. Sending 1 waiting message."
    );
    assert!(cx.debug_bounds("messaging.list:populated").is_some());
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sending));
    wait(cx, 12);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sent));
    assert!(!drawn(cx, format!("queued-{id}")));
    assert_eq!(bar(cx).sync, "All changes synced");
}

/// High latency: the round trip shows it; a post says "Sending…" until the
/// server answers.
#[gpui::test]
fn high_latency(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:network:high-latency");
    assert_eq!(bar(cx).rtt, Some(1500));
    let id = post(&view, cx, "Anyone there?");
    assert!(drawn(cx, format!("sending-{id}")));
    assert_eq!(bar(cx).sync, "Sending…");
    wait(cx, 1000);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sending));
    wait(cx, 500);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sent));
    assert!(!drawn(cx, format!("sending-{id}")));
}

/// A post is drawn faint until the server has it, then eases solid.
#[gpui::test]
fn a_post_goes_solid_once_the_server_has_it(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    pick(&view, cx, "dev:network:high-latency");
    let id = post(&view, cx, "Anyone there?");
    let opacity = |cx: &mut VisualTestContext| {
        let pane = pane(&view, cx);
        cx.update(|_, cx| pane.read(cx).opacity(id, cx))
            .expect("drawn")
    };
    let pending = kizuna_ui_kit::tokens::PENDING_OPACITY;
    assert_eq!(opacity(cx), pending, "on its way");
    wait(cx, 1500);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sent));
    // The answer came within the last step: somewhere on its way to solid.
    let easing = opacity(cx);
    assert!((pending..1.0).contains(&easing), "easing: {easing}");
    wait(cx, 200);
    assert_eq!(opacity(cx), 1.0, "solid");
}

/// Flaky: the third post fails; it says so (and screen readers hear it at
/// once); Retry sends it again.
#[gpui::test]
fn a_failed_post_and_retry(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:network:flaky");
    let ids: Vec<Id> = (1..=3)
        .map(|i| post(&view, cx, &format!("Post {i}")))
        .collect();
    wait(cx, 12);
    assert_eq!(delivery(&view, cx, ids[0]), Some(Delivery::Sent));
    assert_eq!(delivery(&view, cx, ids[2]), Some(Delivery::Failed));
    assert!(drawn(cx, format!("failed-{}", ids[2])));
    assert_eq!(
        heard(cx),
        Some((
            "Your message couldn't be sent. Retry from its actions.".into(),
            true
        ))
    );

    let pane = pane(&view, cx);
    pane.update(cx, |p, cx| p.retry(ids[2], cx));
    cx.run_until_parked();
    assert_eq!(delivery(&view, cx, ids[2]), Some(Delivery::Sending));
    wait(cx, 12);
    assert_eq!(delivery(&view, cx, ids[2]), Some(Delivery::Sent));
    assert!(!drawn(cx, format!("failed-{}", ids[2])));
}

/// A failed message's actions start with "Retry sending".
#[gpui::test]
fn retry_is_in_the_actions(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:network:flaky");
    for i in 1..=3 {
        post(&view, cx, &format!("Post {i}"));
    }
    wait(cx, 12);
    let pane = pane(&view, cx);
    let failed = pane
        .read_with(cx, |p, _| {
            p.log()
                .messages
                .iter()
                .find(|m| m.delivery == Delivery::Failed)
                .map(|m| m.id)
        })
        .unwrap();
    pane.update_in(cx, |p, window, cx| p.open_actions(failed, None, window, cx));
    cx.run_until_parked();
    // The menu opens on its first item: Enter retries.
    press(&view, cx, "enter");
    assert_eq!(delivery(&view, cx, failed), Some(Delivery::Sending));
}

/// Going too fast (slice 2.3): the post is refused, nothing is posted,
/// screen readers hear "Slow down" once (not "couldn't be sent"), and the
/// status bar counts down until posts may go again.
#[gpui::test]
fn going_too_fast_says_slow_down(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:rate-limit");
    let id = post(&view, cx, "Too fast");
    wait(cx, 12);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Failed));
    assert_eq!(
        heard(cx),
        Some(("Slow down. You can send again in 5 seconds.".into(), true))
    );
    assert_eq!(bar(cx).slow_down, Some(5));
    assert!(cx.debug_bounds("status-bar.slow-down").is_some());
    wait(cx, 2000);
    assert_eq!(bar(cx).slow_down, Some(3));
    wait(cx, 3000);
    assert_eq!(bar(cx).slow_down, None);
    assert!(cx.debug_bounds("status-bar.slow-down").is_none());

    // Then it goes.
    pane(&view, cx).update(cx, |p, cx| p.retry(id, cx));
    wait(cx, 12);
    assert_eq!(delivery(&view, cx, id), Some(Delivery::Sent));
}

/// Restart server: reconnecting (banner, status bar, announced once), the
/// tries back off, then it's back and says so.
#[gpui::test]
fn a_server_restart(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:restart");
    assert!(cx.debug_bounds("messaging.list:reconnecting").is_some());
    assert!(cx.debug_bounds("composer-offline").is_some(), "posts wait");
    assert_eq!(bar(cx).pill, "Reconnecting…");
    assert_eq!(
        heard(cx).unwrap().0,
        "Lost the connection to the server. Reconnecting…"
    );
    wait(cx, 1000);
    assert_eq!(bar(cx).pill, "Reconnecting (try 2)…");
    wait(cx, 2000);
    assert_eq!(bar(cx).pill, "Connected");
    assert_eq!(heard(cx).unwrap().0, "Connected again.");
    assert!(cx.debug_bounds("messaging.list:populated").is_some());
}

/// Developer → Screen state still forces any state over the connection, and
/// "Follow the connection" lets go.
#[gpui::test]
fn a_forced_state_wins_until_released(cx: &mut TestAppContext) {
    let (view, cx) = connected(cx);
    pick(&view, cx, "dev:state:error");
    assert!(cx.debug_bounds("messaging.list:error").is_some());
    pick(&view, cx, "dev:network:offline");
    assert!(cx.debug_bounds("messaging.list:error").is_some());
    pick(&view, cx, "dev:state:follow");
    assert!(cx.debug_bounds("messaging.list:offline").is_some());
}
