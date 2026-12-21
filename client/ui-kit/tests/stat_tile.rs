//! Stat tiles and the bar chart in a headless window (docs/04 §9.8 *Stat tile and chart*,
//! *Skeleton*): a tile whose number is loading keeps its height and is heard as "Members:
//! loading"; a chart's skeleton of N rows is as tall as the chart of N bars, so nothing jumps
//! when the numbers come.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::chart::{ChartBar, bar_chart, stat_tile};
use kizuna_ui_kit::status::{SkeletonShape, skeleton};
use kizuna_ui_kit::theme::{self, Preferences};

struct Bench {
    loading: Rc<Cell<bool>>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let loading = self.loading.get();
        let bars = vec![
            ChartBar::new("Admin", 3, "3"),
            ChartBar::new("Moderator", 2, "2"),
            ChartBar::new("Member", 1_284, "1,284"),
        ];
        let chart = if loading {
            skeleton("chart", "Members by role", SkeletonShape::Chart(3))
                .at_once(true)
                .into_any_element()
        } else {
            bar_chart("chart", "Members by role", ("Role", "Members"), bars).into_any_element()
        };
        div()
            .w(px(720.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .child(stat_tile("tile", "Members", "1,284").loading(loading)),
            )
            .child(chart)
    }
}

fn open(cx: &mut TestAppContext) -> (Rc<Cell<bool>>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        theme::set_motion_zeroed(true, cx);
    });
    let loading = Rc::new(Cell::new(true));
    let (_, cx) = cx.add_window_view({
        let loading = Rc::clone(&loading);
        move |_, _| Bench { loading }
    });
    cx.simulate_resize(size(px(1000.), px(700.)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (loading, cx)
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

fn heard(cx: &mut VisualTestContext, role: &str, label: &str) -> bool {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    let tree = Snapshot::parse(&json).expect("a tree");
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.role == role && n.label.as_deref() == Some(label))
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn loading_numbers_keep_the_tiles_and_the_charts_height(cx: &mut TestAppContext) {
    let (loading, cx) = open(cx);
    let tile = bounds(cx, "tile");
    let chart = bounds(cx, "chart");
    assert!(heard(cx, "Group", "Members: loading"));
    loading.set(false);
    redraw(cx);
    assert!(heard(cx, "Group", "Members: 1,284"));
    let loaded_tile = bounds(cx, "tile");
    let loaded_chart = bounds(cx, "chart");
    assert_eq!(tile.size.height, loaded_tile.size.height, "the tile");
    let gap = (f32::from(chart.size.height) - f32::from(loaded_chart.size.height)).abs();
    assert!(gap < 1.0, "the chart: {chart:?} then {loaded_chart:?}");
}
