//! What the press core draws, seen from inside a plate in a headless GPUI window: a probe in
//! the first plate reads the text colour it inherits (each state of the fixture has its own
//! content colour) and whether its own hitbox is hovered.

mod press_support;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::tokens::Identity;
use press_support::{Probe, focus, key, key_down, key_up, looks, open};

/// The colours the fixture gives each state (see `press_support::layers`).
struct Contents {
    rest: gpui::Hsla,
    hover: gpui::Hsla,
    pressed: gpui::Hsla,
}

fn contents(cx: &mut VisualTestContext) -> Contents {
    cx.update(|_, cx| {
        let c = &cx.theme().colors;
        Contents {
            rest: c.text_secondary,
            hover: c.text_primary,
            pressed: c.accent_text,
        }
    })
}

fn shown(probe: &Probe) -> Option<gpui::Hsla> {
    probe.get().content
}

fn over_probe(cx: &mut VisualTestContext, probe: &Probe) -> gpui::Point<gpui::Pixels> {
    let at = probe.get().bounds.center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    at
}

#[gpui::test]
fn hover_and_press_each_paint_their_own_look(cx: &mut TestAppContext) {
    let t = open(cx);
    let c = contents(t.cx);
    assert_eq!(shown(&t.probe), Some(c.rest));
    let at = over_probe(t.cx, &t.probe);
    assert_eq!(
        shown(&t.probe),
        Some(c.hover),
        "hover is GPUI's hover refinement"
    );
    t.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    t.cx.run_until_parked();
    assert_eq!(
        shown(&t.probe),
        Some(c.pressed),
        "pressed is its active refinement"
    );
    t.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    t.cx.run_until_parked();
    assert_eq!(shown(&t.probe), Some(c.hover), "let go: hover again");
    assert_eq!(*t.clicks.borrow(), ["first"]);
}

#[gpui::test]
fn holding_space_or_enter_shows_pressed_and_letting_go_presses_once(cx: &mut TestAppContext) {
    let t = open(cx);
    let c = contents(t.cx);
    focus(t.cx, &t.focus[0]);
    for activation in ["space", "enter"] {
        key_down(t.cx, activation);
        assert_eq!(
            shown(&t.probe),
            Some(c.pressed),
            "{activation} held shows pressed"
        );
        assert!(
            t.clicks.borrow().len() < 2,
            "nothing runs until it is let go"
        );
        key_up(t.cx, activation);
        assert_eq!(shown(&t.probe), Some(c.rest), "let go of {activation}");
    }
    assert_eq!(*t.clicks.borrow(), ["first", "first"], "one press each");

    // Another key while it is held cancels the press and its look, as GPUI cancels the click.
    key_down(t.cx, "space");
    key_down(t.cx, "a");
    assert_eq!(shown(&t.probe), Some(c.rest), "cancelled");
    key_up(t.cx, "space");
    assert_eq!(t.clicks.borrow().len(), 2, "no click");

    // Focus moving away mid-press lets go too; coming back doesn't show it pressed.
    key_down(t.cx, "space");
    focus(t.cx, &t.focus[2]);
    focus(t.cx, &t.focus[0]);
    assert_eq!(shown(&t.probe), Some(c.rest));
    key_up(t.cx, "space");
    assert_eq!(t.clicks.borrow().len(), 2);

    // A modified key isn't a press.
    key_down(t.cx, "cmd-enter");
    assert_eq!(shown(&t.probe), Some(c.rest));
    key_up(t.cx, "cmd-enter");
}

#[gpui::test]
fn hover_and_keyboard_focus_never_show_together(cx: &mut TestAppContext) {
    // The press core relies on this (see `press`): GPUI applies hover after focus-visible,
    // which is safe because a key press turns hover off and a mouse move or press turns
    // focus-visible off. If GPUI changes that, this fails.
    let t = open(cx);
    let keyboard =
        |cx: &mut VisualTestContext| cx.update(|window, _| window.last_input_was_keyboard());
    let at = over_probe(t.cx, &t.probe);
    assert!(t.probe.get().hovered, "the pointer is over the probe");
    focus(t.cx, &t.focus[0]);
    key(t.cx, "a");
    assert!(keyboard(t.cx), "a key press shows the ring");
    assert!(
        !t.probe.get().hovered,
        "and nothing under the pointer is hovered"
    );
    over_probe(t.cx, &t.probe);
    assert!(!keyboard(t.cx), "a mouse move hides the ring");
    assert!(t.probe.get().hovered);
    key(t.cx, "a");
    assert!(keyboard(t.cx));
    t.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    t.cx.run_until_parked();
    assert!(!keyboard(t.cx), "a press hides it too");
    t.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}

#[gpui::test]
fn each_render_reads_the_theme_it_draws_with(cx: &mut TestAppContext) {
    let t = open(cx);
    let matsuri = t.cx.update(|_, cx| cx.theme().colors.bg_raised);
    assert_eq!(looks(&t.seen, "first").rest.fill, Some(matsuri));
    let sumi = Preferences {
        identity: Some(Identity::Sumi),
        mode: Mode::Dark,
        ..Preferences::default()
    };
    t.cx.update(|_, cx| theme::set_preferences(sumi, cx));
    t.cx.run_until_parked();
    let (now, text) = t.cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.bg_raised, c.text_secondary)
    });
    assert_ne!(now, matsuri, "the theme changed");
    assert_eq!(
        looks(&t.seen, "first").rest.fill,
        Some(now),
        "the same builder code draws the new theme"
    );
    assert_eq!(shown(&t.probe), Some(text), "and the window shows it");
}
