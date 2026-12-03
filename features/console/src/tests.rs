//! The System Console, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext,
};
use kizuna_ui_kit::focus;

use super::*;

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

fn tabs(cx: &mut VisualTestContext, n: usize) {
    for _ in 0..n {
        tab(cx);
    }
}

fn seconds(cx: &mut VisualTestContext, n: u64) {
    cx.executor().advance_clock(Duration::from_secs(n));
    cx.run_until_parked();
}

/// The console in a window, focus on its navigation, showing `screen`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    screen: &str,
) -> (Entity<SystemConsole>, &'a mut VisualTestContext) {
    cx.update(kizuna_ui_kit::init);
    let (view, cx) = cx.add_window_view(SystemConsole::new);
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

#[test]
fn the_inventory_is_complete() {
    assert!(
        SCREENS
            .iter()
            .all(|s| s.area == "System Console (operators)")
    );
    assert!(SCREENS.iter().all(|s| s.place == Place::Page));
    assert!(SCREENS.iter().all(|s| s.id.starts_with("console.")));
    assert_eq!(thousands(1_284), "1,284");
    assert_eq!(duration(65), "1:05");
    assert_eq!(duration(3_723), "1:02:03");
}

#[gpui::test]
fn every_screen_is_selected_and_the_page_closes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.supervision");
    let (seen, _sub) = events::<_, ConsoleEvent>(&view, cx);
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
        cx.update(|window, cx| view.update(cx, |v, cx| v.select("console.nope", window, cx)));
    assert!(!unknown);
    assert!(cx.debug_bounds("console-environment-staging").is_some());

    // The navigation: ↑ ↓ and the screen follows.
    let first =
        cx.update(|window, cx| view.update(cx, |v, cx| v.select(SCREENS[0].id, window, cx)));
    assert!(first);
    let nav = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&nav, cx));
    assert_eq!(focused(cx), "option:Supervision tree");
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "console.nodes");
    key(cx, "end");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "console.chaos");
    key(cx, "e");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "console.events");

    // Close, and Esc.
    cx.update(|window, cx| window.focus_prev(cx));
    assert_eq!(focused(cx), "button:Close System Console");
    press(cx, "enter");
    key(cx, "escape");
    assert_eq!(*seen.borrow(), [ConsoleEvent::Close, ConsoleEvent::Close]);
}

#[gpui::test]
fn the_supervision_tree_moves_collapses_and_restarts(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.supervision");
    let tree = view.read_with(cx, |v, _| v.supervision().clone());
    tab(cx);
    assert_eq!(focused(cx), "button:Pause");
    tab(cx);
    assert_eq!(focused(cx), "tree:Supervision tree");
    let active = |cx: &mut VisualTestContext| tree.read_with(cx, |t, _| t.active().to_string());
    let visible = |cx: &mut VisualTestContext, name: &str| {
        tree.read_with(cx, |t, _| t.visible_names().iter().any(|n| n == name))
    };
    assert_eq!(active(cx), "Root");
    assert!(
        !visible(cx, "Connection worker 1"),
        "SessionSup starts collapsed"
    );

    // ↓, then ← collapses and → expands; → again goes in, ← goes back up.
    key(cx, "down");
    assert_eq!(active(cx), "GatewaySup");
    key(cx, "left");
    assert!(!visible(cx, "Listener"));
    key(cx, "right");
    assert!(visible(cx, "Listener"));
    key(cx, "right");
    assert_eq!(active(cx), "Listener");
    key(cx, "left");
    assert_eq!(active(cx), "GatewaySup");
    key(cx, "end");
    assert_eq!(active(cx), "Agents broker");
    key(cx, "home");
    assert_eq!(active(cx), "Root");

    // Typing jumps; Enter toggles a supervisor.
    key(cx, "c");
    assert_eq!(active(cx), "ChannelSup");
    press(cx, "enter");
    assert!(!visible(cx, "general"));
    press(cx, "enter");
    assert!(visible(cx, "general"));
    key(cx, "right");
    key(cx, "down");
    assert_eq!(active(cx), "general");
    assert!(cx.debug_bounds("proc-general").is_some());

    // Live: the mailboxes move every second.
    let depths = |cx: &mut VisualTestContext| {
        tree.read_with(cx, |t, _| {
            t.procs().iter().map(|p| p.mailbox).collect::<Vec<_>>()
        })
    };
    let before = depths(cx);
    seconds(cx, 3);
    assert_ne!(depths(cx), before, "live");
    assert_eq!(
        tree.read_with(cx, |t, _| t.updated_label()),
        "Updated 1s ago"
    );

    // Pause holds them still while the age counts on; Resume catches up.
    tab(cx);
    assert_eq!(focused(cx), "button:Restart general");
    cx.update(|window, cx| {
        window.focus_prev(cx);
        window.focus_prev(cx);
    });
    assert_eq!(focused(cx), "button:Pause");
    press(cx, "enter");
    assert!(tree.read_with(cx, |t, _| t.is_paused()));
    let held = depths(cx);
    seconds(cx, 4);
    assert_eq!(depths(cx), held, "paused");
    assert_eq!(
        tree.read_with(cx, |t, _| t.updated_label()),
        "Updated 5s ago"
    );
    assert_eq!(focused(cx), "button:Resume");
    press(cx, "enter");
    assert!(!tree.read_with(cx, |t, _| t.is_paused()));
    assert_eq!(
        tree.read_with(cx, |t, _| t.updated_label()),
        "Updated 1s ago"
    );

    // Restart: the counter goes up; back to running a second later.
    let restarts = |cx: &mut VisualTestContext| {
        tree.read_with(cx, |t, _| {
            let p = t.find("general").unwrap();
            (p.restarts, p.status)
        })
    };
    assert_eq!(restarts(cx), (1, ProcStatus::Running));
    tabs(cx, 2);
    assert_eq!(focused(cx), "button:Restart general");
    press(cx, "enter");
    assert_eq!(restarts(cx), (2, ProcStatus::Restarting));
    seconds(cx, 1);
    assert_eq!(restarts(cx), (2, ProcStatus::Running));
}

