//! Toasts (docs/04 §9.9 *Toast*, §7.3 rows 12–13): short notes about what just happened, in a
//! stack at the window's bottom right, `space-4` from its edges, `space-2` apart, newest at the
//! bottom, `layout-toast-width` wide. Each rises `move-toast` as it fades in and fades out
//! where it is; the ones above spring (`spring-settle`) to their new places as the stack
//! changes. At most three: the oldest gives way.
//!
//! One [`Toaster`] per window draws them all, over every overlay but tooltips
//! ([`Toaster::layer`]). It never takes focus; its buttons come last in the Tab order. A toast
//! leaves after `delay-toast`, paused while the pointer is on it or one of its buttons has
//! focus (and `delay-toast-resume` more once both have left); errors stay until dismissed.
//! Screen readers hear each as it arrives: politely, an error at once.
//!
//! A toast may stand for a message from someone (the in-app notification, §9.11): a title and
//! the sender's picture over two lines of their words, two buttons under them, and a press on
//! the words opens it. Esc dismisses the toast with focus in it.

mod card;
mod content;
mod preview;
mod timer;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Div, Empty, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Stateful, StatefulInteractiveElement as _,
    Styled as _, WeakFocusHandle, Window, deferred, div,
};

use super::{Kind, Layer, Place, Shown, Stage, TOASTS, TriggerBounds, tab_stop_unless};
use crate::ActiveTheme as _;
use crate::Dismiss;
use crate::button::{ButtonStyle, IconButtonSize, button, icon_button};
use crate::focus;
use crate::icon::Icon;
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Presence, Spring, Wake};
use crate::traits::{Clickable as _, Sizable as _, Size};
use card::{Card, Say, card};
use content::Run;
pub use content::{Toast, ToastTone, toast};
use timer::Timer;

/// The most toasts shown at once.
const MOST: usize = 3;

/// A toast's handle, to dismiss it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

/// One toast in the stack.
struct Entry {
    id: ToastId,
    toast: Toast,
    open: bool,
    presence: Presence,
    /// How far above the stack's bottom it sits, springing as the stack changes.
    lift: Spring,
    bounds: TriggerBounds,
    timer: Timer,
    hovered: bool,
    /// Its second action's, its action's and its ×'s Tab stops, in Tab order.
    buttons: [FocusHandle; 3],
}

impl Entry {
    fn has_focus(&self, window: &Window) -> bool {
        self.buttons.iter().any(|f| f.is_focused(window))
    }
}

/// The window's toasts. Make one per window, keep its entity, and draw [`Toaster::layer`] as
/// the window root's last child.
pub struct Toaster {
    entries: Vec<Entry>,
    next: u64,
    shown: Shown,
    container: FocusHandle,
    /// Where focus goes when a toast that has it leaves.
    fallback: WeakFocusHandle,
    wake: Wake,
    /// How much of the window's bottom to keep clear ([`Toaster::keep_clear`]).
    clear: Pixels,
}

impl Toaster {
    /// The toaster of a window whose root (or main pane) is `fallback`.
    pub fn new(fallback: &FocusHandle, cx: &mut Context<Self>) -> Self {
        Self {
            entries: Vec::new(),
            next: 0,
            shown: Shown::new(),
            container: cx.focus_handle(),
            fallback: fallback.downgrade(),
            wake: Wake::new(),
            clear: Pixels::ZERO,
        }
    }

    /// Stacks the toasts from `bottom` up (the status bar's and the composer's height), so
    /// none covers what is being typed. Set as the window draws, before [`Toaster::layer`].
    pub fn keep_clear(&mut self, bottom: Pixels, cx: &mut Context<Self>) {
        if self.clear != bottom {
            self.clear = bottom;
            if !self.entries.is_empty() {
                cx.notify();
            }
        }
    }

    /// The toaster at its place in the stack: over every overlay but tooltips.
    #[must_use]
    pub fn layer(this: &Entity<Self>) -> AnyElement {
        deferred(this.clone())
            .with_priority(TOASTS)
            .into_any_element()
    }

