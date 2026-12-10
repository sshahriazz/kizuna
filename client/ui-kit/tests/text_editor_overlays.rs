//! The editor's selection toolbar and link dialog in a headless GPUI window (K8b; v1's tests,
//! ported and extended): the toolbar over a selection, by keyboard (Alt-F10, roving, Esc) and
//! pointer, making way for an input method's composition; the link dialog adding, editing and
//! removing links and giving focus back to the editor at its selection; reduce motion; the
//! frame the overlays are drawn in changing no layout.

mod editor_support;

use editor_support::menus::{frame, key, on, open_reduced, select, settle};
use editor_support::{debug, focused, open, open_page, plain, rich};
use gpui::{
    AppContext as _, EntityInputHandler as _, IntoElement, Modifiers, ParentElement as _,
    Styled as _, TestAppContext, VisualTestContext, div, point, px,
};
use kizuna_ui_kit::{ActiveTheme as _, TextEditor};

fn toolbar_shown(view: &gpui::Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, cx| v.toolbar_shown(cx))
}

fn link_open(view: &gpui::Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.link_open())
}

fn link_at_selection(
    view: &gpui::Entity<TextEditor>,
    cx: &mut VisualTestContext,
) -> Option<(std::ops::Range<usize>, String)> {
    view.read_with(cx, |v, _| v.editor().link_at_selection())
}

fn caret_to(view: &gpui::Entity<TextEditor>, cx: &mut VisualTestContext, at: usize) {
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.move_to(at, false))));
    cx.run_until_parked();
}

#[gpui::test]
fn the_toolbar_shows_over_a_selection_in_the_rich_editor_only(cx: &mut TestAppContext) {
    // The composer inside a page, with room above it.
    let (page, view, cx) = open_page(cx, 600.0);
    cx.simulate_input("make it bold");
    assert!(!toolbar_shown(&view, cx), "no selection, no toolbar");
    select(&view, cx, 8, 12);
    assert!(toolbar_shown(&view, cx));
    assert!(cx.debug_bounds("selection-toolbar").is_some(), "drawn");
    assert!(focused(&view, cx), "it never takes focus as it appears");
    let bar = cx.debug_bounds("selection-toolbar").expect("drawn");
    let row = view
        .read_with(cx, |v, _| v.caret_bounds(8))
        .expect("laid out");
    assert!(
        bar.bottom() <= row.top(),
        "above the selection: {bar:?} {row:?}"
    );
    // Scrolling the page moves it with the text.
    page.update(cx, |p, _| p.scroll.set_offset(point(px(0.0), px(-40.0))));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let moved = cx.debug_bounds("selection-toolbar").expect("drawn");
    let row_now = view
        .read_with(cx, |v, _| v.caret_bounds(8))
        .expect("laid out");
    assert!(row_now.top() < row.top(), "the page scrolled");
    let (gap, gap_now) = (row.top() - bar.bottom(), row_now.top() - moved.bottom());
    assert!(
        (gap - gap_now).abs() < px(0.5),
        "it keeps its place over the text: {gap:?} then {gap_now:?}"
    );
    caret_to(&view, cx, 3);
    assert!(!toolbar_shown(&view, cx), "the selection is gone");
}

#[gpui::test]
fn a_plain_field_has_no_toolbar(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, |cx| TextEditor::multi_line("Notes", cx));
    cx.simulate_input("plain text");
    select(&field, cx, 0, 5);
    assert!(!toolbar_shown(&field, cx));
    cx.simulate_keystrokes("alt-f10");
    assert!(focused(&field, cx), "Alt-F10 has nothing to reach");
}

