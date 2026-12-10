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

mod card;
mod preview;
mod timer;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Empty, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, WeakFocusHandle, Window, deferred, div,
};

use super::{Kind, Layer, Place, Shown, Stage, TOASTS, TriggerBounds, tab_stop_unless};
use crate::ActiveTheme as _;
use crate::button::{ButtonStyle, IconButtonSize, button, icon_button};
use crate::focus;
use crate::icon::{Icon, IconColor};
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Presence, Spring, Wake};
use crate::theme::Tone;
use crate::traits::{Clickable as _, Sizable as _, Size};
use card::{Card, card};
use timer::Timer;

/// The most toasts shown at once.
const MOST: usize = 3;

/// What a toast is about: nothing in particular, or a status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ToastTone {
    /// The overlay surface, no bar, no icon.
    #[default]
    Neutral,
    Success,
    Warning,
    /// An error: it stays until dismissed, and is read out at once.
    Danger,
    Info,
}

impl ToastTone {
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
    ];

    /// Its status's colours (none when neutral).
    #[must_use]
    pub const fn tone(self) -> Option<Tone> {
        match self {
            Self::Neutral => None,
            Self::Success => Some(Tone::Success),
            Self::Warning => Some(Tone::Warning),
            Self::Danger => Some(Tone::Danger),
            Self::Info => Some(Tone::Info),
        }
    }

    /// Its icon, in its status's `-text` (none when neutral).
    #[must_use]
    pub const fn icon(self) -> Option<(Icon, IconColor)> {
        match self {
            Self::Neutral => None,
            Self::Success => Some((Icon::CircleCheck, IconColor::Success)),
            Self::Warning => Some((Icon::AlertTriangle, IconColor::Warning)),
            Self::Danger => Some((Icon::AlertCircle, IconColor::Danger)),
            Self::Info => Some((Icon::InfoCircle, IconColor::Info)),
        }
    }
}

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A toast to show. Build it with [`toast`]; show it with [`Toaster::push`].
#[derive(Clone)]
pub struct Toast {
    message: SharedString,
    tone: ToastTone,
    action: Option<(SharedString, Run)>,
    stays: Option<bool>,
}

/// A toast saying `message` (what happened, and what to do if anything: "Message deleted.").
#[must_use]
pub fn toast(message: impl Into<SharedString>) -> Toast {
    Toast {
        message: message.into(),
        tone: ToastTone::Neutral,
        action: None,
        stays: None,
    }
}

impl Toast {
    #[must_use]
    pub const fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Its one action ("Undo", "View"): pressing it runs `run` and dismisses the toast.
    #[must_use]
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(run)));
        self
    }

    /// Stays until dismissed (`true`), or leaves after `delay-toast` (`false`). By default
    /// errors stay and the rest leave.
    #[must_use]
    pub const fn stays(mut self, stays: bool) -> Self {
        self.stays = Some(stays);
        self
    }

    #[must_use]
    pub const fn message(&self) -> &SharedString {
        &self.message
    }

    const fn stays_put(&self) -> bool {
        match self.stays {
            Some(stays) => stays,
            None => matches!(self.tone, ToastTone::Danger),
        }
    }
}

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
    /// Its action's and its ×'s Tab stops.
    buttons: [FocusHandle; 2],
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
        ];
        focus::name_with(&buttons[0], || format!("toast:action-{}", id.0), cx);
        focus::name_with(&buttons[1], || format!("toast:close-{}", id.0), cx);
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
    fn card(&self, entry: &Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, leaving) = (entry.id, !entry.open);
        let on_tone = entry.toast.tone != ToastTone::Neutral;
        let action = entry.toast.action.clone().map(|(label, run)| {
            let this = cx.weak_entity();
            button(("toast-action", id.0), label)
                .variant(ButtonStyle::Soft)
                .size(Size::Small)
                .on_tone(on_tone)
                .focusable(&tab_stop_unless(&entry.buttons[0], leaving))
                .on_click(move |_, window, cx| {
                    // Outside the toaster's update: the action may push another toast.
                    run(window, cx);
                    this.update(cx, |t, cx| t.dismiss(id, cx)).ok();
                })
                .into_any_element()
        });
        let close = icon_button(("toast-close", id.0), Icon::X, "Dismiss")
            .box_size(IconButtonSize::Tool)
            .focusable(&tab_stop_unless(&entry.buttons[1], leaving))
            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.dismiss(id, cx)))
            .into_any_element();
        let theme = Arc::clone(cx.theme());
        let el = card(
            Card {
                id: ("toast", id.0).into(),
                message: entry.toast.message.clone(),
                tone: entry.toast.tone,
                action,
                close,
                live: true,
            },
            &theme,
        );
        el.debug_selector(move || format!("toast-{}", id.0))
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
            let card = self.card(&self.entries[i], cx);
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
