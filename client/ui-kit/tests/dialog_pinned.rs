//! A dialog with a part pinned over its body (docs/04 §9.9 "Search overlay"): the part stays
//! where it is while the body scrolls under it, and the owner reaches the body's scroll to keep
//! the keyboard's row in view.

use gpui::{TestAppContext, prelude::*, px, size};
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::theme::Preferences;

struct Host {
    root: FocusHandle,
    dialog: Slot<Dialog>,
}

impl Host {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.dialog,
            |_, cx| {
                Dialog::new("Search", cx)
                    .size(DialogSize::Large)
                    .pinned(|_, _| {
                        div()
                            .debug_selector(|| "pinned".into())
                            .h(px(40.0))
                            .child("The field")
                            .into_any_element()
                    })
                    .body(|_, _| {
                        div()
                            .debug_selector(|| "body".into())
                            .h(px(2_000.0))
                            .child("The results")
                            .into_any_element()
                    })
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

#[gpui::test]
fn the_pinned_part_stays_while_the_body_scrolls_under_it(cx: &mut TestAppContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        kizuna_ui_kit::theme::set_motion_zeroed(true, cx);
    });
    let (host, cx) = cx.add_window_view(|_, cx| {
        let root = cx.focus_handle();
        Host {
            dialog: Slot::new(&root),
            root,
        }
    });
    cx.simulate_resize(size(px(900.0), px(600.0)));
    host.update_in(cx, Host::open);
    cx.run_until_parked();
    // Drawn again: the rule over a body that scrolls shows once the first layout measured it.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let pinned = cx.debug_bounds("pinned").expect("drawn");
    let body = cx.debug_bounds("body").expect("drawn");
    assert!(body.top() >= pinned.bottom(), "over the body");

    let scroll = host.read_with(cx, |h, cx| {
        let dialog = h.dialog.view().expect("open").read(cx);
        IntoView::of(dialog.scroll_handle())
    });
    assert!(scroll.handle().max_offset().y > px(0.0), "the body scrolls");
    scroll.handle().set_offset(gpui::point(px(0.0), px(-300.0)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("pinned"), Some(pinned));
    assert_eq!(
        cx.debug_bounds("body").map(|b| b.top()),
        Some(body.top() - px(300.0))
    );
}
