//! Focus out of an overlay in a headless window (docs/04 §11.2, *Overlays* and *Lost focus*):
//! focus goes back to the trigger only if it was in the overlay (or nowhere) as it closed, so a
//! menu action that moved it on purpose keeps it there; a trigger that is still alive but no
//! longer drawn (a row out of a virtual list's window) hands focus to the owner's fallback,
//! whether it went before or as the overlay closed; and a modal dialog is one named dialog for
//! screen readers. Motion is zeroed.

mod overlay_support;

use gpui::{DismissEvent, TestAppContext, VisualTestContext};
use kizuna_ui_kit::a11y::Snapshot;
use overlay_support::{Host, activate, focused, open, open_by_keyboard, press};

fn popover_open(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> bool {
    host.read_with(cx, |h, _| h.popover.is_open())
}

/// Focuses the trigger `label` and opens its overlay with Enter.
fn reopen(host: &gpui::Entity<Host>, cx: &mut VisualTestContext, label: &str) {
    host.update_in(cx, |h, window, cx| {
        let trigger = h.trigger(label).focus.clone().expect("a trigger");
        window.focus(&trigger, cx);
    });
    cx.run_until_parked();
    activate(cx, "enter");
}

fn set_drawn(host: &gpui::Entity<Host>, cx: &mut VisualTestContext, drawn: bool) {
    host.update(cx, |h, cx| {
        h.triggers[0].drawn = drawn;
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn focus_goes_back_only_if_it_was_in_the_overlay_or_nowhere(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);

    // A menu action that moves focus elsewhere, then closes the menu: focus stays there.
    open_by_keyboard(cx, "Popover");
    assert_eq!(focused(cx), "popover:One");
    host.update_in(cx, |h, window, cx| {
        let behind = h.trigger("Behind").focus.clone().expect("a trigger");
        window.focus(&behind, cx);
        let popover = h.popover.view().cloned().expect("open");
        popover.update(cx, |_, cx| cx.emit(DismissEvent));
    });
    cx.run_until_parked();
    assert!(!popover_open(&host, cx));
    assert_eq!(
        focused(cx),
        "trigger:Behind",
        "focus stays where the action put it"
    );

    // Tab past the end still comes back to the trigger.
    reopen(&host, cx, "Popover");
    assert_eq!(focused(cx), "popover:One");
    assert_eq!(press(cx, "tab"), "popover:Pick");
    assert_eq!(press(cx, "tab"), "trigger:Popover", "Tab past the end");
    assert!(!popover_open(&host, cx));

    // Nothing has focus as it closes: focus goes back to the trigger.
    activate(cx, "enter");
    assert!(popover_open(&host, cx));
    host.update_in(cx, |h, window, cx| {
        window.blur(cx);
        h.popover.close(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "trigger:Popover");
}

#[gpui::test]
fn focus_falls_back_when_the_trigger_is_alive_but_not_drawn(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);

    // The trigger's row leaves the list's window while the popover is open.
    open_by_keyboard(cx, "Popover");
    set_drawn(&host, cx, false);
    assert!(
        host.read_with(cx, |h, _| h.trigger("Popover").focus.is_some()),
        "still alive"
    );
    assert_eq!(press(cx, "escape"), "host:root", "the fallback, not nowhere");

    // It leaves in the same update as the popover closes: focus goes back to it (it was drawn
    // last frame), it isn't drawn in the next, and the slot moves focus to the fallback.
    set_drawn(&host, cx, true);
    reopen(&host, cx, "Popover");
    assert_eq!(focused(cx), "popover:One");
    host.update_in(cx, |h, window, cx| {
        h.triggers[0].drawn = false;
        h.popover.close(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "host:root", "the fallback, not nowhere");
    cx.update(|window, cx| {
        assert!(
            window.focused(cx).is_some_and(|f| f.is_rendered(window)),
            "focus is on something drawn"
        );
    });
}

#[gpui::test]
fn a_modal_dialog_is_one_named_dialog_for_screen_readers(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    host.update_in(cx, |h, window, cx| h.open("Dialog", window, cx));
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx.update(|window, _| window.debug_a11y_tree_json());
    let json = json.unwrap_or_else(|| panic!("an accessibility tree"));
    let tree = Snapshot::parse(&json).unwrap_or_else(|e| panic!("a tree GPUI wrote: {e:?}"));
    let dialogs: Vec<_> = tree
        .root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .filter(|node| node.role == "Dialog")
        .collect();
    // GPUI's dump leaves out AccessKit's `modal` flag; `press::modal`'s unit test pins that
    // the layer's node gets it. Here: there is one such node, the layer's, and it is named.
    assert_eq!(dialogs.len(), 1, "one dialog: {}", tree.root.outline());
    let dialog = dialogs[0];
    assert_eq!(dialog.label.as_deref(), Some("dialog"));
    assert!(
        dialog
            .element_id
            .as_deref()
            .is_some_and(|id| id.contains("\"dialog\"")),
        "the layer's panel wrapper: {:?}",
        dialog.element_id
    );
}
