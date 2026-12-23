//! The virtual list's reading column and a row's trail (batch 2; docs/04 §5.1, §9.6; D1, G12,
//! G15), in a headless window: the plates span the pane, clearing the scrollbar on the right
//! (no 860 cap); a row's trail (a thread's replies divider under its root) is drawn under the
//! row's element, inside the row's list item (one item, revealed whole) but outside its fill.

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
    size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::layout::reading_insets;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::virtual_list::{Row, VirtualList};

const ROWS: usize = 3;
const WIDTH: f32 = 1600.0;

struct Bench {
    root: FocusHandle,
    list: Entity<VirtualList>,
}

fn row(position: usize) -> Row {
    let text = format!("Reply {position}");
    let element = div()
        .id(("element", position))
        .debug_selector(move || format!("element-{position}"))
        .h(px(40.0))
        .child(text.clone());
    let row = Row::new(text, element);
    if position == 0 {
        row.trail(
            div()
                .id("trail")
                .debug_selector(|| "trail".into())
                .h(px(24.0))
                .w_full()
                .child("12 replies"),
        )
    } else {
        row
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.root).size_full().child(
            div()
                .id("frame")
                .debug_selector(|| "frame".into())
                .size_full()
                .relative()
                .child(self.list.clone()),
        )
    }
}

fn open(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (_view, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let list = cx.new(|cx| VirtualList::new("Replies", ROWS, ROWS, |p, _, _| row(p), cx));
        Bench { root, list }
    });
    cx.simulate_resize(size(px(WIDTH), px(600.0)));
    cx.run_until_parked();
    cx
}

#[gpui::test]
fn plates_span_the_pane_in_the_reading_column(cx: &mut TestAppContext) {
    let cx = open(cx);
    let frame = cx.debug_bounds("frame").expect("the frame");
    let plate = cx.debug_bounds("row-1").expect("a row's plate");
    let (left, right) = cx.update(|_, cx| reading_insets(cx.theme()));
    assert_eq!(plate.left() - frame.left(), left, "the column's left edge");
    assert_eq!(
        frame.right() - plate.right(),
        right,
        "clear of the scrollbar"
    );
    let cap = cx.update(|_, cx| cx.theme().layout.reading_max);
    assert!(
        plate.size.width > cap,
        "full width, no {cap:?} cap (D1): {:?}",
        plate.size.width
    );
}

#[gpui::test]
fn a_rows_trail_sits_under_its_element_inside_its_item(cx: &mut TestAppContext) {
    let cx = open(cx);
    let trail = cx.debug_bounds("trail").expect("the trail is drawn");
    let element = cx.debug_bounds("element-0").expect("the row's element");
    let item = cx.debug_bounds("row-0").expect("its item");
    let second = cx.debug_bounds("row-1").expect("the next row");
    assert!(
        element.bottom() <= trail.top(),
        "{element:?} over {trail:?}"
    );
    assert!(
        item.contains(&element.center()) && item.contains(&trail.center()),
        "one item: {item:?} holds {element:?} and {trail:?}"
    );
    assert!(trail.bottom() <= item.bottom() && item.bottom() <= second.top());
    assert_eq!(
        (trail.left(), trail.right()),
        (item.left(), item.right()),
        "the trail spans the item, in the reading column"
    );
}
