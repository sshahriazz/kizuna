//! Toasts in a headless window (docs/04 §9.9 *Toast*): in the window's bottom-right corner,
//! newest at the bottom, at most three; a status read politely and an error at once; each
//! leaves after `delay-toast` but not while the pointer is on it, and `delay-toast-resume`
//! after it leaves; errors stay; a toast that leaves with focus in it hands focus to the
//! window, not to nothing.

mod panels_support;

use gpui::{Pixels, TestAppContext, VisualTestContext, px};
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
