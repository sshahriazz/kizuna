//! A headless window holding K21's dates and times (docs/04 §9.3): a button before, a date
//! picker named "Due date", a time field named "Start time" at 09:30 on the locale's clock
//! (British English: 24 hours), a 12-hour one named "End time" at 09:30, and a button after.
//! Today is Thursday 10 December 2026. The bench records what the picker and the time fields
//! tell their owner.

#![allow(dead_code)]

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyUpEvent, Keystroke, Modifiers, ParentElement as _, Render, Styled as _, Subscription,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::calendar::{
    DatePicker, DatePickerEvent, Day, HourCycle, Time, TimeField, TimeFieldEvent,
};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// Thursday 10 December 2026, in days from 1 January 1970.
pub const TODAY: i64 = 20_797;

/// A day that is.
pub fn day(year: i32, month: u8, date: u8) -> Day {
    Day::new(year, month, date).expect("a real day")
}

/// A time that is.
pub fn time(hour: u8, minute: u8) -> Time {
    Time::new(hour, minute).expect("a real time")
}

pub struct Bench {
    root: FocusHandle,
    before: FocusHandle,
    pub picker: Entity<DatePicker>,
    pub start: Entity<TimeField>,
    pub end: Entity<TimeField>,
    after: FocusHandle,
    /// Every date the picker gave.
    pub dates: Vec<Option<Day>>,
    /// Every time a time field gave, by its label.
    pub times: Vec<(&'static str, Time)>,
    _subscriptions: [Subscription; 3],
}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let before = cx.focus_handle().tab_stop(true);
        focus::name(&before, "before", cx);
        let after = cx.focus_handle().tab_stop(true);
        focus::name(&after, "after", cx);
        let today = Day::from_days(TODAY);
        let picker = cx.new(|cx| DatePicker::new("Due date", today, window, cx));
        let start = cx.new(|cx| TimeField::new("Start time", time(9, 30), cx));
        let end = cx.new(|cx| TimeField::new("End time", time(9, 30), cx).clock(HourCycle::H12));
        let dates = cx.subscribe(&picker, |this, _, event: &DatePickerEvent, _| {
            let DatePickerEvent::Changed(day) = *event;
            this.dates.push(day);
        });
        let started = cx.subscribe(&start, |this, _, event: &TimeFieldEvent, _| {
            let TimeFieldEvent::Changed(time) = *event;
            this.times.push(("Start time", time));
        });
        let ended = cx.subscribe(&end, |this, _, event: &TimeFieldEvent, _| {
            let TimeFieldEvent::Changed(time) = *event;
            this.times.push(("End time", time));
        });
        Self {
            root,
            before,
            picker,
            start,
            end,
            after,
            dates: Vec::new(),
            times: Vec::new(),
            _subscriptions: [dates, started, ended],
        }
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(16.))
            .child(button("before", "Before").focusable(&self.before))
            .child(div().w(px(240.)).child(self.picker.clone()))
            .child(self.start.clone())
            .child(self.end.clone())
            .child(button("after", "After").focusable(&self.after));
        focus::window_keys(page)
    }
}

/// The bench in a headless window, light, with motion zeroed, the pointer off everything.
pub fn open(cx: &mut TestAppContext) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(Bench::new);
    cx.update(|window, _| {
        window.set_window_title("Dates");
        // Focus events (the field read when it is left) go only to an active window.
        window.activate_window();
    });
    cx.simulate_resize(size(px(640.), px(960.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(620.), px(940.)), None, Modifiers::none());
    settle(cx);
    (view, cx)
}

/// Frames 16 ms apart until nothing asks for one (at most two seconds).
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        cx.executor().advance_clock(Duration::from_millis(16));
        let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        if ran == 0 {
            return;
        }
    }
}

/// What has focus, by its focus name, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` (GPUI's syntax), lets the frames settle and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    settle(cx);
    focused(cx)
}

/// Enter or Space on a button: it presses on key-up, so send both halves.
pub fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

/// Whether the calendar button has focus (it has no focus name of its own).
pub fn on_button(view: &Entity<Bench>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let picker = view.read(cx).picker.read(cx);
        picker.button_focus().is_focused(window)
    })
}

/// Whether the calendar's popover is open.
pub fn is_open(view: &Entity<Bench>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |b, cx| b.picker.read(cx).is_open())
}

/// What the date field shows.
pub fn field_text(view: &Entity<Bench>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |b, cx| {
        let editor = b.picker.read(cx).editor().read(cx);
        editor.editor().plain_text()
    })
}

/// Types `text` into what has focus, a character at a time.
pub fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

/// Tab from the start of the window to the calendar button, then Enter: the popover opens
/// with focus on its grid.
pub fn open_calendar(view: &Entity<Bench>, cx: &mut VisualTestContext) {
    assert_eq!(press(cx, "tab"), "before");
    assert_eq!(press(cx, "tab"), "field:Due date");
    press(cx, "tab");
    assert!(on_button(view, cx), "the calendar button follows the field");
    activate(cx, "enter");
    assert!(is_open(view, cx), "Enter on the button opens the calendar");
}

/// The window's accessibility tree, as a screen reader hears it now.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}