#[gpui::test]
fn processes_crash_and_restart_by_themselves(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.supervision");
    let tree = view.read_with(cx, |v, _| v.supervision().clone());
    let total = |cx: &mut VisualTestContext| {
        tree.read_with(cx, |t, _| t.procs().iter().map(|p| p.restarts).sum::<u32>())
    };
    let before = total(cx);
    seconds(cx, supervision::CRASH_EVERY);
    assert_eq!(total(cx), before + 1);
}

#[gpui::test]
fn channels_move_between_nodes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.nodes");
    let nodes = view.read_with(cx, |v, _| v.nodes().clone());
    let (seen, _sub) = events::<_, ConsoleEvent>(&view, cx);
    assert_eq!(
        nodes.read_with(cx, |n, _| n.status("node-c")),
        Some(NodeStatus::Unhealthy)
    );
    assert!(cx.debug_bounds("placement-dev-ops").is_some());

    tab(cx);
    assert_eq!(focused(cx), "button:Drain node-a");
    tabs(cx, 3);
    assert_eq!(focused(cx), "row:announcements");
    key(cx, "down");
    key(cx, "down");
    key(cx, "down");
    key(cx, "down");
    assert_eq!(focused(cx), "row:dev-ops");
    assert_eq!(
        nodes.read_with(cx, |n, _| n.node_of("dev-ops")),
        Some("node-c")
    );

    // Enter: "Move to…"; Esc closes only the menu.
    press(cx, "enter");
    assert!(nodes.read_with(cx, |n, _| n.menu_open()));
    key(cx, "escape");
    assert!(!nodes.read_with(cx, |n, _| n.menu_open()));
    assert!(seen.borrow().is_empty(), "the page stays open");
    assert_eq!(focused(cx), "row:dev-ops");
    press(cx, "enter");
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(
        nodes.read_with(cx, |n, _| n.node_of("dev-ops")),
        Some("node-b")
    );
    assert!(!nodes.read_with(cx, |n, _| n.menu_open()));

    // An unhealthy node can't take channels; draining one empties it.
    let refused =
        cx.update(|_, cx| nodes.update(cx, |n, cx| n.move_channel("music", "node-c", cx)));
    assert!(!refused);
    assert_eq!(focused(cx), "row:dev-ops");
    cx.update(|window, cx| window.focus_prev(cx));
    assert_eq!(focused(cx), "button:Drain node-c");
    press(cx, "enter");
    assert_eq!(
        nodes.read_with(cx, |n, _| n.status("node-c")),
        Some(NodeStatus::Draining)
    );
    assert!(
        nodes
            .read_with(cx, |n, _| n.channels_on("node-c"))
            .is_empty()
    );
    assert_eq!(focused(cx), "button:Undrain node-c");
    press(cx, "enter");
    assert_eq!(
        nodes.read_with(cx, |n, _| n.status("node-c")),
        Some(NodeStatus::Healthy)
    );
}

