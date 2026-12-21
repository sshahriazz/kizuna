//! A headless window holding K19's components (docs/04 §9.8): banners, a toned panel, an
//! empty state, inline and screen errors, a skeleton and a spinner that wait for
//! `delay-pending`, a progress bar, a live line, the connection banner and a screen-state
//! frame. Knobs change the connection, the progress and the frame's state; every press is
//! recorded by name.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::status::{
    Connection, Placement, ScreenState, SkeletonShape, banner, callout, connection_banner,
    empty_state, inline_error, live_line, permission_denied, progress_bar, screen_error,
    screen_frame, skeleton, spinner,
};
use kizuna_ui_kit::text::strong;
use kizuna_ui_kit::theme::{Preferences, Tone};
use kizuna_ui_kit::traits::Clickable as _;

pub type Clicks = Rc<RefCell<Vec<&'static str>>>;

/// The Tab stops the bench hands out: the banner's action, the empty state's, the inline
/// error's and the screen error's "Try again", and "Reconnect now".
pub const STOPS: usize = 5;

/// What the tests change.
#[derive(Clone)]
pub struct Knobs {
    pub progress: Rc<Cell<f32>>,
    pub connection: Rc<Cell<Connection>>,
    pub frame: Rc<Cell<ScreenState>>,
    /// Whether the waiting skeleton and spinner are drawn.
    pub waiting: Rc<Cell<bool>>,
}

impl Default for Knobs {
    fn default() -> Self {
        Self {
            progress: Rc::new(Cell::new(0.45)),
            connection: Rc::new(Cell::new(Connection::Online)),
            frame: Rc::new(Cell::new(ScreenState::Populated)),
            waiting: Rc::new(Cell::new(false)),
        }
    }
}

pub struct Bench {
    root: FocusHandle,
    pub focus: Vec<FocusHandle>,
    clicks: Clicks,
    knobs: Knobs,
}

/// Records `name` when pressed.
fn record(
    clicks: &Clicks,
    name: &'static str,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + use<> {
    let clicks = Rc::clone(clicks);
    move |_, _, _| clicks.borrow_mut().push(name)
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (f, c, k) = (&self.focus, &self.clicks, &self.knobs);
        let waiting = k.waiting.get().then(|| {
            div()
                .flex()
                .flex_col()
                .child(skeleton(
                    "loading",
                    "Loading messages",
                    SkeletonShape::Messages(2),
                ))
                .child(spinner("searching", "Searching…"))
                .child(
                    div()
                        .debug_selector(|| "narrow-holder".to_owned())
                        .w(px(40.0))
                        .child(spinner("narrow", "Loading workspaces…").narrow(true)),
                )
        });
        let frame = screen_frame("frame", k.frame.get())
            .loading(
                skeleton("frame-skeleton", "Loading members", SkeletonShape::Rows(2)).at_once(true),
            )
            .empty(
                empty_state("frame-empty", Icon::Users, "No members yet")
                    .placement(Placement::Panel),
            )
            .error(screen_error(
                "frame-error",
                "Couldn't load members",
                "Check your connection and try again.",
            ))
            .denied(permission_denied(
                "frame-denied",
                "You don't have access to #members",
                "Ask a workspace admin to add you.",
            ))
            .child(strong("Member list").readable("frame-content"));
        div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                connection_banner("connection", k.connection.get())
                    .focusable(&f[4])
                    .on_reconnect(record(c, "reconnect")),
            )
            .child(
                banner("trial", Tone::Warning, "Your trial ends in 3 days.").action(
                    button("upgrade", "Upgrade")
                        .focusable(&f[0])
                        .on_click(record(c, "upgrade")),
                ),
            )
            .child(banner(
                "sync",
                Tone::Danger,
                "Couldn't sync this workspace.",
            ))
            .child(callout(
                "kept",
                Tone::Info,
                "Messages here are kept for 30 days.",
            ))
            .child(
                empty_state("caught-up", Icon::Inbox, "You're all caught up")
                    .sentence("New mentions and replies land here.")
                    .action(
                        button("refresh", "Refresh")
                            .focusable(&f[1])
                            .on_click(record(c, "refresh")),
                    ),
            )
            .child(
                inline_error(
                    "load",
                    "Couldn't load messages. Check your connection and try again.",
                )
                .focusable(&f[2])
                .on_retry(record(c, "retry")),
            )
            .child(
                screen_error(
                    "screen",
                    "Couldn't load this channel",
                    "Check your connection and try again.",
                )
                .error_id("ERR-42")
                .focusable(&f[3])
                .on_retry(record(c, "screen-retry")),
            )
            .child(permission_denied(
                "denied",
                "You don't have access to #design",
                "Ask a workspace admin to add you.",
            ))
            .children(waiting)
            .child(progress_bar(
                "upload",
                "Uploading design.fig",
                k.progress.get(),
            ))
            .child(live_line("saved", Tone::Success, "Changes saved."))
            .child(div().h(px(240.)).child(frame))
    }
}

pub struct Opened<'a> {
    pub cx: &'a mut VisualTestContext,
    pub focus: Vec<FocusHandle>,
    pub clicks: Clicks,
    pub knobs: Knobs,
}

/// The bench, with `prepare` run on the app first (motion zeroed, reduce motion).
pub fn open(cx: &mut TestAppContext, prepare: impl FnOnce(&mut gpui::App)) -> Opened<'_> {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        prepare(cx);
    });
    let clicks = Clicks::default();
    let knobs = Knobs::default();
    let (view, cx) = cx.add_window_view({
        let (clicks, knobs) = (Rc::clone(&clicks), knobs.clone());
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Bench {
                root,
                focus: (0..STOPS)
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect(),
                clicks,
                knobs,
            }
        }
    });
    cx.update(|window, _| window.set_window_title("Status"));
    cx.simulate_resize(size(px(900.), px(2400.)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    // Move the pointer off the controls (it starts at the window's corner).
    cx.simulate_mouse_move(gpui::point(px(890.), px(2390.)), None, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let focus = cx.update(|_, cx| view.read(cx).focus.clone());
    Opened {
        cx,
        focus,
        clicks,
        knobs,
    }
}

/// Redraws after a knob changed.
pub fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// One frame `ms` after the last: the clock, the frame callbacks, the renders.
pub fn frame(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// Frames, 16 ms apart, until everything has come to rest (at most two seconds).
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        frame(cx, 16);
    }
}

pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    redraw(cx);
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The raw accessibility properties of the `role` node called `label`, as GPUI dumps them.
pub fn aria(cx: &mut VisualTestContext, role: &str, label: &str) -> serde_json::Value {
    redraw(cx);
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("the dump is JSON");
    tree["nodes"]
        .as_object()
        .expect("a node map")
        .values()
        .map(|node| node["aria"].clone())
        .find(|aria| aria["role"] == role && aria["label"] == label)
        .unwrap_or_else(|| panic!("{role} \"{label}\" is in the tree"))
}

pub fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}
