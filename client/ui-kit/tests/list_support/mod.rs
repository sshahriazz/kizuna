//! A small fixture window for the virtual list's tests (moved from v1's Gallery): a page that
//! scrolls, holding a 480-px frame with the made-up channel's list at the top, a Tab stop after
//! it, and room below so the page itself overflows. Older pages load as the list asks for them.

#![allow(dead_code)]

pub mod history;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestAppContext, VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::virtual_list::{VirtualList, VirtualListEvent};

/// The list's frame, tall enough for a screenful of messages.
pub const FRAME: f32 = 480.0;
/// The window.
pub const WINDOW: (f32, f32) = (1000.0, 800.0);

pub type Events = Rc<RefCell<Vec<VirtualListEvent>>>;

pub struct Channel {
    root: FocusHandle,
    /// Messages the owner dropped from the start of the channel's data: position `p` shows
    /// message `p + skew`, so a test can splice rows out above and the rows after them keep
    /// their text under their new positions (as real data would).
    pub skew: Rc<Cell<usize>>,
    pub page: ScrollHandle,
    pub list: Entity<VirtualList>,
    pub after: FocusHandle,
    pub events: Events,
    _events: Subscription,
}

impl Channel {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let skew = Rc::new(Cell::new(0));
        let list = cx.new(|cx| {
            let skew = Rc::clone(&skew);
            VirtualList::new(
                "Messages in #design",
                history::MESSAGES,
                history::PAGE,
                move |position, _, cx| history::row(position + skew.get(), cx),
                cx,
            )
        });
        let events = Events::default();
        let seen = events.clone();
        let subscription = cx.subscribe(&list, move |_, list, event: &VirtualListEvent, cx| {
            seen.borrow_mut().push(*event);
            if *event == VirtualListEvent::NeedOlder {
                list.update(cx, |l, cx| l.prepend(history::PAGE, cx));
            }
        });
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let after = cx.focus_handle().tab_stop(true);
        focus::name(&after, "after", cx);
        Self {
            root,
            skew,
            page: ScrollHandle::new(),
            list,
            after,
            events,
            _events: subscription,
        }
    }
}

impl Render for Channel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .id("page")
            .track_focus(&self.root)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.page)
            .child(
                div()
                    .id("frame")
                    .debug_selector(|| "frame".into())
                    .w_full()
                    .h(px(FRAME))
                    .relative()
                    .child(self.list.clone()),
            )
            .child(
                div()
                    .id("after")
                    .track_focus(&self.after)
                    .h(px(40.0))
                    .child("After the list"),
            )
            .child(div().h(px(2000.0)));
        focus::window_keys(page)
    }
}

/// The channel in a headless window, light, with motion zeroed (every animation at its end)
/// unless `motion` is on.
pub fn open_with(
    cx: &mut TestAppContext,
    motion: bool,
) -> (Entity<Channel>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(!motion, cx);
    });
    let (view, cx) = cx.add_window_view(Channel::new);
    cx.simulate_resize(size(px(WINDOW.0), px(WINDOW.1)));
    cx.run_until_parked();
    (view, cx)
}

/// The channel with motion zeroed.
pub fn open(cx: &mut TestAppContext) -> (Entity<Channel>, &mut VisualTestContext) {
    open_with(cx, false)
}

/// Reads the list.
pub fn list<R>(
    view: &Entity<Channel>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&VirtualList) -> R,
) -> R {
    view.read_with(cx, |c, cx| f(c.list.read(cx)))
}

/// Changes the list, then lets it draw.
pub fn edit(
    view: &Entity<Channel>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut VirtualList, &mut Context<VirtualList>),
) {
    view.update(cx, |c, cx| c.list.update(cx, f));
    cx.run_until_parked();
}

/// The events the list sent so far, then forgets them.
pub fn events(view: &Entity<Channel>, cx: &mut VisualTestContext) -> Vec<VirtualListEvent> {
    view.read_with(cx, |c, _| c.events.borrow_mut().drain(..).collect())
}

pub fn row_bounds(cx: &mut VisualTestContext, position: usize) -> Option<Bounds<Pixels>> {
    // Selectors are `&'static str`; a few leaked bytes per test.
    cx.debug_bounds(Box::leak(format!("row-{position}").into_boxed_str()))
}

pub fn frame(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("frame").expect("the list's frame is drawn")
}

/// Whether the row at `position` is drawn wholly inside the list.
pub fn shows(cx: &mut VisualTestContext, position: usize) -> bool {
    let frame = frame(cx);
    row_bounds(cx, position)
        .is_some_and(|b| b.top() >= frame.top() - px(1.0) && b.bottom() <= frame.bottom() + px(1.0))
}

/// Resizes the window (the list's width follows).
pub fn resize(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(size(px(width), px(WINDOW.1)));
    cx.run_until_parked();
}

/// Turns the wheel over the list (`dy` > 0 scrolls up, towards older rows).
pub fn wheel(cx: &mut VisualTestContext, dy: f32) {
    let frame = frame(cx);
    cx.simulate_event(gpui::ScrollEvent {
        position: frame.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(dy))),
        ..Default::default()
    });
    cx.run_until_parked();
}

/// Lets `ms` pass and delivers the next frame (tests have no frame loop): the frame callbacks
/// motion asked for run, and the window draws.
pub fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.refresh();
    });
    cx.run_until_parked();
}

/// Lets `ms` pass and delivers the next frame's callbacks only: nothing redraws unless a callback
/// asks (as on a real display when nothing changed). Returns how many callbacks ran.
pub fn frame_only(cx: &mut VisualTestContext, ms: u64) -> usize {
    cx.executor().advance_clock(Duration::from_millis(ms));
    let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    ran
}

/// Delivers frames 16 ms apart for `ms`.
pub fn play(cx: &mut VisualTestContext, ms: u64) {
    for _ in 0..ms.div_ceil(16) {
        wait(cx, 16);
    }
}

/// What has focus, by its focus name, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    focused(cx)
}

/// Tabs until the list has focus.
pub fn tab_to_list(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        if press(cx, "tab") == "list:Messages in #design" {
            return;
        }
    }
    panic!("Tab never reached the list");
}

/// The page's scroll offset (the list must never move it).
pub fn page_offset(view: &Entity<Channel>, cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
    view.read_with(cx, |c, _| c.page.offset())
}
