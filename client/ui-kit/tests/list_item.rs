//! K17's rows in a headless window (docs/04 §9.4–9.7, §11.3): what screen readers hear
//! (unread, private, muted, exact mention counts; the marks on their own as images), selected
//! and current kept apart, presses by click, Enter and Space, disabled rows, the sidebar tree's
//! arrows and its section header (focus stays on the header when its section collapses), and
//! row actions. `list_item_updates` has the jump pill and what each change re-renders.

mod list_item_support;

use gpui::TestAppContext;
use list_item_support::sidebar::open_sidebar_preview;
use list_item_support::tree::{active_descendant, find, labels, node, snapshot};
use list_item_support::{
    CHANNELS, IMAGES, MENTION, MENTION_TEXT, activate, away, click, clicks, fill, focused, hover,
    open, press, row_fills, same,
};

// What screen readers hear.

#[gpui::test]
fn rows_are_heard_with_their_marks_and_exact_mention_counts(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    node(&tree, "Tree", "Sidebar");
    let inbox = node(&tree, "TreeItem", "Inbox, 3");
    assert!(inbox.states.contains(&"level 1".to_owned()), "{inbox:?}");
    let header = node(&tree, "TreeItem", "Product");
    assert!(header.states.contains(&"level 1".to_owned()));
    for name in [
        "general",
        "design, unread",
        "launch-plan, private, 2 mentions",
        "random, muted",
        "announcements, 120 mentions",
        "archived",
    ] {
        let row = node(&tree, "TreeItem", name);
        assert!(
            row.states.contains(&"level 2".to_owned()),
            "{name}: {row:?}"
        );
    }
    assert_eq!(CHANNELS.len(), 6, "every channel is checked above");
    // The badge shows "99+"; the name keeps the exact count.
    assert!(find(&tree, "TreeItem", "announcements, 99+ mentions").is_none());
    // Line rows say their detail; a tall row its line, unread, then its time.
    node(&tree, "Button", "Ada Lovelace, ada");
    node(&tree, "Button", "Grace Hopper, away");
    let tall = format!("{MENTION}, {MENTION_TEXT}, unread, 09:41");
    node(&tree, "Button", &tall);
    node(&tree, "ListBox", "Jump to");
}

#[gpui::test]
fn marks_in_a_row_are_heard_in_its_name_and_marks_on_their_own_are_images(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tree = snapshot(cx);
    let images = labels(&tree, "Image");
    for name in IMAGES {
        assert!(images.contains(&name.to_owned()), "{name} in {images:?}");
    }
    // The rows' own dots, badges, bell and lock add nothing to the tree: their rows say them.
    assert_eq!(images.len(), IMAGES.len(), "{images:?}");
    for (_, n) in tree.root.walk() {
        let label = n.label.as_deref().unwrap_or_default();
        assert!(
            !["2", "99+", "3"].contains(&label),
            "a badge's number is never a node of its own: {n:?}"
        );
    }
}

// Selected and current.