#[gpui::test]
fn the_toolbar_is_reachable_by_keyboard_and_gives_focus_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("make it bold");
    select(&view, cx, 8, 12);
    cx.simulate_keystrokes("alt-f10");
    assert!(!focused(&view, cx), "focus is on the toolbar");
    assert_eq!(on(cx), "Button \"Bold\"");
    key(cx, "enter");
    cx.simulate_keystrokes("right");
    assert_eq!(on(cx), "Button \"Italic\"");
    key(cx, "space");
    assert_eq!(debug(&view, cx), "make it _**bold**_\n");
    // Home and End jump; the arrows wrap no further than the ends.
    cx.simulate_keystrokes("end");
    assert_eq!(on(cx), "Button \"Link\"");
    cx.simulate_keystrokes("home");
    assert_eq!(on(cx), "Button \"Bold\"");
    // The first Esc hides the focused tool's tooltip (K16, WCAG 1.4.13); the next goes back.
    cx.simulate_keystrokes("escape");
    assert!(!focused(&view, cx), "the tooltip went, focus stayed");
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx));
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 8..12, "the selection is as it was");
    // As v1 built it, the tool last reached is the toolbar's one Tab stop: the window's next
    // stop after the editor (the toolbar is drawn last) is Bold, never every tool.
    let next = cx.update(|window, cx| {
        window.focus_next(cx);
        kizuna_ui_kit::focus::focused_name(window, cx).map(|n| n.to_string())
    });
    assert_eq!(next.as_deref(), Some("option:Bold"));
    let after = cx.update(|window, cx| {
        window.focus_next(cx);
        kizuna_ui_kit::focus::focused_name(window, cx).map(|n| n.to_string())
    });
    assert_ne!(
        after.as_deref(),
        Some("option:Italic"),
        "one stop for the whole toolbar"
    );
    editor_support::focus(&view, cx);
    assert!(focused(&view, cx));
    // With no selection Alt-F10 has nothing to reach.
    caret_to(&view, cx, 2);
    cx.simulate_keystrokes("alt-f10");
    assert!(focused(&view, cx));
}

#[gpui::test]
fn a_tool_pressed_with_the_pointer_runs_on_the_selection(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("make it bold");
    select(&view, cx, 8, 12);
    let bold = cx
        .debug_bounds("tool:Bold")
        .expect("the Bold tool is drawn");
    cx.simulate_click(bold.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(debug(&view, cx), "make it **bold**\n");
    assert!(focused(&view, cx), "focus is back in the editor");
    assert!(
        toolbar_shown(&view, cx),
        "the selection stays, so the toolbar does"
    );
    // Its state follows the selection: bold is on.
    let tree = editor_support::menus::snapshot(cx);
    let bold = tree
        .root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.role == "Button" && n.label.as_deref() == Some("Bold"))
        .map(kizuna_ui_kit::a11y::Node::describe);
    assert!(
        bold.as_deref().is_some_and(|b| b.contains("toggled true")),
        "{bold:?}"
    );
}

#[gpui::test]
fn composing_text_hides_the_toolbar_and_loses_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("abc");
    select(&view, cx, 0, 3);
    assert!(toolbar_shown(&view, cx));
    // An input method starts composing over the selection.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "に", None, window, cx);
        });
    });
    cx.run_until_parked();
    assert!(
        !toolbar_shown(&view, cx),
        "it makes way for the composition"
    );
    assert!(focused(&view, cx), "focus stays with the input method");
    let marked = cx.update(|window, cx| view.update(cx, |v, cx| v.marked_text_range(window, cx)));
    assert!(marked.is_some(), "still composing");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "日本", window, cx)
        });
    });
    cx.run_until_parked();
    assert!(plain(&view, cx).contains("日本"), "the composition landed");
    assert!(focused(&view, cx));
    // Typing over a selection with the toolbar up reaches the editor.
    cx.simulate_keystrokes("secondary-a");
    assert!(toolbar_shown(&view, cx));
    cx.simulate_input("x");
    assert_eq!(plain(&view, cx), "x");
    assert!(!toolbar_shown(&view, cx));
}