#[gpui::test]
fn the_event_tail_filters_pauses_and_follows(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.events");
    let tail = view.read_with(cx, |v, _| v.events().clone());
    let total = tail.read_with(cx, |t, _| t.total());
    let shown = tail.read_with(cx, |t, _| t.shown_len());
    assert_eq!(total, 600);
    assert!(shown < total, "debug starts off");
    assert!(tail.read_with(cx, |t, _| t.shown().all(|e| e.level != Level::Debug)));
    // Only the rows on screen are drawn.
    let last = tail.read_with(cx, |t, _| t.active().unwrap().seq);
    assert!(
        cx.debug_bounds(Box::leak(format!("event-{last}").into_boxed_str()))
            .is_some()
    );
    let first = tail.read_with(cx, |t, _| t.shown().next().unwrap().seq);
    assert!(
        cx.debug_bounds(Box::leak(format!("event-{first}").into_boxed_str()))
            .is_none()
    );

    // The level toggles.
    tab(cx);
    assert_eq!(focused(cx), "toggle:debug");
    press(cx, "space");
    assert!(tail.read_with(cx, |t, _| t.level_on(Level::Debug)));
    assert_eq!(tail.read_with(cx, |t, _| t.shown_len()), total);
    tabs(cx, 3);
    assert_eq!(focused(cx), "toggle:error");
    press(cx, "enter");
    assert!(tail.read_with(cx, |t, _| t.shown().all(|e| e.level != Level::Error)));
    press(cx, "enter");

    // The text filter.
    tab(cx);
    assert_eq!(focused(cx), "field:Filter events");
    cx.simulate_input("search");
    cx.run_until_parked();
    let matching = tail.read_with(cx, |t, _| t.shown_len());
    assert!(matching > 0 && matching < total);
    assert!(tail.read_with(cx, |t, _| {
        t.shown()
            .all(|e| e.source.contains("search") || e.message.to_lowercase().contains("search"))
    }));
    for _ in 0..6 {
        key(cx, "backspace");
    }
    assert_eq!(tail.read_with(cx, |t, _| t.shown_len()), total);

    // Live: two events a second, and Follow keeps the newest highlighted.
    seconds(cx, 3);
    assert_eq!(tail.read_with(cx, |t, _| t.total()), total + 6);
    assert_eq!(
        tail.read_with(cx, |t, _| t.active().unwrap().seq),
        (total + 5) as u64
    );

    // Pause holds new events back; Resume adds them.
    tab(cx);
    assert_eq!(focused(cx), "button:Pause");
    press(cx, "enter");
    seconds(cx, 2);
    assert_eq!(
        tail.read_with(cx, |t, _| (t.total(), t.pending())),
        (total + 6, 4)
    );
    assert_eq!(focused(cx), "button:Resume (4 new)");
    press(cx, "enter");
    assert_eq!(
        tail.read_with(cx, |t, _| (t.total(), t.pending())),
        (total + 10, 0)
    );

    // Reading back stops following; End follows again.
    tab(cx);
    assert_eq!(focused(cx), "switch:Follow");
    tab(cx);
    assert_eq!(focused(cx), "list:Events");
    key(cx, "up");
    assert!(!tail.read_with(cx, |t, _| t.follows()));
    let reading = tail.read_with(cx, |t, _| t.active().unwrap().seq);
    seconds(cx, 1);
    assert_eq!(tail.read_with(cx, |t, _| t.active().unwrap().seq), reading);
    key(cx, "end");
    assert!(tail.read_with(cx, |t, _| t.follows()));
    cx.update(|window, cx| window.focus_prev(cx));
    press(cx, "space");
    assert!(!tail.read_with(cx, |t, _| t.follows()), "the switch too");
}

