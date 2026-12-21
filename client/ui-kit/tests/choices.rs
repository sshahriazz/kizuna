//! K13's choices in a headless window (docs/04 §9.2, §10.3, §11.2): checkboxes and switches
//! toggle on a click and on Space, a mixed checkbox turns on, a disabled one ignores both and
//! Tab skips it; a radio group, a segmented control and tabs are one Tab stop each, the arrows
//! move and choose (wrapping, Home and End, a letter in a radio group), reaching an unavailable
//! option without choosing it; keyboard focus rings the box and the track, a click doesn't
//! unless rings are always shown; and what a screen reader hears from each. Their motion is `choices_motion.rs`.

mod choices_support;

use choices_support::{Opened, click, edge, find, focus, key, on, open, snapshot, tab_key};
use gpui::TestAppContext;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::traits::ToggleState;

#[gpui::test]
fn a_checkbox_toggles_on_a_click_anywhere_on_its_row_and_on_space(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "notify");
    assert_eq!(t.values.notify.get(), ToggleState::On, "the label's row");
    click(t.cx, "notify-box");
    assert_eq!(t.values.notify.get(), ToggleState::Off, "the box");
    focus(t.cx, &t.focus[0]);
    key(t.cx, "space");
    assert_eq!(t.values.notify.get(), ToggleState::On, "Space");
    key(t.cx, "space");
    assert_eq!(t.values.notify.get(), ToggleState::Off);
}

#[gpui::test]
fn a_mixed_checkbox_turns_on_then_off(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "all");
    assert_eq!(t.values.all.get(), ToggleState::On, "mixed turns on");
    click(t.cx, "all");
    assert_eq!(t.values.all.get(), ToggleState::Off);
}

#[gpui::test]
fn a_disabled_checkbox_ignores_presses_and_tab_skips_it(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "off");
    click(t.cx, "off-box");
    assert_eq!(t.values.off.get(), ToggleState::Off);
    focus(t.cx, &t.focus[1]);
    tab_key(t.cx);
    let on_wifi = t.cx.update(|window, _| t.focus[2].is_focused(window));
    assert!(on_wifi, "over the disabled checkbox, onto the switch");
}

#[gpui::test]
fn a_switch_flips_on_a_click_and_on_space(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "wifi");
    assert!(t.values.wifi.get());
    click(t.cx, "wifi-track");
    assert!(!t.values.wifi.get());
    focus(t.cx, &t.focus[2]);
    key(t.cx, "space");
    assert!(t.values.wifi.get(), "Space");
}

/// Tab from the switch, into the radio group.
fn into_radios(t: &mut Opened<'_>) {
    focus(t.cx, &t.focus[2].clone());
    tab_key(t.cx);
}

#[gpui::test]
fn a_radio_group_is_one_tab_stop_and_the_arrows_move_and_choose(cx: &mut TestAppContext) {
    let mut t = open(cx);
    into_radios(&mut t);
    assert_eq!(
        on(t.cx).as_deref(),
        Some("All messages"),
        "Tab lands on the chosen one"
    );
    key(t.cx, "down");
    assert_eq!(on(t.cx).as_deref(), Some("Mentions only"));
    assert_eq!(
        t.values.tone.get(),
        Some(1),
        "the arrows choose as they move"
    );
    key(t.cx, "right");
    assert_eq!(
        on(t.cx).as_deref(),
        Some("Muted"),
        "either arrow; an unavailable one is reached"
    );
    assert_eq!(t.values.tone.get(), Some(1), "but not chosen");
    key(t.cx, "space");
    assert_eq!(t.values.tone.get(), Some(1), "nor by Space");
    key(t.cx, "down");
    assert_eq!(t.values.tone.get(), Some(3));
    key(t.cx, "down");
    assert_eq!(on(t.cx).as_deref(), Some("All messages"), "wrapping");
    assert_eq!(t.values.tone.get(), Some(0));
    key(t.cx, "up");
    assert_eq!(on(t.cx).as_deref(), Some("Nothing"), "and back");
    key(t.cx, "home");
    assert_eq!(t.values.tone.get(), Some(0));
    key(t.cx, "end");
    assert_eq!(t.values.tone.get(), Some(3));
    // A typed letter carries its character (`simulate_keystrokes` sets it; `key` doesn't).
    t.cx.simulate_keystrokes("m");
    t.cx.run_until_parked();
    assert_eq!(
        on(t.cx).as_deref(),
        Some("Mentions only"),
        "a letter finds an option"
    );
    assert_eq!(t.values.tone.get(), Some(1));
    tab_key(t.cx);
    assert_eq!(on(t.cx).as_deref(), Some("Light"), "Tab leaves at once");
}

