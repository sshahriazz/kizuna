//! A dialog's body follows focus (docs/04 §9.9): the control focus comes to is scrolled into
//! sight with its label, in the smallest window too, and the wheel is never fought. What is
//! long in it (an error, a chosen person's name) keeps inside it.

#![allow(clippy::unwrap_used)]

use gpui::{
    Bounds, Entity, Pixels, TestAppContext, VisualTestContext, point, prelude::*, px, size,
};
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::overlay::{Dialog, Kind, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::theme::Preferences;

const LONG: &str = "Mei-Ling Vandenberghe-Kowalczyk of Platform Reliability: You can't add people \
    to this channel any more. Ask someone who manages it.";

struct Host {
    root: FocusHandle,
    dialog: Slot<Dialog>,
    first: Entity<TextField>,
    last: Entity<TextField>,
}

impl Host {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.first.read(cx).editor().read(cx).focus_handle().clone();
        self.dialog.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.dialog,
            {
                let (first_field, last) = (self.first.clone(), self.last.clone());
                move |_, cx| {
                    Dialog::new("Create", cx)
                        .actions([dialog_action("save", "Save")], cx)
                        .focus_first(&first)
                        .body(move |_, _| {
                            div()
                                .flex()
                                .flex_col()
                                .child(FormField::text("first", &first_field))
                                .child(
                                    div()
                                        .debug_selector(|| "error".into())
                                        .child(inline_error("long-error", LONG)),
                                )
                                .child(div().flex().flex_wrap().child(removable_chip("chip", LONG)))
                                .child(div().flex_none().h(px(600.0)))
                                .child(FormField::text("last", &last))
                                .into_any_element()
                        })
                }
            },
            window,
            cx,
        );
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.root)
            .children(self.dialog.render())
    }
}

/// The dialog open in the smallest window, its body much longer than its room.
fn open(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        kizuna_ui_kit::theme::set_motion_zeroed(true, cx);
    });
    let (host, cx) = cx.add_window_view(|_, cx| {
        let root = cx.focus_handle();
        Host {
            dialog: Slot::new(&root),
            root,
            first: cx.new(|cx| TextField::single_line("First", cx)),
            last: cx.new(|cx| TextField::single_line("Last", cx)),
        }
    });
    cx.simulate_resize(size(px(360.0), px(480.0)));
    host.update_in(cx, Host::open);
    cx.run_until_parked();
    (host, cx)
}

fn scroll(host: &Entity<Host>, cx: &mut VisualTestContext) -> gpui::ScrollHandle {
    host.read_with(cx, |h, cx| {
        h.dialog.view().unwrap().read(cx).scroll_handle().clone()
    })
}

fn bounds(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect("drawn")
}

#[gpui::test]
fn focus_brings_its_field_and_label_into_sight_and_the_wheel_is_not_fought(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open(cx);
    let handle = scroll(&host, cx);
    let view = handle.bounds();
    assert_eq!(handle.offset().y, px(0.0), "the first field is in sight");
    let last = bounds("field:Last", cx);
    assert!(last.top() > view.bottom(), "far below");

    // Past the chip, to the last field: whole, over the buttons.
    cx.simulate_keystrokes("tab tab");
    cx.run_until_parked();
    let last = bounds("field:Last", cx);
    assert!(
        last.top() >= view.top() && last.bottom() <= view.bottom(),
        "{last:?} in {view:?}"
    );

    // Scrolled away by hand, it stays there, though the view draws again.
    handle.set_offset(point(px(0.0), px(-40.0)));
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(handle.offset().y, px(-40.0));

    // Back to the first by Shift-Tab: it shows with its label, which is over it.
    handle.set_offset(point(px(0.0), px(-400.0)));
    cx.simulate_keystrokes("shift-tab shift-tab");
    cx.run_until_parked();
    let first = bounds("field:First", cx);
    assert!(
        first.top() > view.top() + px(10.0),
        "room for its label: {first:?} in {view:?}"
    );
}

#[gpui::test]
fn a_long_error_wraps_and_a_long_chip_keeps_its_x_in_the_dialog(cx: &mut TestAppContext) {
    let (host, cx) = open(cx);
    let view = scroll(&host, cx).bounds();
    let error = bounds("error", cx);
    assert!(error.size.height > px(50.0), "it wraps: {error:?}");
    let chip = bounds("chip", cx);
    assert!(
        chip.right() <= view.right() && chip.size.height < px(40.0),
        "{chip:?} in {view:?}"
    );
}