#[gpui::test]
fn the_link_dialog_adds_edits_and_removes_links(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("see docs");
    select(&view, cx, 4, 8);
    cx.simulate_keystrokes("secondary-shift-u");
    assert!(link_open(&view, cx));
    assert!(!focused(&view, cx), "focus is in the address field");
    cx.simulate_input("kizuna.app");
    cx.simulate_keystrokes("enter");
    assert!(!link_open(&view, cx));
    assert!(focused(&view, cx), "focus is back in the editor");
    caret_to(&view, cx, 6);
    assert_eq!(
        link_at_selection(&view, cx),
        Some((4..8, "https://kizuna.app".to_owned()))
    );
    // Editing shows the address, selected; Esc changes nothing.
    cx.simulate_keystrokes("secondary-shift-u");
    let shown = view.read_with(cx, |v, cx| {
        v.link_field()
            .map(|f| f.read(cx).editor().read(cx).editor().plain_text())
    });
    assert_eq!(shown.as_deref(), Some("https://kizuna.app"));
    cx.simulate_keystrokes("escape");
    assert!(!link_open(&view, cx));
    assert!(focused(&view, cx));
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 4..8, "back on the link's text");
    assert_eq!(
        link_at_selection(&view, cx).map(|(_, u)| u),
        Some("https://kizuna.app".to_owned())
    );
    // What can't be a link is refused, with the reason; typing clears it.
    cx.simulate_keystrokes("secondary-shift-u");
    cx.simulate_input("not a link");
    cx.simulate_keystrokes("enter");
    assert!(link_open(&view, cx), "refused");
    let error = view.read_with(cx, |v, cx| {
        v.link_field()
            .and_then(|f| f.read(cx).editor().read(cx).error().cloned())
    });
    assert!(error.is_some(), "the error line says why");
    // An empty address removes the link. ⌘A and Backspace are the address field's: the
    // editor behind it, with "docs" selected, never hears them.
    cx.simulate_keystrokes("secondary-a backspace");
    assert_eq!(plain(&view, cx), "see docs", "the editor kept its text");
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 4..8, "and its selection");
    cx.simulate_keystrokes("enter");
    assert!(!link_open(&view, cx));
    assert!(focused(&view, cx));
    assert_eq!(plain(&view, cx), "see docs");
    caret_to(&view, cx, 6);
    assert_eq!(link_at_selection(&view, cx), None);
}

#[gpui::test]
fn remove_link_removes_it_and_is_disabled_where_there_is_none(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("see docs");
    select(&view, cx, 4, 8);
    cx.simulate_keystrokes("secondary-shift-u");
    let tree = editor_support::menus::tree(cx);
    let remove = editor_support::menus::read(&tree)
        .into_iter()
        .find(|aria| aria["label"] == "Remove link")
        .cloned()
        .expect("Remove link is drawn");
    assert_eq!(remove["description"], "There is no link here.");
    cx.simulate_keystrokes("escape");
    // With a link, Remove link removes it.
    cx.simulate_keystrokes("secondary-shift-u");
    cx.simulate_input("kizuna.app");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-shift-u");
    let button = cx
        .debug_bounds("link-remove")
        .expect("Remove link is drawn");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(!link_open(&view, cx));
    assert!(focused(&view, cx));
    caret_to(&view, cx, 6);
    assert_eq!(link_at_selection(&view, cx), None);
}

#[gpui::test]
fn the_link_tool_opens_the_dialog_and_it_gives_focus_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("see docs");
    select(&view, cx, 4, 8);
    cx.simulate_keystrokes("alt-f10 end");
    assert_eq!(on(cx), "Button \"Link\"");
    key(cx, "enter");
    assert!(link_open(&view, cx));
    assert!(!toolbar_shown(&view, cx), "the toolbar makes way");
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx), "back in the editor, not the toolbar");
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 4..8);
}