#[gpui::test]
fn a_segmented_control_and_tabs_move_and_choose_on_left_and_right(cx: &mut TestAppContext) {
    let mut t = open(cx);
    into_radios(&mut t);
    tab_key(t.cx);
    assert_eq!(on(t.cx).as_deref(), Some("Light"));
    key(t.cx, "right");
    assert_eq!(t.values.mode.get(), Some(1));
    key(t.cx, "down");
    assert_eq!(t.values.mode.get(), Some(1), "only left and right move it");
    key(t.cx, "left");
    key(t.cx, "left");
    assert_eq!(on(t.cx).as_deref(), Some("System"), "wrapping");
    assert_eq!(t.values.mode.get(), Some(2));
    tab_key(t.cx);
    assert_eq!(
        on(t.cx).as_deref(),
        Some("Messages"),
        "Tab lands on the selected tab"
    );
    key(t.cx, "right");
    assert_eq!(
        on(t.cx).as_deref(),
        Some("Pinned 3"),
        "a count is heard with its tab"
    );
    assert_eq!(t.values.section.get(), 1);
    key(t.cx, "right");
    assert_eq!(
        on(t.cx).as_deref(),
        Some("Files"),
        "an unavailable tab is reached"
    );
    assert_eq!(t.values.section.get(), 1, "but not selected");
    key(t.cx, "end");
    assert_eq!(t.values.section.get(), 3);
    key(t.cx, "home");
    assert_eq!(t.values.section.get(), 0);
    tab_key(t.cx);
    let after = t.cx.update(|window, _| t.focus[3].is_focused(window));
    assert!(after, "Tab leaves the tabs at once");
}

#[gpui::test]
fn keyboard_focus_rings_the_box_and_the_track_and_a_click_does_not(cx: &mut TestAppContext) {
    let t = open(cx);
    let (ring, control, accent) = t.cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.focus_ring, c.border_control, c.accent_solid_hover)
    });
    assert_eq!(
        edge(t.cx, "notify-box"),
        Some(control),
        "at rest: border-control"
    );
    focus(t.cx, &t.focus[0]);
    key(t.cx, "a");
    assert_eq!(
        edge(t.cx, "notify-box"),
        Some(ring),
        "keyboard focus: the box's edge rings"
    );
    click(t.cx, "notify");
    assert_eq!(
        edge(t.cx, "notify-box"),
        Some(accent),
        "a click shows no ring (the box is checked now, under the pointer)"
    );
    focus(t.cx, &t.focus[2]);
    key(t.cx, "a");
    assert_eq!(
        edge(t.cx, "wifi-track"),
        Some(ring),
        "the switch rings its track"
    );
}

#[gpui::test]
fn with_rings_always_shown_a_click_rings_the_track_too(cx: &mut TestAppContext) {
    let t = open(cx);
    let ring = t.cx.update(|_, cx| cx.theme().colors.focus_ring);
    t.cx.update(|_, cx| kizuna_ui_kit::a11y::set_focus_rings(true, cx));
    assert_ne!(edge(t.cx, "wifi-track"), Some(ring), "not focused: no ring");
    click(t.cx, "wifi");
    assert_eq!(
        edge(t.cx, "wifi-track"),
        Some(ring),
        "a click rings the track, the pointer still on it"
    );
    t.cx.update(|_, cx| kizuna_ui_kit::a11y::set_focus_rings(false, cx));
    assert_ne!(
        edge(t.cx, "wifi-track"),
        Some(ring),
        "off: the pointer's focus shows none"
    );
}

#[gpui::test]
fn screen_readers_hear_each_by_role_name_and_state(cx: &mut TestAppContext) {
    let t = open(cx);
    let tree = snapshot(t.cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let node = |role: &str, label: &str| {
        find(&tree, role, label).unwrap_or_else(|| panic!("{role} \"{label}\" is in the tree"))
    };
    let has =
        |role: &str, label: &str, state: &str| node(role, label).states.iter().any(|s| s == state);
    assert!(has("CheckBox", "Notify me", "toggled false"));
    assert!(has("CheckBox", "Select all", "toggled mixed"));
    assert!(node("CheckBox", "Notify me").focusable);
    assert!(
        !node("CheckBox", "Locked").focusable,
        "disabled: listed, not a Tab stop"
    );
    assert!(has("Switch", "Sounds", "toggled false"));
    let radios: Vec<(&str, &[String])> = node("RadioGroup", "Notify me about")
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "RadioButton")
        .filter_map(|(_, n)| Some((n.label.as_deref()?, n.states.as_slice())))
        .collect();
    let labels: Vec<&str> = radios.iter().map(|(l, _)| *l).collect();
    assert_eq!(
        labels,
        ["All messages", "Mentions only", "Muted", "Nothing"]
    );
    assert!(radios[0].1.contains(&"toggled true".to_owned()));
    assert!(radios[0].1.contains(&"1 of 4".to_owned()));
    assert!(
        has("RadioButton", "Light", "toggled true"),
        "a segmented control is a radio group"
    );
    assert!(node("RadioGroup", "Mode").walk().len() > 3);
    assert!(has("Tab", "Messages", "selected"));
    assert!(has("Tab", "Pinned 3", "2 of 4"));
    assert!(node("TabList", "Channel sections").walk().len() > 4);
}
