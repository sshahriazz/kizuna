//! The jump pills over a channel's virtual list: a 480-px frame holding the list, the bottom
//! pill that follows the list's `jump()`, and the top pill ("Jump to first unread") whose owner
//! is told when it is pressed; a button after the frame. Every row is 48 px and loaded.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, Modifiers, ParentElement as _, Pixels, Render, Styled as _, Subscription,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::list_item::{JumpPill, JumpPillEvent, Offer};
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::virtual_list::{Row, VirtualList};

/// The list's frame.
pub const FRAME: f32 = 480.0;
/// Each message's height.
pub const ROW: f32 = 48.0;
/// Messages in the channel, all loaded.
pub const ROWS: usize = 200;
/// The list's name, and its focus name.
pub const LABEL: &str = "Messages in #design";
pub const LIST: &str = "list:Messages in #design";

pub struct Messages {
    root: FocusHandle,
    pub list: Entity<VirtualList>,
    pub pill: Entity<JumpPill>,
    pub top: Entity<JumpPill>,
    /// How often the top pill asked for the first unread.
    pub asked: Rc<Cell<usize>>,
    after: FocusHandle,
    _top: Subscription,
}

fn message(position: usize) -> Row {
    let text = format!("Message {position}");
    Row::new(
        text.clone(),
        div()
            .h(px(ROW))
            .px(px(16.))
            .flex()
            .items_center()
            .child(text),
    )
}

impl Messages {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let list = cx.new(|cx| VirtualList::new(LABEL, ROWS, ROWS, |p, _, _| message(p), cx));
        let pill = cx.new(|cx| JumpPill::new(&list, cx));
        let top = cx.new(|cx| JumpPill::first_unread(&list, cx));
        let bottom_focus = pill.read(cx).focus_handle(cx);
        focus::name(&bottom_focus, "pill", cx);
        let top_focus = top.read(cx).focus_handle(cx);
        focus::name(&top_focus, "top pill", cx);
        let asked = Rc::new(Cell::new(0));
        let seen = Rc::clone(&asked);
        let subscription = cx.subscribe(&top, move |_, _, event: &JumpPillEvent, _| {
            if *event == JumpPillEvent::FirstUnread {
                seen.set(seen.get() + 1);
            }
        });
        let after = cx.focus_handle().tab_stop(true);
        focus::name(&after, "after", cx);
        Self {
            root,
            list,
            pill,
            top,
            asked,
            after,
            _top: subscription,
        }
    }
}

impl Render for Messages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let frame = div()
            .id("frame")
            .debug_selector(|| "frame".into())
            .w_full()
            .h(px(FRAME))
            .relative()
            .child(self.list.clone())
            .child(self.pill.clone())
            .child(self.top.clone());
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .child(frame)
            .child(button("after", "Done").focusable(&self.after));
        focus::window_keys(page)
    }
}

/// The channel in a headless window, light, with motion zeroed unless `motion` is on, the
/// pointer off the frame.
pub fn open(cx: &mut TestAppContext, motion: bool) -> (Entity<Messages>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(!motion, cx);
    });
    let (view, cx) = cx.add_window_view(Messages::new);
    cx.simulate_resize(size(px(1000.), px(800.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(980.), px(780.)), None, Modifiers::none());
    cx.run_until_parked();
    (view, cx)
}

/// What the bottom pill offers.
pub fn offer(view: &Entity<Messages>, cx: &mut VisualTestContext) -> Option<Offer> {
    view.read_with(cx, |m, cx| m.pill.read(cx).offer())
}

/// Whether the list is at its newest row.
pub fn at_bottom(view: &Entity<Messages>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |m, cx| m.list.read(cx).is_at_bottom())
}

/// How often the top pill asked for the first unread.
pub fn asked(view: &Entity<Messages>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |m, _| m.asked.get())
}

/// `count` new messages arrive.
pub fn push(view: &Entity<Messages>, cx: &mut VisualTestContext, count: usize) {
    view.update(cx, |m, cx| m.list.update(cx, |l, cx| l.push(count, cx)));
    cx.run_until_parked();
}

/// The owner says whether the first unread is above the screen.
pub fn unread_above(view: &Entity<Messages>, cx: &mut VisualTestContext, above: bool) {
    view.update(cx, |m, cx| {
        m.top.update(cx, |p, cx| p.set_unread_above(above, cx))
    });
    cx.run_until_parked();
}

pub fn frame(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("frame").expect("the frame is drawn")
}

/// The bottom pill, where it was last drawn (`None` while it is gone).
pub fn pill(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("jump-pill")
}

/// The top pill, where it was last drawn.
pub fn top_pill(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("jump-pill-top")
}

/// `space-4`, the pill's distance from its edge.
pub fn space_4(cx: &mut VisualTestContext) -> Pixels {
    cx.update(|_, cx| cx.theme().space.s4)
}

/// Whether message `position` is drawn wholly inside the frame.
pub fn shows(cx: &mut VisualTestContext, position: usize) -> bool {
    let frame = frame(cx);
    cx.debug_bounds(Box::leak(format!("row-{position}").into_boxed_str()))
        .is_some_and(|b| b.top() >= frame.top() - px(1.) && b.bottom() <= frame.bottom() + px(1.))
}

/// Turns the wheel over the list (`dy` > 0 scrolls up, towards older messages).
pub fn wheel(cx: &mut VisualTestContext, dy: f32) {
    let frame = frame(cx);
    cx.simulate_event(gpui::ScrollEvent {
        position: frame.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(dy))),
        ..Default::default()
    });
    cx.run_until_parked();
}

/// One frame `ms` after the last: the clock, the frame callbacks, the renders (nothing redraws
/// unless something asked).
pub fn frame_after(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// Frames 16 ms apart for `ms`.
pub fn play(cx: &mut VisualTestContext, ms: u64) {
    for _ in 0..ms.div_ceil(16) {
        frame_after(cx, 16);
    }
}

/// Scrolls far up and, unless the pill already shows, adds two messages: then, on the first
/// frame the pill is drawn (the clock hasn't moved), how far below its resting place it is.
pub fn first_drop(view: &Entity<Messages>, cx: &mut VisualTestContext) -> f32 {
    wheel(cx, 1500.0);
    if pill(cx).is_none() {
        push(view, cx, 2);
    }
    let drawn = pill(cx).expect("the pill is drawn");
    let rest = frame(cx).bottom() - space_4(cx);
    f32::from(drawn.bottom() - rest)
}

/// Tabs until the list has focus.
pub fn tab_to_list(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        if super::press(cx, "tab") == LIST {
            return;
        }
    }
    panic!("Tab never reached the list");
}
