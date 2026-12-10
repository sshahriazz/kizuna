//! K18's people, marks and labels in a headless window (docs/04 §9.5–§9.7, §8.8.5): what a
//! screen reader hears from each (an avatar with its presence, a mark on its own, your
//! account's menu button, a stack named by its group, rail tiles with what waits there, tags
//! and a status); filter chips toggle on a click and on Space, the check taking the icon's place
//! so the chip keeps its width; a removable chip removes on a press; a reaction chip toggles and
//! its name follows ("you reacted").

mod people_support;

use gpui::TestAppContext;
use kizuna_ui_kit::traits::ToggleState;
use people_support::{bounds, click, find, focus, key, open, snapshot};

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
    // Presence is heard in words, never colour alone.
    node("Image", "Mei Chen, online");
    node("Image", "Away");
    assert!(has("Button", "Your account, do not disturb", "collapsed"));
    assert!(node("Button", "Your account, do not disturb").focusable);
    // The stack is decorative: its group names it.
    let members = node("Group", "Members, 12");
    assert!(
        members.walk().iter().all(|(_, n)| n.role != "Image"),
        "a stack's faces are not heard one by one"
    );
    // Rail tiles: the workspace and what waits there, the exact count; selected when open.
    assert!(has("Button", "Acme Studio, 3 mentions", "selected"));
    node("Button", "Direct messages, 2 unread");
    node("Label", "Bot");
    node("Label", "Coming soon");
    node("Label", "Active");
    // Chips: toggle buttons by their words; a removable chip by what pressing it does.
    assert!(has("Button", "Has file", "toggled false"));
    assert!(has("Button", "🐛 Bug", "toggled true"));
    node("Button", "Remove Mei Chen");
    assert!(
        find(&tree, "Image", "Mei Chen").is_none(),
        "the chip's face is decorative"
    );
    // Reactions: the emoji's name and the exact count.
    assert!(has("Button", "party popper, 1,203", "toggled false"));
    assert!(has("Button", "eyes, 2", "toggled false"));
    node("Button", "Add reaction");
}

#[gpui::test]
fn a_filter_chip_toggles_on_a_click_and_on_space(cx: &mut TestAppContext) {
    let t = open(cx);
    let off = bounds(t.cx, "file").size.width;
    click(t.cx, "file");
    assert_eq!(t.values.file.get(), ToggleState::On);
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    let on = bounds(t.cx, "file").size.width;
    assert_eq!(
        on, off,
        "the check takes the icon's place: the chip keeps its width"
    );
    click(t.cx, "bug");
    assert_eq!(t.values.bug.get(), ToggleState::Off, "on turns off");
    focus(t.cx, &t.focus[3]);
    key(t.cx, "space");
    assert_eq!(t.values.file.get(), ToggleState::Off, "Space");
    key(t.cx, "enter");
    assert_eq!(t.values.file.get(), ToggleState::On, "Enter");
    let tree = snapshot(t.cx);
    let on = find(&tree, "Button", "Has file").map(|n| n.states.clone());
    assert!(
        on.is_some_and(|s| s.iter().any(|s| s == "toggled true")),
        "heard as pressed"
    );
}

#[gpui::test]
fn a_removable_chip_and_the_tiles_and_buttons_take_a_press(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "mei");
    assert_eq!(t.values.removed.get(), 1, "the whole chip removes her");
    focus(t.cx, &t.focus[5]);
    key(t.cx, "space");
    assert_eq!(t.values.removed.get(), 2);
    click(t.cx, "workspace");
    assert_eq!(t.values.workspace.get(), 1);
    focus(t.cx, &t.focus[0]);
    key(t.cx, "enter");
    assert_eq!(t.values.account.get(), 1, "your account's button");
}

#[gpui::test]
fn a_reaction_chip_toggles_and_its_name_says_you_reacted(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "party");
    assert!(t.values.party.get(), "pressing adds you");
    let tree = snapshot(t.cx);
    let yours = find(&tree, "Button", "party popper, 1,204, you reacted");
    assert!(
        yours.is_some_and(|n| n.states.iter().any(|s| s == "toggled true")),
        "the count and the name follow"
    );
    focus(t.cx, &t.focus[6]);
    key(t.cx, "space");
    assert!(!t.values.party.get(), "pressing your own removes it");
    let tree = snapshot(t.cx);
    assert!(find(&tree, "Button", "party popper, 1,203").is_some());
}
