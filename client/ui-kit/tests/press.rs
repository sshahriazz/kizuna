//! The press core in a headless GPUI window, through a small fixture component built the
//! way every kit component is (design rule 4): a constructor with the id and the label, then
//! the shared traits, the theme read in `render`. Written against the prelude only.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, VisualTestContext,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::Looks;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::tokens::Identity;

/// What each plate looked like when it last rendered.
type Seen = Rc<RefCell<Vec<(&'static str, Looks)>>>;
type Clicks = Rc<RefCell<Vec<&'static str>>>;

/// A fixture: a pressable plate with a label, toggleable and selectable.
#[derive(IntoElement)]
struct Plate {
    name: &'static str,
    size: Size,
    press: Press,
    seen: Seen,
}

impl Plate {
    fn new(name: &'static str, seen: &Seen) -> Self {
        Self {
            name,
            size: Size::Default,
            press: Press::default(),
            seen: seen.clone(),
        }
    }

    fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    fn busy(mut self, busy: bool) -> Self {
        self.press = self.press.busy(busy);
        self
    }
}

impl Disableable for Plate {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Plate {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Selectable for Plate {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

impl Toggleable for Plate {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Sizable for Plate {
    fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Plate {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let c = &theme.colors;
        let on = self.press.toggled() != ToggleState::Off || self.press.is_selected();
        let layers = Layers {
            style: Paint::CLEAR
                .fill(c.bg_raised)
                .edge(c.border_strong)
                .content(c.text_primary)
                .shadow(Shadow::Button),
            value: if on {
                Paint::CLEAR.fill(c.bg_selected).content(c.accent_text)
            } else {
                Paint::CLEAR
            },
            hover: Paint::CLEAR.fill(c.bg_hover),
            pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
            disabled: Paint::CLEAR
                .edge(c.border_subtle)
                .content(c.text_disabled)
                .shadow(Shadow::None),
        };
        self.seen
            .borrow_mut()
            .push((self.name, layers.resolve(self.press.is_disabled(), theme)));
        let name = self.name;
        let el = div()
            .id(name)
            .debug_selector(move || name.to_string())
            .role(Role::Button)
            .aria_label(name)
            .h(self.size.control_height(theme))
            .border(theme.line.edge)
            .child(name);
        self.press.wire(el, &layers, window, theme)
    }
}

/// A view of five plates: enabled, disabled, enabled, busy, and a mixed toggle that is
/// selected.
struct Bench {
    focus: Vec<FocusHandle>,
    clicks: Clicks,
    seen: Seen,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let plate = |i: usize, name: &'static str| {
            let clicks = self.clicks.clone();
            Plate::new(name, &self.seen)
                .focusable(&self.focus[i])
                .on_click(move |_, _, _| clicks.borrow_mut().push(name))
        };
        div()
            .flex()
            .flex_col()
            .child(plate(0, "first"))
            .child(plate(1, "locked").disabled(true))
            .child(plate(2, "last").size(Size::Small))
            .child(plate(3, "busy").busy(true))
            .child(
                plate(4, "mixed")
                    .toggle_state(ToggleState::Indeterminate)
                    .selected(true),
            )
    }
}

fn open(cx: &mut TestAppContext) -> (Clicks, Seen, Vec<FocusHandle>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let clicks = Clicks::default();
    let seen = Seen::default();
    let focus: Vec<FocusHandle> =
        cx.update(|cx| (0..5).map(|_| cx.focus_handle().tab_stop(true)).collect());
    let (bench_clicks, bench_seen, bench_focus) = (clicks.clone(), seen.clone(), focus.clone());
    let (_, cx) = cx.add_window_view(move |_, _| Bench {
        focus: bench_focus,
        clicks: bench_clicks,
        seen: bench_seen,
    });
    cx.run_until_parked();
    (clicks, seen, focus, cx)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn key(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"));
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn focused(cx: &mut VisualTestContext, focus: &[FocusHandle]) -> Option<usize> {
    cx.update(|window, _| focus.iter().position(|f| f.is_focused(window)))
}

fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_press_runs_on_click_and_on_enter_or_space(cx: &mut TestAppContext) {
    let (clicks, _, focus, cx) = open(cx);
    click(cx, "first");
    assert_eq!(*clicks.borrow(), ["first"]);
    cx.update(|window, cx| window.focus(&focus[2], cx));
    cx.run_until_parked();
    key(cx, "enter");
    key(cx, "space");
    assert_eq!(*clicks.borrow(), ["first", "last", "last"]);
}

#[gpui::test]
fn disabled_ignores_the_pointer_and_the_keyboard_and_tab_skips_it(cx: &mut TestAppContext) {
    let (clicks, seen, focus, cx) = open(cx);
    click(cx, "locked");
    assert!(
        clicks.borrow().is_empty(),
        "a disabled plate ignores clicks"
    );
    assert_eq!(focused(cx, &focus), None, "and doesn't take focus");
    cx.update(|window, cx| window.focus(&focus[0], cx));
    cx.run_until_parked();
    tab(cx);
    assert_eq!(
        focused(cx, &focus),
        Some(2),
        "Tab steps over the disabled plate"
    );
    let looks = seen
        .borrow()
        .iter()
        .rev()
        .find(|(name, _)| *name == "locked")
        .map(|(_, looks)| *looks);
    let looks = looks.unwrap_or_else(|| panic!("locked rendered"));
    assert!(looks.hover.is_none() && looks.pressed.is_none() && looks.focus.is_none());
}

#[gpui::test]
fn busy_keeps_focus_and_ignores_presses(cx: &mut TestAppContext) {
    let (clicks, _, focus, cx) = open(cx);
    click(cx, "busy");
    cx.update(|window, cx| window.focus(&focus[3], cx));
    cx.run_until_parked();
    key(cx, "enter");
    assert!(clicks.borrow().is_empty(), "presses are ignored while busy");
    cx.update(|window, cx| window.focus(&focus[2], cx));
    cx.run_until_parked();
    tab(cx);
    assert_eq!(
        focused(cx, &focus),
        Some(3),
        "a busy control is still a Tab stop"
    );
}

#[gpui::test]
fn screen_readers_hear_selected_and_toggled(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx.update(|window, _| window.debug_a11y_tree_json());
    let json = json.unwrap_or_else(|| panic!("an accessibility tree"));
    let tree: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("valid JSON: {e}"));
    let node = |label: &str| {
        tree["nodes"]
            .as_object()
            .and_then(|nodes| nodes.values().find(|n| n["aria"]["label"] == label))
            .map(|n| n["aria"].clone())
            .unwrap_or_else(|| panic!("{label} in {json}"))
    };
    let mixed = node("mixed");
    assert_eq!(mixed["toggled"], "Mixed");
    assert_eq!(mixed["selected"], true);
    assert_eq!(mixed["role"], "Button");
    let first = node("first");
    assert!(
        first.get("toggled").is_none(),
        "not a toggle: no toggled state"
    );
    assert!(first.get("selected").is_none());
    // A disabled plate is still listed (screen readers hear it as unavailable).
    node("locked");
}

#[gpui::test]
fn each_render_reads_the_theme_it_draws_with(cx: &mut TestAppContext) {
    let (_, seen, _, cx) = open(cx);
    let rest = |seen: &Seen, name: &str| {
        seen.borrow()
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .map(|(_, looks)| looks.rest)
            .unwrap_or_else(|| panic!("{name} rendered"))
    };
    let matsuri = cx.update(|_, cx| cx.theme().colors.bg_raised);
    assert_eq!(rest(&seen, "first").fill, Some(matsuri));
    let sumi = Preferences {
        identity: Some(Identity::Sumi),
        mode: Mode::Dark,
        ..Preferences::default()
    };
    cx.update(|_, cx| theme::set_preferences(sumi, cx));
    cx.run_until_parked();
    let now = cx.update(|_, cx| cx.theme().colors.bg_raised);
    assert_ne!(now, matsuri, "the theme changed");
    assert_eq!(
        rest(&seen, "first").fill,
        Some(now),
        "the same builder code draws the new theme"
    );
}

#[gpui::test]
fn hover_and_keyboard_focus_never_show_together(cx: &mut TestAppContext) {
    // The press core relies on this (see `press`): GPUI applies hover after focus-visible,
    // which is only safe because a key press turns hover off and a mouse move turns
    // focus-visible off. If GPUI changes that, this fails.
    let (_, _, focus, cx) = open(cx);
    let at = cx
        .debug_bounds("first")
        .unwrap_or_else(|| panic!("drawn"))
        .center();
    let keyboard =
        |cx: &mut VisualTestContext| cx.update(|window, _| window.last_input_was_keyboard());
    cx.update(|window, cx| window.focus(&focus[0], cx));
    key(cx, "a");
    assert!(keyboard(cx), "a key press shows the ring");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    assert!(!keyboard(cx), "a mouse move hides it");
    key(cx, "a");
    assert!(keyboard(cx));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(!keyboard(cx), "a press hides it too");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}
