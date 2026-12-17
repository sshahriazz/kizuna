//! The launch screen as it draws (docs/04 §9.5 *Launch screen*): centred on `bg-app`, what it is
//! doing beside the `loader` (the kit's spinner, shown only after `delay-pending`); after
//! [`SLOW_LAUNCH`], "Taking longer than usual." with Try again and Work offline, and the
//! expandable "Details" row ("Fewer details" while open) whose well lists what happened in
//! `code`.
//!
//! The Kizuna mark (§8.1) sits above the status, `space-6` apart: the kit's mark at
//! `size-mark` in `accent-solid`, in a leaf view of its own (`LaunchMark`) so only it draws
//! again while it fades in, once per start (§7.3 row 69).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Task, Window,
    div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::expandable::{ExpandableRow, expandable_row};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::mark::mark;
use kizuna_ui_kit::motion::Presence;
use kizuna_ui_kit::status::{live_line, spinner};
use kizuna_ui_kit::text::mono;
use kizuna_ui_kit::theme::Tone;
use kizuna_ui_kit::traits::Clickable as _;

use super::{Launch, Step};
use crate::timing::SLOW_LAUNCH;

/// What the launch screen asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchEvent {
    /// Try the step that is taking long again.
    Retry,
    /// Stop waiting: open the app on what this device saved (it keeps trying).
    WorkOffline,
}

/// The launch screen: the steps so far, and when to offer a way out.
pub struct LaunchScreen {
    launch: Launch,
    root: FocusHandle,
    retry: FocusHandle,
    offline: FocusHandle,
    details: FocusHandle,
    /// The Kizuna mark, fading in once.
    mark: Entity<LaunchMark>,
    /// The details are open.
    details_open: bool,
    /// Turns "Taking longer than usual" on after [`SLOW_LAUNCH`].
    _slow: Option<Task<()>>,
}

impl EventEmitter<LaunchEvent> for LaunchScreen {}

impl LaunchScreen {
    #[must_use]
    pub fn new(cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut view = Self {
            launch: Launch::default(),
            root: cx.focus_handle(),
            retry: stop(cx),
            offline: stop(cx),
            details: stop(cx),
            mark: cx.new(|_| LaunchMark {
                fade: Presence::new(),
            }),
            details_open: false,
            _slow: None,
        };
        view.arm(cx);
        view
    }

    /// The steps so far.
    #[must_use]
    pub const fn launch(&self) -> &Launch {
        &self.launch
    }

    /// `step` started.
    pub fn begin(&mut self, step: Step, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.launch.begin(step, now);
        cx.notify();
    }

    /// `step` is done.
    pub fn finish(&mut self, step: Step, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.launch.finish(step, now);
        cx.notify();
    }

    /// Try again: the wait for "Taking longer than usual" starts over.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.launch.retry();
        self.arm(cx);
        cx.notify();
    }

    /// "Details" or "Fewer details": opens or shuts the details.
    pub fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details_open = !self.details_open;
        cx.notify();
    }

    /// The "Details" row: what happened so far, a line per step.
    fn details_row(&self, cx: &mut Context<Self>) -> ExpandableRow {
        let now = cx.background_executor().now();
        let lines = self
            .launch
            .details(now)
            .into_iter()
            .enumerate()
            .map(|(i, line)| mono(line).readable(("launch-detail", i)).into_any_element());
        expandable_row("launch-details", "Details")
            .fewer("Fewer details")
            .expanded(self.details_open)
            .focusable(&self.details)
            .on_click(cx.listener(|view, _, _, cx| view.toggle_details(cx)))
            .children(lines)
    }

    /// The app is ready: no more waiting, and the log says how long it took.
    pub fn leave(&mut self) {
        self._slow = None;
        log::info!("{}", self.launch.summary());
    }

    fn arm(&mut self, cx: &mut Context<Self>) {
        self._slow = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW_LAUNCH).await;
            let _ = this.update(cx, |view, cx| {
                // Focus stays where it is (Tab reaches Try again); screen readers hear it.
                if view.launch.turn_slow() {
                    cx.notify();
                }
            });
        }));
    }
}

impl Focusable for LaunchScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for LaunchScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (apart, near, bg) = (theme.space.s6, theme.space.s3, theme.colors.bg_app);
        let width = theme.size.dialog_sm;
        let status = self
            .launch
            .current()
            .map(|step| spinner("launch-status", step.status()));
        let slow = self.launch.is_slow().then(|| {
            let actions = div()
                .flex()
                .gap(near)
                .child(
                    button("launch-retry", "Try again")
                        .variant(ButtonStyle::Secondary)
                        .icon(Icon::Refresh)
                        .focusable(&self.retry)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LaunchEvent::Retry))),
                )
                .child(
                    button("launch-offline", "Work offline")
                        .variant(ButtonStyle::Ghost)
                        .focusable(&self.offline)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LaunchEvent::WorkOffline))),
                );
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(near)
                .child(
                    live_line("launch-slow", Tone::Neutral, "Taking longer than usual.")
                        .without_icon(),
                )
                .child(actions)
                .child(div().w_full().max_w(width).child(self.details_row(cx)))
        });
        // The mark is centred and stays where it is: what the launch is doing hangs under it,
        // so "Taking longer than usual" appearing never moves it (§9.5, §7.3 row 69). The two
        // halves either side grow alike, so the gap above the status sits inside the lower
        // one (padding on the half itself would grow it by that much more).
        let under = div().flex_1().w_full().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(apart)
                .pt(apart)
                .children(status)
                .children(slow),
        );
        div()
            .id("launch")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(bg)
            .child(div().flex_1())
            .child(self.mark.clone())
            .child(under)
    }
}

/// The Kizuna mark (§8.1), above what the launch is doing: a leaf view holding the mark's
/// fade, made when the screen opens, so the mark fades in once and drawing the screen again
/// (a step, "Taking longer than usual") never replays it.
struct LaunchMark {
    fade: Presence,
}

impl Render for LaunchMark {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        mark().fades_in(&self.fade)
    }
}
