//! Dialogs and popovers in a headless window (docs/04 §9.9, §11.2): opened by keyboard and by
//! pointer, focus starts on the safe choice (or the popover's first control), Tab stays inside
//! a dialog, Esc closes it and focus goes back to its trigger (with the ×'s tooltip showing,
//! the first Esc hides the tooltip only, WCAG 1.4.13, and the second closes the dialog); a press
//! on the scrim closes a dialog but not an alert; a busy action keeps the dialog open until its
//! owner finishes it; Tab past a popover's end closes it; `dismiss_all` closes what is open in
//! the window, but not a busy dialog. Motion is zeroed.

mod panels_support;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use panels_support::{
    Host, a11y, activate, bounds, focused, open, open_by_keyboard, press, tooltip, walk,
};

fn dialog_open(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> bool {
    host.read_with(cx, |h, _| h.dialog.is_open())
}

fn answers(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> Vec<&'static str> {
    host.read_with(cx, |h, _| h.answers.borrow().clone())
}

/// Tabs round the open dialog until `name` has focus.
fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..4 {
        if focused(cx) == name {
            return;
        }
        press(cx, "tab");
    }
    assert_eq!(focused(cx), name, "Tab reaches it");
}

/// A press on the window's top-left corner: the scrim, while a dialog is open.
fn press_scrim(cx: &mut VisualTestContext) {
    let at = point(px(4.), px(4.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_dialog_opens_by_keyboard_keeps_tab_inside_and_esc_gives_focus_back(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "dialog");
    assert!(dialog_open(&host, cx));
    assert_eq!(focused(cx), "dialog:dialog-later", "the safe choice first");

    // Tab and Shift-Tab go round the dialog's own controls only.
    let round = walk(cx, "tab", 4);
    assert!(
        round.iter().all(|at| at.starts_with("dialog:")),
        "Tab stayed inside: {round:?}"
    );
    for control in ["dialog:close", "dialog:dialog-accept"] {
        assert!(
            round.iter().any(|at| at == control),
            "{control} in {round:?}"
        );
    }
    let back = walk(cx, "shift-tab", 4);
    assert!(back.iter().all(|at| at.starts_with("dialog:")), "{back:?}");

    // Esc closes it; focus goes back to its trigger.
    tab_to(cx, "dialog:dialog-later");
    assert_eq!(press(cx, "escape"), "host:dialog");
    assert!(!dialog_open(&host, cx));
    assert!(bounds(cx, "dialog").is_none(), "gone (motion zeroed)");
}

#[gpui::test]
fn with_the_close_buttons_tooltip_showing_the_first_esc_hides_it_and_the_second_closes(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "dialog");
    tab_to(cx, "dialog:close");
    assert!(
        tooltip(cx).is_some(),
        "the ×'s tooltip shows with keyboard focus"
    );

    // The first Esc hides the tooltip and stops there: the dialog stays, focus stays.
    assert_eq!(press(cx, "escape"), "dialog:close");
    assert!(tooltip(cx).is_none(), "the tooltip is hidden");
    assert!(dialog_open(&host, cx), "the dialog stays");

    // The second does what Esc does there: it closes the dialog.
    assert_eq!(press(cx, "escape"), "host:dialog");
    assert!(!dialog_open(&host, cx));
}

#[gpui::test]
fn an_action_answers_and_the_scrim_closes_a_dialog_but_not_an_alert(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);

    // By pointer: the trigger, then the primary action, which closes it.
    let trigger = bounds(cx, "open-dialog")
        .expect("the trigger is drawn")
        .center();
    cx.simulate_click(trigger, Modifiers::none());
    cx.run_until_parked();
    assert!(dialog_open(&host, cx), "a click opened it");
    let accept = bounds(cx, "dialog-accept").expect("drawn").center();
    cx.simulate_click(accept, Modifiers::none());
    cx.run_until_parked();
    assert!(!dialog_open(&host, cx));
    assert_eq!(answers(&host, cx), ["accept"]);

    // The scrim closes a dialog…
    host.update_in(cx, |h, window, cx| h.open("dialog", window, cx));
    cx.run_until_parked();
    press_scrim(cx);
    assert!(!dialog_open(&host, cx), "the scrim closed the dialog");

    // …but not an alert, which asks a question that needs an answer.
    host.update_in(cx, |h, window, cx| h.open("alert", window, cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "dialog:alert-cancel", "the safe choice first");
    press_scrim(cx);
    assert!(dialog_open(&host, cx), "the alert stays");
    let back = press(cx, "escape");
    assert!(
        !back.starts_with("dialog:") && back != "nothing",
        "Esc closed it: {back}"
    );
    assert!(!dialog_open(&host, cx));
}

#[gpui::test]
fn a_busy_action_keeps_the_dialog_open_until_its_owner_finishes(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    host.update(cx, |h, _| h.busy.set(true));
    open_by_keyboard(cx, "alert");
    assert_eq!(focused(cx), "dialog:alert-cancel");
    assert_eq!(press(cx, "tab"), "dialog:alert-leave");
    activate(cx, "enter");
    assert_eq!(answers(&host, cx), ["leave"]);
    let busy = host.read_with(cx, |h, cx| {
        h.dialog.view().is_some_and(|d| d.read(cx).is_busy())
    });
    assert!(busy, "on its way");

    // Nothing closes it while it is busy: not Esc.
    press(cx, "escape");
    assert!(dialog_open(&host, cx), "Esc waits for the action");

    // Its owner finishes: it closes, and focus goes back to the trigger.
    host.update(cx, |h, cx| {
        if let Some(dialog) = h.dialog.view().cloned() {
            dialog.update(cx, |d, cx| d.finish(true, cx));
        }
    });
    cx.run_until_parked();
    assert!(!dialog_open(&host, cx));
    assert_eq!(focused(cx), "host:alert");
}

#[gpui::test]
fn a_popover_takes_focus_to_its_first_control_and_tab_past_its_end_closes_it(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "popover");
    assert!(host.read_with(cx, |h, _| h.popover.is_open()));
    assert_eq!(focused(cx), "popover:copy");
    assert_eq!(press(cx, "tab"), "popover:open");
    assert_eq!(
        press(cx, "tab"),
        "host:popover",
        "Tab past its end closes it"
    );
    assert!(!host.read_with(cx, |h, _| h.popover.is_open()));

    // A screen reader hears it as a dialog named by its label.
    activate(cx, "enter");
    let tree = a11y(cx);
    let named = tree
        .root
        .walk()
        .into_iter()
        .any(|(_, n)| n.role == "Dialog" && n.label.as_deref() == Some("Link"));
    assert!(named, "{}", tree.root.outline());
}

