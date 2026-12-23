//! What stays in sight in a dialog whose body scrolls: a part pinned over the body (docs/04 §9.9
//! "Search overlay"; the owner reaches the body's scroll to keep the keyboard's row in view), and
//! the notice under it, over the actions.

use gpui::{Entity, TestAppContext, prelude::*, px, size};
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::theme::Preferences;

const WHY: &str = "You're offline, so nothing is saved. Your changes stay here: save again once \
    you're back.";

struct Host {
    root: FocusHandle,
    dialog: Slot<Dialog>,
    /// Its Save didn't go.
    failed: bool,
}

impl Host {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.dialog,
            {
                let host = cx.weak_entity();
                move |_, cx| {
                    let notice = host.clone();
                    Dialog::new("Search", cx)
                        .notice(move |_, cx| {
                            let failed = notice.upgrade()?.read(cx).failed;
                            let why = div().debug_selector(|| "notice".into()).child(WHY);
                            failed.then(|| why.into_any_element())
                        })
                        .actions([dialog_action("save", "Save")], cx)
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

/// The dialog open in a `width` by `height` window, its body longer than its room.
fn open(
    (width, height): (f32, f32),
    cx: &mut TestAppContext,
) -> (Entity<Host>, &mut gpui::VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        kizuna_ui_kit::theme::set_motion_zeroed(true, cx);
    });
    let (host, cx) = cx.add_window_view(|_, cx| {
        let root = cx.focus_handle();
        Host {
            dialog: Slot::new(&root),
            root,
            failed: false,
        }
    });
    cx.simulate_resize(size(px(width), px(height)));
    host.update_in(cx, Host::open);
    cx.run_until_parked();
    // Drawn again: the rule over a body that scrolls shows once the first layout measured it.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (host, cx)
}

#[gpui::test]
fn the_pinned_part_stays_while_the_body_scrolls_under_it(cx: &mut TestAppContext) {
    let (host, cx) = open((900.0, 600.0), cx);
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

/// In the smallest window, scrolled to the top: the notice is whole, between the body and the
/// buttons, which don't move; the body gives it the room.
#[gpui::test]
fn the_notice_is_in_sight_however_long_the_body_is(cx: &mut TestAppContext) {
    let (host, cx) = open((360.0, 480.0), cx);
    assert_eq!(cx.debug_bounds("notice"), None, "nothing to say");
    let room = |cx: &mut gpui::VisualTestContext| {
        host.read_with(cx, |h, cx| {
            let dialog = h.dialog.view().expect("open").read(cx);
            dialog.scroll_handle().bounds()
        })
    };
    let before = room(cx);
    let save = cx.debug_bounds("save").expect("drawn");
    host.update(cx, |h, cx| {
        h.failed = true;
        cx.notify();
        let dialog = h.dialog.view().expect("open").clone();
        dialog.update(cx, |_, cx| cx.notify());
    });
    cx.run_until_parked();
    let (notice, after) = (cx.debug_bounds("notice").expect("said"), room(cx));
    assert_eq!(after.top(), before.top(), "what is on screen stays");
    assert!(
        after.bottom() <= notice.top(),
        "under the body, not over it"
    );
    assert_eq!(cx.debug_bounds("save"), Some(save), "the buttons stay");
    assert!(notice.bottom() <= save.top(), "whole, over the buttons");
    assert!(save.bottom() < px(480.0), "all of it in the window");
    assert!(notice.size.height > px(40.0), "it wraps");
    assert!(after.size.height > px(60.0), "the body still shows");
}
