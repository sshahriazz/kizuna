//! The tooltips K17's rows and K18's rail tiles hand to K16 (F-K16), in a headless window: a
//! rail tile's sits to its right, centred on it, and on its left at the window's right edge
//! (docs/04 §9.5); a row's label cut short shows its full text with keyboard focus, and a label
//! that fits shows none (§3.5).

mod panels_support;

use gpui::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px};
use kizuna_ui_kit::avatar::{Person, TileKind, rail_tile};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::list_item::list_item;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use panels_support::{bounds, press, settle, tooltip};

/// The controls, in Tab order, by their element ids (focus names `bench:<id>`).
const IDS: [&str; 4] = ["tile-left", "tile-right", "row-long", "row-short"];

struct Bench {
    root: FocusHandle,
    stops: Vec<FocusHandle>,
}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let stops = IDS
            .iter()
            .map(|id| {
                let handle = cx.focus_handle().tab_stop(true);
                focus::name(&handle, format!("bench:{id}"), cx);
                handle
            })
            .collect();
        Self { root, stops }
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let s = &self.stops;
        let workspace = |id: &str, name: &str| TileKind::Workspace(Person::new(id, name));
        let at = |left: Option<f32>, top: f32| {
            let el = div().absolute().top(px(top));
            match left {
                Some(left) => el.left(px(left)),
                None => el.right(px(8.)),
            }
        };
        let root =
            div()
                .id("bench")
                .track_focus(&self.root)
                .relative()
                .size_full()
                .child(
                    at(Some(8.), 200.).child(
                        rail_tile(IDS[0], workspace("ws-acme", "Acme Studio"))
                            .mentions(3)
                            .focusable(&s[0]),
                    ),
                )
                .child(at(None, 200.).child(
                    rail_tile(IDS[1], workspace("ws-kizuna", "Kizuna Core")).focusable(&s[1]),
                ))
                .child(at(Some(200.), 40.).w(px(120.)).child(
                    list_item(IDS[2], "launch-plan-and-everything-after-it").focusable(&s[2]),
                ))
                .child(
                    at(Some(200.), 100.)
                        .w(px(240.))
                        .child(list_item(IDS[3], "design").focusable(&s[3])),
                );
        focus::window_keys(root)
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (bench, cx) = cx.add_window_view(Bench::new);
    cx.simulate_resize(gpui::size(px(1000.), px(600.)));
    cx.run_until_parked();
    (bench, cx)
}

/// Within a pixel (layout rounds).
fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.)
}

fn middle(b: Bounds<Pixels>) -> Pixels {
    b.center().y
}

#[gpui::test]
fn a_rail_tiles_tooltip_sits_to_its_right_centred_and_on_its_left_at_the_edge(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open(cx);
    assert_eq!(press(cx, "tab"), "bench:tile-left");
    let tile = bounds(cx, IDS[0]).expect("drawn");
    let tip = tooltip(cx).expect("shown at once with keyboard focus");
    assert!(
        tip.left() >= tile.right(),
        "to its right: {tip:?} for {tile:?}"
    );
    assert!(
        near(middle(tip), middle(tile)),
        "centred on it: {tip:?} for {tile:?}"
    );

    assert_eq!(press(cx, "tab"), "bench:tile-right");
    settle(cx);
    let tile = bounds(cx, IDS[1]).expect("drawn");
    let tip = tooltip(cx).expect("the neighbour's");
    assert!(
        tip.right() <= tile.left(),
        "no room to its right: on its left, {tip:?} for {tile:?}"
    );
    assert!(
        near(middle(tip), middle(tile)),
        "centred on it: {tip:?} for {tile:?}"
    );
}

#[gpui::test]
fn a_rows_label_cut_short_shows_in_full_with_focus_and_one_that_fits_does_not(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open(cx);
    for _ in 0..2 {
        press(cx, "tab");
    }
    assert_eq!(press(cx, "tab"), "bench:row-long");
    settle(cx);
    let row = bounds(cx, IDS[2]).expect("drawn");
    let tip = tooltip(cx).expect("its full text, at once with keyboard focus");
    assert!(
        tip.top() >= middle(row) && tip.left() < row.right(),
        "under its label: {tip:?} for {row:?}"
    );

    assert_eq!(press(cx, "tab"), "bench:row-short");
    settle(cx);
    assert!(
        tooltip(cx).is_none(),
        "a label that fits has nothing to add"
    );
}