#[gpui::test]
fn dismissing_all_closes_the_windows_open_dialog_and_gives_focus_back(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "dialog");
    assert!(dialog_open(&host, cx));
    cx.update(|window, cx| kizuna_ui_kit::overlay::dismiss_all(window, cx));
    cx.run_until_parked();
    assert!(!dialog_open(&host, cx), "closed as Esc would");
    assert_eq!(focused(cx), "host:dialog", "focus back on its trigger");
    // Nothing open: nothing happens.
    cx.update(|window, cx| kizuna_ui_kit::overlay::dismiss_all(window, cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "host:dialog");
}

#[gpui::test]
fn dismissing_all_leaves_a_busy_dialog_open(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    host.update(cx, |h, _| h.busy.set(true));
    open_by_keyboard(cx, "alert");
    assert_eq!(press(cx, "tab"), "dialog:alert-leave");
    activate(cx, "enter");
    cx.update(|window, cx| kizuna_ui_kit::overlay::dismiss_all(window, cx));
    cx.run_until_parked();
    assert!(dialog_open(&host, cx), "its action is on its way");

    // Once its action is done and it is usable again, it closes.
    host.update(cx, |h, cx| {
        if let Some(dialog) = h.dialog.view().cloned() {
            dialog.update(cx, |d, cx| d.finish(false, cx));
        }
    });
    cx.run_until_parked();
    assert!(dialog_open(&host, cx), "stays open, usable");
    cx.update(|window, cx| kizuna_ui_kit::overlay::dismiss_all(window, cx));
    cx.run_until_parked();
    assert!(!dialog_open(&host, cx), "no longer busy: closed");
}
