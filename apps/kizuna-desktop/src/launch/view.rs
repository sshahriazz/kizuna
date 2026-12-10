//! The launch screen as it draws (docs/04 §9.5 *Launch screen*): centred on `bg-app`, what it is
//! doing beside the `loader` (the kit's spinner, shown only after `delay-pending`); after
//! [`SLOW_LAUNCH`], "Taking longer than usual." with Try again and Work offline, and the
//! expandable "Details" row ("Fewer details" while open) whose well lists what happened in
//! `code`.
//!
//! The Kizuna mark (§8.1) goes above the status, in one slot ([`mark`]). Until K24 fills it
//! the slot draws nothing and takes no space (F-S1).

use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Task, Window, div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::expandable::{ExpandableRow, expandable_row};
use kizuna_ui_kit::icon::Icon;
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
        div()
            .id("launch")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(apart)
            .bg(bg)
            .children(mark())
            .children(status)
            .children(slow)
    }
}

/// The Kizuna mark (§8.1), above what the launch is doing: the one slot for it. K24 puts the
/// kit's mark here (F-S1); until then nothing is drawn and no space is taken.
fn mark() -> Option<AnyElement> {
    None
}