#[gpui::test]
fn metrics_describe_themselves_and_change_range(cx: &mut TestAppContext) {
    assert_eq!(
        metrics::describe(
            Metric::MessagesPerSecond,
            Range::FiveMinutes,
            &[120.0, 150.0, 180.0]
        ),
        "Messages per second: 180/s. Rising from 120/s to 180/s over the last 5 minutes."
    );
    assert_eq!(
        metrics::describe(Metric::P99Latency, Range::OneHour, &[90.0, 60.0]),
        "p99 latency: 60 ms. Falling from 90 ms to 60 ms over the last hour."
    );
    assert_eq!(
        metrics::series(Metric::Cpu, Range::FiveMinutes, 0),
        metrics::series(Metric::Cpu, Range::FiveMinutes, 9),
        "a point every 10 seconds"
    );
    assert_ne!(
        metrics::series(Metric::Cpu, Range::FiveMinutes, 0),
        metrics::series(Metric::Cpu, Range::FiveMinutes, 10)
    );

    let (view, cx) = open(cx, "console.metrics");
    let m = view.read_with(cx, |v, _| v.metrics().clone());
    assert!(cx.debug_bounds("metric-5").is_some());
    assert!(
        m.read_with(cx, |m, _| m.description(Metric::ErrorRate))
            .ends_with("over the last 5 minutes.")
    );

    tab(cx);
    assert_eq!(focused(cx), "button:5 minutes");
    press(cx, "enter");
    assert!(m.read_with(cx, |m, _| m.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(m.read_with(cx, |m, _| m.range()), Range::OneDay);
    assert!(
        m.read_with(cx, |m, _| m.description(Metric::Memory))
            .ends_with("over the last day.")
    );

    tab(cx);
    assert_eq!(focused(cx), "tile:Messages per second");
    key(cx, "right");
    assert_eq!(focused(cx), "tile:p99 latency");
}

#[gpui::test]
fn chaos_asks_first_and_is_locked_in_production(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, "console.chaos");
    let chaos = view.read_with(cx, |v, _| v.chaos().clone());
    tab(cx);
    assert_eq!(focused(cx), "button:Staging");
    tab(cx);
    assert_eq!(focused(cx), "button:Run kill a random channel process");

    // Cancel is the safe default.
    press(cx, "enter");
    assert!(chaos.read_with(cx, |c, _| c.dialog_open()));
    press(cx, "enter");
    assert!(!chaos.read_with(cx, |c, _| c.is_running("kill-channel")));
    assert_eq!(focused(cx), "button:Run kill a random channel process");

    press(cx, "enter");
    key(cx, "tab");
    press(cx, "enter");
    assert!(chaos.read_with(cx, |c, _| c.is_running("kill-channel")));
    assert!(cx.debug_bounds("running-kill-channel").is_some());
    seconds(cx, 12);
    assert_eq!(focused(cx), "button:Stop kill a random channel process");
    press(cx, "enter");
    assert!(!chaos.read_with(cx, |c, _| c.is_running("kill-channel")));

    // Experiments stop by themselves.
    cx.update(|_, cx| chaos.update(cx, |c, cx| c.start(2, cx)));
    seconds(cx, chaos::LIMIT);
    assert!(!chaos.read_with(cx, |c, _| c.is_running("latency")));

    // Production: no experiments, and what's running stops.
    cx.update(|_, cx| chaos.update(cx, |c, cx| c.start(1, cx)));
    cx.update(|window, cx| window.focus_prev(cx));
    assert_eq!(focused(cx), "button:Staging");
    press(cx, "enter");
    assert!(chaos.read_with(cx, |c, _| c.menu_open()));
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, cx| v.environment(cx)),
        Environment::Production
    );
    assert!(cx.debug_bounds("console.chaos:permission-denied").is_some());
    assert!(cx.debug_bounds("console.chaos:populated").is_none());
    assert!(cx.debug_bounds("console-environment-production").is_some());
    assert!(!chaos.read_with(cx, |c, _| c.is_running("partition")));
    cx.update(|_, cx| chaos.update(cx, |c, cx| c.start(0, cx)));
    assert!(
        !chaos.read_with(cx, |c, _| c.is_running("kill-channel")),
        "refused"
    );

    cx.update(|_, cx| view.update(cx, |v, cx| v.set_environment(Environment::Development, cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("console.chaos:populated").is_some());
}