#[gpui::test]
fn the_list_and_the_toolbar_fade_out_where_they_are(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, false, rich);
    cx.simulate_input("abc");
    select(&view, cx, 0, 3);
    settle(cx);
    caret_to(&view, cx, 3);
    frame(cx, 16);
    assert!(
        cx.debug_bounds("selection-toolbar").is_some(),
        "it fades out where it is"
    );
    settle(cx);
    assert!(
        cx.debug_bounds("selection-toolbar").is_none(),
        "then it is gone"
    );
    cx.simulate_input(" /");
    settle(cx);
    cx.simulate_keystrokes("escape");
    frame(cx, 16);
    assert!(
        cx.debug_bounds("listbox-popup").is_some(),
        "the list fades out"
    );
    settle(cx);
    assert!(cx.debug_bounds("listbox-popup").is_none());
}

#[gpui::test]
fn under_reduce_motion_the_list_and_the_toolbar_go_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, rich);
    cx.simulate_input("abc");
    select(&view, cx, 0, 3);
    settle(cx);
    assert!(cx.debug_bounds("selection-toolbar").is_some());
    caret_to(&view, cx, 3);
    frame(cx, 16);
    assert!(
        cx.debug_bounds("selection-toolbar").is_none(),
        "under reduce motion it goes at once"
    );
    cx.simulate_input(" /");
    settle(cx);
    assert!(cx.debug_bounds("listbox-popup").is_some());
    cx.simulate_keystrokes("escape");
    frame(cx, 16);
    assert!(cx.debug_bounds("listbox-popup").is_none());
}

/// The editor beside a 100-wide box in a 600 × 200 flex row (or column).
struct Beside {
    editor: gpui::Entity<TextEditor>,
    column: bool,
}

impl gpui::Render for Beside {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let parent = if self.column {
            div().flex().flex_col()
        } else {
            div().flex().flex_row()
        };
        parent
            .w(px(600.0))
            .h(px(200.0))
            .child(div().flex_none().w(px(100.0)).h(px(20.0)))
            .child(self.editor.clone())
    }
}

fn beside(
    cx: &mut TestAppContext,
    column: bool,
    make: fn(&mut gpui::Context<TextEditor>) -> TextEditor,
) -> (gpui::Bounds<gpui::Pixels>, gpui::Bounds<gpui::Pixels>) {
    cx.update(|cx| kizuna_ui_kit::init(kizuna_ui_kit::theme::Preferences::default(), cx));
    let (_, cx) = cx.add_window_view(|_, cx| Beside {
        editor: cx.new(make),
        column,
    });
    cx.run_until_parked();
    let field = cx
        .debug_bounds("field:Message")
        .or_else(|| cx.debug_bounds("field:Name"))
        .expect("the field is drawn");
    let frame = cx.debug_bounds("text-editor-frame").expect("its frame");
    (field, frame)
}

#[gpui::test]
fn the_frame_around_the_field_changes_no_layout(cx: &mut TestAppContext) {
    // In a row the field takes the width left and is stretched to the row's height, as a flex
    // item of its own would be; its frame is exactly its box.
    let (field, frame) = beside(cx, false, rich);
    assert_eq!(field, frame);
    assert_eq!(field.size.width, px(500.0));
    assert_eq!(field.size.height, px(200.0), "stretched by the row");
    assert_eq!(field.left(), px(100.0));
}

#[gpui::test]
fn in_a_column_the_field_keeps_its_own_height(cx: &mut TestAppContext) {
    let (field, frame) = beside(cx, true, rich);
    assert_eq!(field, frame);
    assert_eq!(field.size.width, px(600.0));
    assert!(
        field.size.height < px(200.0),
        "its content's height: {field:?}"
    );
    assert_eq!(field.top(), px(20.0));
}

#[gpui::test]
fn a_single_line_field_keeps_the_control_height_in_a_row(cx: &mut TestAppContext) {
    let (field, frame) = beside(cx, false, |cx| TextEditor::single_line("Name", cx));
    assert_eq!(field, frame);
    let control = cx.update(|cx| cx.theme().size.control);
    assert_eq!(field.size.height, control, "a set height isn't stretched");
}
