//! Toasts: short messages in the window's bottom-right corner, over every
//! other overlay except tooltips.
//!
//! They never take focus and never interrupt: screen readers announce them
//! politely (errors assertively). They close by themselves after 5 s,
//! paused while the pointer or keyboard focus is on them; errors stay until
//! dismissed. Their action and close buttons come last in the Tab order. At
//! most three show at once (the oldest gives way).

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Anchor, Animation, AnimationExt, App, Context, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    accesskit, anchored, deferred, div, point, prelude::FluentBuilder as _, px,
};

use super::TOASTS;
use crate::button::{ButtonStyle, button, icon_button};
use crate::icon::Icon;
use crate::motion;
use crate::theme::ActiveTheme;
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};

/// How long a toast stays (unless it is an error, or paused).
pub const AUTO_DISMISS: Duration = Duration::from_secs(5);
/// After the pointer or focus leaves a paused toast, it stays this long.
const AFTER_PAUSE: Duration = Duration::from_secs(2);
/// Most toasts shown at once.
pub const MAX_SHOWN: usize = 3;

/// How long a closing toast takes to fade out ("fast in, gentle out").
fn exit() -> Duration {
    motion::exit_duration(motion::BASE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Info,
    Success,
    /// Stays until dismissed and is announced assertively.
    Error,
}

pub type ToastAction = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct Toast {
    pub message: SharedString,
    pub tone: Tone,
    action: Option<(SharedString, ToastAction)>,
}

impl Toast {
    #[must_use]
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            tone: Tone::Info,
            action: None,
        }
    }

    #[must_use]
    pub fn success(message: impl Into<SharedString>) -> Self {
        Self {
            tone: Tone::Success,
            ..Self::new(message)
        }
    }

    #[must_use]
    pub fn error(message: impl Into<SharedString>) -> Self {
        Self {
            tone: Tone::Error,
            ..Self::new(message)
        }
    }

    /// A button on the toast (it closes the toast too).
    #[must_use]
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(run)));
        self
    }
}

struct Shown {
    id: usize,
    toast: Toast,
    action: FocusHandle,
    close: FocusHandle,
    /// When it closes by itself (`None`: never, an error).
    until: Option<Instant>,
    hovered: bool,
    /// Closing since then: it fades out and takes no clicks.
    leaving: Option<Instant>,
}

/// A window's toasts. Render it as the root view's last child.
#[derive(Default)]
pub struct Toaster {
    shown: Vec<Shown>,
    next: usize,
    timer: Option<Task<()>>,
    /// Removes toasts that finished fading out.
    sweep: Option<Task<()>>,
}

impl Toaster {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows `toast`; returns its id.
    pub fn push(&mut self, toast: Toast, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let id = self.next;
        self.next += 1;
        let now = cx.background_executor().now();
        let until = (toast.tone != Tone::Error).then(|| now + AUTO_DISMISS);
        self.shown.push(Shown {
            id,
            toast,
            action: cx.focus_handle().tab_stop(true),
            close: cx.focus_handle().tab_stop(true),
            until,
            hovered: false,
            leaving: None,
        });
        // The oldest give way.
        let staying: Vec<usize> = self
            .shown
            .iter()
            .filter(|s| s.leaving.is_none())
            .map(|s| s.id)
            .collect();
        for &old in staying.iter().take(staying.len().saturating_sub(MAX_SHOWN)) {
            self.leave(old, window, cx);
        }
        self.schedule(window, cx);
        cx.notify();
        id
    }

    /// Closes toast `id`: it fades out (at once under reduce motion).
    pub fn dismiss(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(id, window, cx);
    }

