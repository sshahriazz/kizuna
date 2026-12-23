//! Toasts in a headless window (docs/04 §9.9 *Toast*): in the window's bottom-right corner,
//! newest at the bottom, at most three; a status read politely and an error at once; each
//! leaves after `delay-toast` but not while the pointer is on it, and `delay-toast-resume`
//! after it leaves; errors stay; a toast that leaves with focus in it hands focus to the
//! window, not to nothing.

mod panels_support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    InteractiveElement as _, IntoElement as _, Pixels, Styled as _, TestAppContext,
    VisualTestContext, div, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::overlay::{ToastTone, toast};
use panels_support::{
    Host, a11y, activate, bounds, focused, frame, hover, hover_nothing, ms, open, press, settle,
};

fn push(host: &gpui::Entity<Host>, cx: &mut VisualTestContext, tone: ToastTone, says: &str) {
    let made = toast(says.to_owned()).tone(tone);
    host.update(cx, |h, cx| {
        h.push(made, cx);
    });
    cx.run_until_parked();
}

/// Within a pixel (layout rounds).
fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.)
}

fn showing(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> usize {
    host.read_with(cx, |h, cx| h.toaster.read(cx).showing())
}

#[gpui::test]
fn toasts_stack_in_the_corner_newest_at_the_bottom_at_most_three(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    for i in 0..4 {
        push(&host, cx, ToastTone::Neutral, &format!("Toast {i}"));
    }
    // A toast just pushed is placed once it has been measured: the next frame.
    frame(cx, 16);
    assert_eq!(showing(&host, cx), 3, "the oldest gave way");
    assert!(bounds(cx, "toast-0").is_none(), "gone");
    let [a, b, c] = [1, 2, 3].map(|i| bounds(cx, &format!("toast-{i}")).expect("drawn"));
    assert!(
        a.bottom() <= b.top() && b.bottom() <= c.top(),
        "newest at the bottom, apart: {a:?} {b:?} {c:?}"
    );
    let (margin, viewport) = cx.update(|window, cx| {
        (
            cx.theme().layout.toast_window_margin,
            window.viewport_size(),
        )
    });
    assert!(
        near(c.bottom(), viewport.height - margin),
        "the corner's margin below: {c:?}"
    );
    assert!(
        near(c.right(), viewport.width - margin),
        "and to the right: {c:?}"
    );
}

#[gpui::test]
fn a_status_is_read_politely_and_an_error_at_once(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    push(&host, cx, ToastTone::Success, "Invite sent.");
    push(&host, cx, ToastTone::Danger, "Couldn't upload the file.");
    frame(cx, 16);
    let tree = a11y(cx);
    let nodes: Vec<_> = tree.root.walk().into_iter().map(|(_, n)| n).collect();
    let has = |role: &str, label: &str| {
        nodes
            .iter()
            .any(|n| n.role == role && n.label.as_deref() == Some(label))
    };
    assert!(has("Status", "Invite sent."), "{}", tree.root.outline());
    assert!(
        has("Alert", "Couldn't upload the file."),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_toast_waits_while_hovered_and_leaves_after_the_resume_delay(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    let (delay, resume) = cx.update(|_, cx| {
        let d = &cx.theme().motion.delay;
        (d.toast, d.toast_resume)
    });
    push(&host, cx, ToastTone::Neutral, "Message deleted.");
    settle(cx);
    assert_eq!(showing(&host, cx), 1);

    // The pointer on it: it stays past its delay.
    hover(cx, "toast-0");
    frame(cx, ms(delay) + ms(resume));
    assert_eq!(showing(&host, cx), 1, "held while hovered");

    // The pointer leaves: it stays the resume delay more, then leaves.
    hover_nothing(cx);
    frame(cx, ms(resume) / 2);
    assert_eq!(showing(&host, cx), 1, "not yet");
    frame(cx, ms(resume));
    assert_eq!(showing(&host, cx), 0, "left");
    settle(cx);
    assert!(bounds(cx, "toast-0").is_none(), "faded out");

    // An error stays.
    push(&host, cx, ToastTone::Danger, "Couldn't send.");
    settle(cx);
    frame(cx, ms(delay) * 3);
    assert_eq!(showing(&host, cx), 1, "an error stays until dismissed");
}

#[gpui::test]
fn dismissing_the_focused_toast_gives_focus_to_the_window(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    push(&host, cx, ToastTone::Success, "Invite sent.");
    frame(cx, 16);
    // Its × comes last in the Tab order, after the window's controls.
    let mut reached = false;
    for _ in 0..12 {
        if press(cx, "tab") == "toast:close-0" {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab reaches the toast's ×");
    activate(cx, "enter");
    frame(cx, 16);
    assert_eq!(showing(&host, cx), 0, "dismissed");
    assert_eq!(focused(cx), "host:root", "the window's, not nothing");
}

/// A toast standing for someone's message, noting what is done with it in `did`.
fn notice(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<&'static str>>> {
    let did = Rc::new(RefCell::new(Vec::new()));
    let note = |what: &'static str| {
        let did = Rc::clone(&did);
        move |_: &mut gpui::Window, _: &mut gpui::App| did.borrow_mut().push(what)
    };
    let made = toast("Can you check the rail spacing?")
        .title("Mei Chen in #design")
        .leading(|_, _| div().id("face").size(px(32.)).into_any_element())
        .other_action("Mark as read", note("read"))
        .action("Reply", note("reply"))
        .on_open(note("open"));
    host.update(cx, |h, cx| {
        h.push(made, cx);
    });
    frame(cx, 16);
    did
}

/// It never takes focus; Tab reaches its buttons in the order they are drawn, and Esc there
/// dismisses it, focus going to the window.
#[gpui::test]
fn someones_message_is_heard_whole_reached_by_tab_and_dismissed_by_esc(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    let before = focused(cx);
    let did = notice(&host, cx);
    assert_eq!(focused(cx), before, "arriving takes no focus");
    let tree = a11y(cx);
    let heard: Vec<_> = tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Status")
        .filter_map(|(_, n)| n.label.clone())
        .collect();
    assert_eq!(
        heard,
        ["Mei Chen in #design: Can you check the rail spacing?"],
        "one live region, once"
    );
    let mut order = Vec::new();
    for _ in 0..14 {
        let at = press(cx, "tab");
        if at.starts_with("toast:") {
            order.push(at);
        }
    }
    order.truncate(3);
    assert_eq!(order, ["toast:close-0", "toast:other-0", "toast:action-0"]);
    // (On the ×, the first Esc takes its tooltip away, as on any icon button.)
    while focused(cx) != "toast:other-0" {
        press(cx, "tab");
    }
    press(cx, "escape");
    frame(cx, 16);
    assert_eq!(showing(&host, cx), 0);
    assert_eq!(focused(cx), "host:root");
    assert!(did.borrow().is_empty(), "Esc does nothing else");
}

/// A click on its words opens it, once; its buttons do theirs; each dismisses it.
#[gpui::test]
fn someones_message_opens_on_a_click_and_its_buttons_do_theirs(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    let did = notice(&host, cx);
    let words = bounds(cx, "toast-open").expect("drawn");
    cx.simulate_click(words.center(), gpui::Modifiers::default());
    frame(cx, 16);
    assert_eq!(*did.borrow(), ["open"]);
    assert_eq!(showing(&host, cx), 0);

    let did = notice(&host, cx);
    while focused(cx) != "toast:other-1" {
        press(cx, "tab");
    }
    activate(cx, "enter");
    frame(cx, 16);
    assert_eq!(*did.borrow(), ["read"]);
    assert_eq!(showing(&host, cx), 0);
}

/// The composer's height kept clear under the stack.
#[gpui::test]
fn the_stack_keeps_clear_of_what_is_at_the_windows_bottom(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    push(&host, cx, ToastTone::Neutral, "Message deleted.");
    frame(cx, 16);
    let before = bounds(cx, "toast-0").expect("drawn");
    host.update(cx, |h, cx| {
        h.toaster.update(cx, |t, cx| t.keep_clear(px(120.), cx));
    });
    frame(cx, 16);
    let after = bounds(cx, "toast-0").expect("drawn");
    assert!(
        near(before.bottom() - after.bottom(), px(120.)),
        "{after:?}"
    );
}