#[gpui::test]
fn selected_and_current_are_heard_and_drawn_apart(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (selected, hover_fill) = row_fills(cx);
    assert!(!same(selected, hover_fill), "the palette keeps them apart");

    // The open channel is selected in the tree, and drawn so.
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "general")
            .states
            .contains(&"selected".to_owned())
    );
    assert!(
        !node(&tree, "TreeItem", "design, unread")
            .states
            .contains(&"selected".to_owned())
    );
    assert!(fill(cx, "general").is_some_and(|f| same(f, selected)));
    assert_eq!(
        fill(cx, "design"),
        None,
        "an unselected nav row has no plate"
    );

    // In the list box focus stays on the field: the chosen option is selected, the keyboard's
    // row is current (the active descendant) and only looks hovered.
    assert_eq!(press(cx, "tab"), "option:general");
    assert_eq!(press(cx, "tab"), "field:Jump to");
    assert_eq!(active_descendant(cx).as_deref(), Some("design"));
    let tree = snapshot(cx);
    assert!(
        node(&tree, "ListBoxOption", "general")
            .states
            .contains(&"selected".to_owned())
    );
    assert!(
        !node(&tree, "ListBoxOption", "design")
            .states
            .contains(&"selected".to_owned())
    );
    assert!(
        fill(cx, "option-0").is_some_and(|f| same(f, selected)),
        "chosen"
    );
    assert!(
        fill(cx, "option-1").is_some_and(|f| same(f, hover_fill)),
        "current"
    );
    assert_eq!(fill(cx, "option-2"), None);

    // ↓ moves the current row, not focus and not the choice.
    assert_eq!(press(cx, "down"), "field:Jump to");
    assert_eq!(active_descendant(cx).as_deref(), Some("launch-plan"));
    assert!(fill(cx, "option-2").is_some_and(|f| same(f, hover_fill)));
    assert_eq!(fill(cx, "option-1"), None);
    assert!(fill(cx, "option-0").is_some_and(|f| same(f, selected)));

    // Elsewhere, nothing is followed.
    assert_eq!(press(cx, "tab"), "member:ada");
    assert_eq!(active_descendant(cx), None);

    // A click chooses: selected wins over current.
    click(cx, "option-2");
    away(cx);
    assert_eq!(clicks(&view, cx), ["launch-plan"]);
    assert!(fill(cx, "option-2").is_some_and(|f| same(f, selected)));
    assert_eq!(fill(cx, "option-0"), None);
    let tree = snapshot(cx);
    assert!(
        node(&tree, "ListBoxOption", "launch-plan")
            .states
            .contains(&"selected".to_owned())
    );
}

// Presses.

#[gpui::test]
fn a_row_presses_on_click_enter_and_space(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    click(cx, "ada");
    assert_eq!(focused(cx), "member:ada", "a click focuses the row");
    activate(cx, "enter");
    activate(cx, "space");
    assert_eq!(clicks(&view, cx), ["ada", "ada", "ada"]);

    // A channel opens on a click, or on Enter from the arrows.
    click(cx, "design");
    assert_eq!(view.read_with(cx, |b, _| b.open), 1);
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "design, unread")
            .states
            .contains(&"selected".to_owned())
    );
    assert_eq!(press(cx, "down"), "option:launch-plan");
    activate(cx, "enter");
    assert_eq!(view.read_with(cx, |b, _| b.open), 2);
    activate(cx, "space");
    assert_eq!(
        clicks(&view, cx),
        ["ada", "ada", "ada", "design", "launch-plan", "launch-plan"]
    );
}

#[gpui::test]
fn a_disabled_row_ignores_presses_and_tab_skips_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    click(cx, "grace");
    assert!(
        clicks(&view, cx).is_empty(),
        "a disabled row ignores the pointer"
    );
    assert_ne!(focused(cx), "member:grace", "and takes no focus");
    let tree = snapshot(cx);
    let grace = node(&tree, "Button", "Grace Hopper, away");
    assert!(!grace.focusable && !grace.clickable, "{grace:?}");

    // Tab steps over it.
    assert_eq!(press(cx, "tab"), "option:general");
    assert_eq!(press(cx, "tab"), "field:Jump to");
    assert_eq!(press(cx, "tab"), "member:ada");
    assert_eq!(press(cx, "tab"), "member:mention");
    assert_eq!(press(cx, "shift-tab"), "member:ada");
}

#[gpui::test]
fn a_disabled_tree_item_is_reached_by_the_arrows_and_read_but_never_pressed(
    cx: &mut TestAppContext,
) {
    let (view, cx) = open(cx);
    let tree = snapshot(cx);
    let archived = node(&tree, "TreeItem", "archived");
    assert!(archived.focusable && !archived.clickable, "{archived:?}");

    assert_eq!(press(cx, "tab"), "option:general");
    assert_eq!(
        press(cx, "end"),
        "option:archived",
        "reachable, so it can be read"
    );
    activate(cx, "enter");
    activate(cx, "space");
    click(cx, "archived");
    assert!(clicks(&view, cx).is_empty(), "never pressed");
    assert_eq!(view.read_with(cx, |b, _| b.open), 0);
}

// The sidebar tree.