    fn leave(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            self.shown.retain(|s| s.id != id);
        } else {
            let now = cx.background_executor().now();
            let Some(s) = self.shown.iter_mut().find(|s| s.id == id) else {
                return;
            };
            if s.leaving.is_some() {
                return;
            }
            s.leaving = Some(now);
            s.until = None;
            self.sweep = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(exit()).await;
                this.update(cx, |t, cx| {
                    let now = cx.background_executor().now();
                    t.shown
                        .retain(|s| s.leaving.is_none_or(|at| now < at + exit()));
                    cx.notify();
                })
                .ok();
            }));
        }
        cx.notify();
    }

    /// What is shown, oldest first (not those fading out).
    #[must_use]
    pub fn messages(&self) -> Vec<(SharedString, Tone)> {
        self.shown
            .iter()
            .filter(|s| s.leaving.is_none())
            .map(|s| (s.toast.message.clone(), s.toast.tone))
            .collect()
    }

    /// Which toast control has focus: `"toast-action"` or `"toast-close"`.
    #[must_use]
    pub fn focused_name(&self, window: &Window) -> Option<&'static str> {
        self.shown.iter().find_map(|s| {
            if s.action.is_focused(window) {
                Some("toast-action")
            } else if s.close.is_focused(window) {
                Some("toast-close")
            } else {
                None
            }
        })
    }

    /// Wakes at the next toast's time to close it (or pause it).
    fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(next) = self.shown.iter().filter_map(|s| s.until).min() else {
            self.timer = None;
            return;
        };
        let wait = next.saturating_duration_since(cx.background_executor().now());
        self.timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update_in(cx, |t, window, cx| t.expire(window, cx))
                .ok();
        }));
    }

    fn expire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let mut done = Vec::new();
        for s in &mut self.shown {
            let Some(until) = s.until else {
                continue;
            };
            if until > now {
                continue;
            }
            // Paused while the pointer or keyboard focus is on it. Only
            // its buttons take focus: a click on the text must not pause it
            // for good.
            if s.hovered || s.action.is_focused(window) || s.close.is_focused(window) {
                s.until = Some(now + AFTER_PAUSE);
            } else {
                done.push(s.id);
            }
        }
        for id in done {
            self.leave(id, window, cx);
        }
        self.schedule(window, cx);
    }

    fn render_toast(&self, s: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let id = s.id;
        let leaving = s.leaving.is_some();
        let bar = match s.toast.tone {
            Tone::Info => c.accent_solid,
            Tone::Success => c.success,
            Tone::Error => c.danger,
        };
        let (role, live) = match s.toast.tone {
            Tone::Error => (Role::Alert, accesskit::Live::Assertive),
            _ => (Role::Status, accesskit::Live::Polite),
        };
        let action = s.toast.action.clone().map(|(label, run)| {
            button(
                ("toast-action", id),
                label,
                ButtonStyle::Ghost,
                &crate::overlay::tab_stop_unless(&s.action, leaving),
                &theme,
            )
            .text_color(c.accent_text)
            .when(!leaving, |b| {
                b.on_click(cx.listener(move |t, _, window, cx| {
                    run(window, cx);
                    t.dismiss(id, window, cx);
                }))
            })
        });
        let toast = div()
            .id(("toast", id))
            .debug_selector(move || format!("toast-{id}"))
            .role(role)
            .aria_label(s.toast.message.clone())
            .a11y_synthetic_children(move |b| b.parent_node().set_live(live))
            .when(!leaving, |d| {
                d.on_hover(cx.listener(move |t, &on: &bool, _, _| {
                    if let Some(s) = t.shown.iter_mut().find(|s| s.id == id) {
                        s.hovered = on;
                    }
                }))
                .occlude()
            })
            .relative()
            .flex()
            .w(px(360.0))
            .max_w_full()
            .overflow_hidden()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_strong)
            .bg(c.bg_overlay)
            .text_color(c.text_primary)
            .shadow(theme.shadow(Elevation::Overlay))
            // The tone bar, full height on the left.
            .child(div().flex_none().w(px(4.0)).bg(bar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .pl(px(space::S3))
                    .pr(px(space::S1))
                    .py(px(space::S1))
                    .child(
                        // Wraps instead of running out of the toast.
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(space::S1_5))
                            .type_style(&typography::BODY)
                            .child(s.toast.message.clone()),
                    )
                    .children(action.map(|a| a.flex_none()))
                    .child(
                        icon_button(
                            ("toast-close", id),
                            Icon::X,
                            "Dismiss notification",
                            &crate::overlay::tab_stop_unless(&s.close, leaving),
                            &theme,
                        )
                        .flex_none()
                        .when(!leaving, |b| {
                            b.on_click(cx.listener(move |t, _, window, cx| {
                                t.dismiss(id, window, cx);
                            }))
                        }),
                    ),
            );
        if leaving {
            // Fades with an 8-px drift back down, the way it came (§7.3).
            toast
                .with_animation(
                    ("toast-exit", id),
                    Animation::new(exit()).with_easing(motion::EASE_EXIT.easing()),
                    |d, t| d.opacity(1.0 - t).top(px(8.0 * t)),
                )
                .into_any_element()
        } else {
            // Rises into place and settles softly.
            toast
                .with_animation(
                    ("toast-enter", id),
                    motion::spring_curve(motion::SPRING_GENTLE),
                    |d, t| d.opacity(t.min(1.0)).top(px(16.0 * (1.0 - t))),
                )
                .into_any_element()
        }
    }
}

impl Render for Toaster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shown.is_empty() {
            return div().into_any_element();
        }
        let viewport = window.viewport_size();
        let margin = px(space::S4);
        let toasts: Vec<_> = self
            .shown
            .iter()
            .map(|s| self.render_toast(s, cx).into_any_element())
            .collect();
        deferred(
            anchored()
                .anchor(Anchor::BottomRight)
                .position(point(viewport.width - margin, viewport.height - margin))
                .child(
                    div()
                        .id("toasts")
                        .role(Role::Group)
                        .aria_label("Notifications")
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(space::S2))
                        .max_w(viewport.width - margin * 2.0)
                        .children(toasts),
                ),
        )
        .with_priority(TOASTS)
        .into_any_element()
    }
}