    /// Shows `toast` at the bottom of the stack; the oldest gives way past three.
    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) -> ToastId {
        let now = cx.background_executor().now();
        let delay = cx.theme().motion.delay.toast;
        let id = ToastId(self.next);
        self.next += 1;
        let timer = Timer::start(now, delay, toast.stays_put());
        let buttons = [
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
        ];
        focus::name_with(&buttons[0], || format!("toast:other-{}", id.0), cx);
        focus::name_with(&buttons[1], || format!("toast:action-{}", id.0), cx);
        focus::name_with(&buttons[2], || format!("toast:close-{}", id.0), cx);
        self.entries.push(Entry {
            id,
            toast,
            open: true,
            presence: Presence::new(),
            lift: Spring::new(),
            bounds: TriggerBounds::new(),
            timer,
            hovered: false,
            buttons,
        });
        let open: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].open)
            .collect();
        for &i in open.iter().take(open.len().saturating_sub(MOST)) {
            self.entries[i].open = false;
        }
        cx.notify();
        id
    }

    /// Dismisses toast `id`: it fades out where it is.
    pub fn dismiss(&mut self, id: ToastId, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.open = false;
            cx.notify();
        }
    }

    /// How many toasts are showing (not leaving).
    #[must_use]
    pub fn showing(&self) -> usize {
        self.entries.iter().filter(|e| e.open).count()
    }

    /// Runs the timers at this render, wakes for the next, and moves focus out of a toast
    /// that is leaving.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let resume = cx.theme().motion.delay.toast_resume;
        let mut rescue = false;
        for entry in &mut self.entries {
            let hold = entry.hovered || entry.has_focus(window);
            if entry.open && entry.timer.step(now, hold, resume) {
                entry.open = false;
            }
            rescue |= !entry.open && entry.has_focus(window);
        }
        let next = self
            .entries
            .iter()
            .filter(|e| e.open)
            .filter_map(|e| e.timer.deadline())
            .min();
        if let Some(next) = next {
            self.wake.at(next, window, cx);
        }
        if rescue && let Some(fallback) = self.fallback.upgrade() {
            window.focus(&fallback, cx);
        }
    }

    /// Toast `entry`'s card, live.
    fn card(&self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, leaving) = (entry.id, !entry.open);
        let on_tone = entry.toast.tone != ToastTone::Neutral;
        let act = |what: &'static str, style, focus: &FocusHandle, (label, run): (_, Run)| {
            let this = cx.weak_entity();
            button((what, id.0), label)
                .variant(style)
                .size(Size::Small)
                .on_tone(on_tone)
                .focusable(&tab_stop_unless(focus, leaving))
                .on_click(move |_, window, cx| {
                    // Outside the toaster's update: the action may push another toast.
                    run(window, cx);
                    this.update(cx, |t, cx| t.dismiss(id, cx)).ok();
                })
                .into_any_element()
        };
        let [other_stop, action_stop, close_stop] = &entry.buttons;
        let other = entry.toast.other.clone();
        let other = other.map(|o| act("toast-other", ButtonStyle::Ghost, other_stop, o));
        let action = entry.toast.action.clone();
        let action = action.map(|a| act("toast-action", ButtonStyle::Soft, action_stop, a));
        let close = icon_button(("toast-close", id.0), Icon::X, "Dismiss")
            .box_size(IconButtonSize::Tool)
            .focusable(&tab_stop_unless(close_stop, leaving))
            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.dismiss(id, cx)))
            .into_any_element();
        let theme = Arc::clone(cx.theme());
        let open = entry.toast.open.clone().filter(|_| !leaving).map(|run| {
            let this = cx.weak_entity();
            let pressed: Run = Rc::new(move |window, cx| {
                run(window, cx);
                this.update(cx, |t, cx| t.dismiss(id, cx)).ok();
            });
            pressed
        });
        let leading = entry.toast.leading.clone().map(|draw| draw(window, cx));
        let el = card(
            Card {
                id: ("toast", id.0).into(),
                say: Say {
                    title: entry.toast.title.clone(),
                    message: entry.toast.message.clone(),
                    leading,
                    open,
                },
                tone: entry.toast.tone,
                other,
                action,
                close,
                live: true,
            },
            &theme,
        );
        el.debug_selector(move || format!("toast-{}", id.0))
            // Esc, with focus on one of its buttons.
            .on_action(cx.listener(move |t, _: &Dismiss, _, cx| t.dismiss(id, cx)))
            .on_hover(cx.listener(move |t, on: &bool, _, cx| {
                if let Some(entry) = t.entries.iter_mut().find(|e| e.id == id) {
                    entry.hovered = *on;
                    cx.notify();
                }
            }))
            .child(entry.bounds.track())
            .children(leaving.then(Shown::cover))
    }
}

impl Render for Toaster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(window, cx);
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::toast(&theme.motion);
        let mut samples = Vec::with_capacity(self.entries.len());
        let mut kept = Vec::with_capacity(self.entries.len());
        for entry in self.entries.drain(..) {
            let sample = entry
                .presence
                .sample(entry.open, &entrance.presence, window, cx);
            if sample.should_render() {
                samples.push(sample);
                kept.push(entry);
            }
        }
        self.entries = kept;
        if self.entries.is_empty() {
            return Empty.into_any_element();
        }
        // Each sits above the newer ones under it (as measured last frame), `space-2` apart; one
        // not yet measured (just pushed) is placed again next frame, once it has been.
        if self
            .entries
            .iter()
            .any(|e| e.bounds.get().size.height <= Pixels::ZERO)
        {
            window.request_animation_frame();
        }
        let gap = theme.space.s2;
        let mut lifts = vec![Pixels::ZERO; self.entries.len()];
        let mut below = Pixels::ZERO;
        for (i, entry) in self.entries.iter().enumerate().rev() {
            lifts[i] = below;
            let height = entry.bounds.get().size.height;
            if height > Pixels::ZERO {
                below += height + gap;
            }
        }
        let policy = choreography::sprung(&theme.motion, Sprung::ToastGap);
        let mut cards = Vec::with_capacity(self.entries.len());
        for (i, sample) in samples.iter().enumerate() {
            let lift = self.entries[i].lift.sample(lifts[i], &policy, window, cx);
            let rise = entrance
                .travel
                .map_or(Pixels::ZERO, |travel| travel.offset(sample).y);
            let card = self.card(&self.entries[i], window, cx);
            cards.push(
                card.absolute()
                    .left_0()
                    .right_0()
                    .bottom(lift - rise)
                    .opacity(sample.opacity()),
            );
        }
        let margin = theme.layout.toast_window_margin;
        let stack = div()
            .relative()
            .w(theme.layout.toast_width)
            .max_w(window.viewport_size().width - margin * 2.)
            .h((below - gap).max(Pixels::ZERO))
            .mb(self.clear)
            .children(cards);
        Layer::new(
            "toasts",
            Kind::Toast,
            &self.shown,
            &self.container,
            Rc::new(|_, _| {}),
        )
        .place(Place::Corner)
        .child(stack)
        .render(&Stage::still(), window, cx)
    }
}