#[gpui::test]
fn the_tree_is_one_tab_stop_with_the_arrows_inside(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    // Its Tab stop is the open channel.
    assert_eq!(press(cx, "tab"), "option:general");
    assert_eq!(press(cx, "down"), "option:design");
    assert_eq!(press(cx, "down"), "option:launch-plan");
    assert_eq!(press(cx, "up"), "option:design");
    assert_eq!(press(cx, "home"), "option:Inbox");
    assert_eq!(press(cx, "up"), "option:Inbox", "the tree doesn't wrap");
    assert_eq!(press(cx, "down"), "option:Product", "the header is an item");
    assert_eq!(press(cx, "end"), "option:archived");
    assert_eq!(press(cx, "down"), "option:archived");
    assert_eq!(press(cx, "r"), "option:random", "type-ahead");

    // Tab leaves the tree; Shift-Tab comes back to the same item; then the rest in order.
    assert_eq!(press(cx, "tab"), "field:Jump to");
    assert_eq!(press(cx, "shift-tab"), "option:random");
    let order: Vec<String> = (0..4).map(|_| press(cx, "tab")).collect();
    assert_eq!(
        order,
        ["field:Jump to", "member:ada", "member:mention", "after"],
        "one stop for the tree; the row action is pointer-only"
    );
}

#[gpui::test]
fn a_section_header_says_expanded_and_collapses_its_channels(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "Product")
            .states
            .contains(&"expanded".to_owned())
    );

    assert_eq!(press(cx, "tab"), "option:general");
    assert_eq!(press(cx, "home"), "option:Inbox");
    assert_eq!(press(cx, "down"), "option:Product");
    activate(cx, "enter");
    assert!(view.read_with(cx, |b, _| b.collapsed));
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "Product")
            .states
            .contains(&"collapsed".to_owned())
    );
    assert!(
        find(&tree, "TreeItem", "general").is_none(),
        "its channels go"
    );
    assert_eq!(focused(cx), "option:Product", "focus stays on the header");
    assert_eq!(press(cx, "down"), "option:Product", "nothing under it now");

    activate(cx, "space");
    assert!(!view.read_with(cx, |b, _| b.collapsed));
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "Product")
            .states
            .contains(&"expanded".to_owned())
    );
    node(&tree, "TreeItem", "general");
    assert_eq!(focused(cx), "option:Product");
    assert_eq!(press(cx, "down"), "option:general");
    assert!(clicks(&view, cx).is_empty(), "the header only toggles");
}

#[gpui::test]
fn the_sidebar_preview_keeps_focus_on_its_header_when_it_collapses(cx: &mut TestAppContext) {
    let cx = open_sidebar_preview(cx);
    assert_eq!(press(cx, "tab"), "option:Inbox");
    let down: Vec<String> = (0..3).map(|_| press(cx, "down")).collect();
    assert_eq!(down, ["option:Threads", "option:Saved", "option:Product"]);
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert!(
        node(&tree, "TreeItem", "Product")
            .states
            .contains(&"collapsed".to_owned())
    );
    assert_eq!(focused(cx), "option:Product", "focus is never lost");
    assert_eq!(press(cx, "up"), "option:Saved");
    assert_eq!(press(cx, "down"), "option:Product");
    activate(cx, "space");
    assert_eq!(focused(cx), "option:Product");
    assert_eq!(press(cx, "down"), "option:general");
}

#[gpui::test]
fn the_add_button_shows_on_hover_and_never_toggles_its_header(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    hover(cx, "product");
    click(cx, "product-add");
    assert_eq!(clicks(&view, cx), ["add"]);
    assert!(
        !view.read_with(cx, |b, _| b.collapsed),
        "the header stays open"
    );
    click(cx, "product");
    assert!(
        view.read_with(cx, |b, _| b.collapsed),
        "the header itself toggles"
    );
    assert_eq!(clicks(&view, cx), ["add"]);
}

#[gpui::test]
fn a_row_action_shows_on_hover_and_never_presses_its_row(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    hover(cx, "mention");
    click(cx, "mention-read");
    assert_eq!(clicks(&view, cx), ["read"], "the action, not the row");
    click(cx, "mention");
    assert_eq!(clicks(&view, cx), ["read", "mention"]);
}
