//! The composer's attachment tray, in a headless GPUI window: it grows to its share of the pane
//! and scrolls from there, so the field and the tools under it stay where they can be used; the
//! file the keyboard is on comes into sight; and a tray that fits scrolls nowhere.

use gpui::{Bounds, FocusHandle, Pixels, TestAppContext, VisualTestContext, px, size};
use kizuna_ui_kit::composer::{composer, upload_tile};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::Preferences;

/// A composer holding `files` files at the bottom of a pane as tall as the window.
struct Bench {
    files: usize,
    field: FocusHandle,
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let tile = |n: usize| {
            upload_tile(("tile", n), format!("scan-{n}.pdf"), "PDF · 2.4 MB")
                .on_remove(format!("Remove scan-{n}.pdf"), |_, _, _| {})
        };
        let field = div()
            .id("field")
            .debug_selector(|| "field".into())
            .track_focus(&self.field)
            .h(px(24.0));
        div().size_full().flex().flex_col().justify_end().child(
            composer("composer", &self.field)
                .pane(window.viewport_size().height)
                .tray((0..self.files).map(tile))
                .field(field),
        )
    }
}

fn open(files: usize, cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (bench, cx) = cx.add_window_view(|_, cx| Bench {
        files,
        field: cx.focus_handle().tab_stop(true),
    });
    cx.simulate_resize(size(px(360.0), px(600.0)));
    let field = bench.read_with(cx, |b, _| b.field.clone());
    cx.update(|window, cx| window.focus(&field, cx));
    redraw(cx);
    cx
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Shift-Tab, as a window's root handles it.
fn back(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, cx| window.focus_prev(cx));
    redraw(cx);
    redraw(cx);
}

fn drawn(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
}

#[gpui::test]
fn many_files_scroll_and_leave_the_field_its_place(cx: &mut TestAppContext) {
    let cx = open(10, cx);
    let (tray, field) = (drawn("composer-tray", cx), drawn("field", cx));
    assert!(tray.size.height <= px(600.0 * 0.4), "{tray:?}");
    assert!(tray.top() > px(0.0) && field.bottom() < px(600.0));
    let last = drawn("tile-9-remove", cx);
    assert!(last.top() >= tray.bottom(), "the last is further down");
    // Back from the field with the keyboard: the last file's `x`.
    back(cx);
    let last = drawn("tile-9-remove", cx);
    assert!(
        last.top() >= tray.top() && last.bottom() <= tray.bottom(),
        "in sight: {last:?} in {tray:?}"
    );
}

#[gpui::test]
fn a_tray_that_fits_is_as_tall_as_its_files(cx: &mut TestAppContext) {
    let cx = open(1, cx);
    let (tray, x) = (drawn("composer-tray", cx), drawn("tile-0-remove", cx));
    assert!(tray.top() < x.top() && x.bottom() < tray.bottom());
    back(cx);
    assert_eq!(drawn("tile-0-remove", cx), x, "nothing moves");
}
