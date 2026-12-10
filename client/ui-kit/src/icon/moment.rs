//! An icon that moves at a moment (docs/04 §8.6): its own small leaf view, so a moment
//! re-renders only it and the thin views above it (GPUI dirties every ancestor of a notified
//! view), while content beside it in cached views is reused (Leaf cost, §7.4). Keep the views
//! above it thin and uncached, with the heavy content in cached children beside the icon: a
//! cached view that re-renders re-renders every cached view inside it. The moment's state is a
//! caller-owned [`MomentPlayer`], kept with the row's or view's data: a row that scrolls out
//! and back shows the moment's end, never a replay, and nothing moves on first appearance.
//!
//! Every movement is a transformation of the SVG (scale, rotation, translation, alpha), set
//! from the player's sample each frame. Under reduce motion a moment that moves (send, inbox,
//! bell) tints to `accent-text` instead, and the others are drawn at their end at once
//! ([`crate::motion::icon`]). One moment per icon at a time: a trigger while one plays is
//! ignored, except where the icon carries state (a chevron, a check, the active set), which
//! jumps to its end and plays from there (§8.7).

use std::time::{Duration, Instant};

use gpui::{App, Context, InteractiveElement as _, IntoElement, Render, Styled as _, Task, Window};

use super::element::glyph;
use super::{Icon, IconColor, IconSize};
use crate::ActiveTheme as _;
use crate::motion::MomentPlayer;
use crate::motion::icon::{Moment, Pose, ReducedMoment};
use crate::theme::over;
use crate::traits::{Sizable, Size};

/// An icon in a leaf view of its own, playing §8.6's moments. Create it with `cx.new`, keep the
/// [`MomentPlayer`] with your data, and call its moments (`sent`, `copied`, …) from the event
/// that caused them.
pub struct IconMoment {
    /// The glyph at rest (copy, bell, pin…).
    icon: Icon,
    /// The glyph drawn now: `check` while copied, `bell-off` while muted.
    shown: Icon,
    size: IconSize,
    color: IconColor,
    /// The colour while the pointer is on the control around it (its press group), if it
    /// changes then: an icon button's `text-primary` (§8.3).
    hover: Option<IconColor>,
    /// The colour while copied (`success-text`).
    tone: Option<IconColor>,
    active: bool,
    /// Drawn at rest without sampling the player: a swap that happens at once (unpinned,
    /// muted).
    still: bool,
    player: MomentPlayer,
    /// One moment at a time (§8.7): until when the last one plays.
    busy_until: Option<Instant>,
    /// The inbox dips at most once per `icon-quiet`.
    quiet_until: Option<Instant>,
    /// The copied check's swap back after `delay-copied`.
    swap_back: Option<Task<()>>,
}

impl IconMoment {
    /// `icon` at `size-icon-md` in `text-secondary`, moving as `player` says.
    #[must_use]
    pub fn new(icon: Icon, player: MomentPlayer) -> Self {
        Self {
            icon,
            shown: icon,
            size: IconSize::default(),
            color: IconColor::default(),
            hover: None,
            tone: None,
            active: false,
            still: false,
            player,
            busy_until: None,
            quiet_until: None,
            swap_back: None,
        }
    }

    /// Drawn at `size`.
    #[must_use]
    pub const fn icon_size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// Painted in `color`.
    #[must_use]
    pub const fn color(mut self, color: IconColor) -> Self {
        self.color = color;
        self
    }

    /// Starts on (pinned, saved), in the fill weight, without playing.
    #[must_use]
    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Starts muted: a `bell` drawn as `bell-off`.
    #[must_use]
    pub const fn muted(mut self, muted: bool) -> Self {
        if muted && matches!(self.icon, Icon::Bell) {
            self.shown = Icon::BellOff;
            self.still = true;
        }
        self
    }

    /// The player its moments play on (the caller's).
    #[must_use]
    pub const fn player(&self) -> &MomentPlayer {
        &self.player
    }

    /// The glyph drawn now.
    #[must_use]
    pub const fn shown(&self) -> Icon {
        self.shown
    }

    /// Whether it is on (pinned, saved).
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Repaints it in `color` (hover changes an icon's colour at once, §8.3).
    pub fn set_color(&mut self, color: IconColor, cx: &mut Context<Self>) {
        if self.color != color {
            self.color = color;
            cx.notify();
        }
    }

    /// Repaints it in `hover` while the pointer is on the control around it (the press core's
    /// group), as a still icon inside a control does ([`crate::press::follow`]). A control that
    /// holds a moment keeps this in step with its look.
    pub fn set_hover(&mut self, hover: Option<IconColor>, cx: &mut Context<Self>) {
        if self.hover != hover {
            self.hover = hover;
            cx.notify();
        }
    }

    /// Draws `icon` from now on, at rest and in its moments: a checkbox's mark turning from
    /// `minus` (mixed) to `check` (§9.2). The pose it is in stays.
    pub fn set_glyph(&mut self, icon: Icon, cx: &mut Context<Self>) {
        if self.icon != icon || self.shown != icon {
            self.icon = icon;
            self.shown = icon;
            cx.notify();
        }
    }

    /// You sent and the composer took it: the plane nudges along its heading and back.
    pub fn sent(&mut self, cx: &mut Context<Self>) {
        self.play_once(Moment::Send, cx);
    }

    /// A mention or a reply to you reached the inbox: the tray dips, at most once per
    /// `icon-quiet` (the caller checks focus, visibility, mutes and do not disturb).
    pub fn landed(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self.quiet_until.is_some_and(|until| now < until) {
            return;
        }
        if self.play_once(Moment::Inbox, cx) {
            let quiet = cx.theme().motion.delay.icon_quiet;
            self.quiet_until = now.checked_add(quiet);
        }
    }

    /// A `bell`'s notifications turned off (swapped to `bell-off` at once: going quiet is
    /// quiet) or back on (the bell, swinging about where it hangs).
    pub fn set_muted(&mut self, muted: bool, cx: &mut Context<Self>) {
        if !matches!(self.icon, Icon::Bell) {
            return;
        }
        if muted {
            self.shown = Icon::BellOff;
            self.still = true;
            cx.notify();
        } else if self.shown == Icon::BellOff {
            self.shown = Icon::Bell;
            self.still = false;
            let size = self.size.of(cx.theme());
            if !self.play_once(Moment::bell(size), cx) {
                cx.notify();
            }
        }
    }

    /// A check ticked (it grows in) or unticked (it fades out where it is).
    pub fn set_checked(&mut self, checked: bool, cx: &mut Context<Self>) {
        let moment = if checked {
            Moment::Check
        } else {
            Moment::Uncheck
        };
        self.play_state(moment, cx);
    }

    /// A disclosure collapsed (turned by `icon-turn`) or expanded; toggled mid-turn, it jumps
    /// to the end and turns back from there.
    pub fn set_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.play_state(
            Moment::Chevron {
                collapse: collapsed,
            },
            cx,
        );
    }

    /// Pinned or saved (the fill glyph presses in; the pin turns as well), or not any more
    /// (the outline, at once).
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if active {
            self.still = false;
            let turn = matches!(self.icon, Icon::Pin);
            self.play_state(Moment::Press { turn }, cx);
        } else {
            self.still = true;
            cx.notify();
        }
    }

    /// A copy succeeded: `copy` swaps to a `check` in `success-text` that grows in, and back to
    /// `copy` at once after `delay-copied` (the timer runs under reduce motion too). Another
    /// copy meanwhile holds the check longer. "Copied" is the caller's, for the live region.
    pub fn copied(&mut self, cx: &mut Context<Self>) {
        if self.shown != Icon::Check {
            self.shown = Icon::Check;
            self.tone = Some(IconColor::Success);
            self.still = false;
            self.play_state(Moment::Check, cx);
        }
        let hold = cx.theme().motion.delay.copied;
        self.swap_back = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            this.update(cx, |moment, cx| {
                moment.shown = moment.icon;
                moment.tone = None;
                moment.swap_back = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Plays a moment that only decorates (send, inbox, the bell's swing): ignored while one
    /// plays. Whether it started.
    fn play_once(&mut self, moment: Moment, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        if self.busy_until.is_some_and(|until| now < until) {
            return false;
        }
        self.busy_until = now.checked_add(busy_for(moment, cx));
        self.player.play(moment);
        cx.notify();
        true
    }

    /// Plays a moment that carries state (check, chevron, press): always, from where the last
    /// one ended.
    fn play_state(&mut self, moment: Moment, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.busy_until = now.checked_add(busy_for(moment, cx));
        self.player.play(moment);
        cx.notify();
    }
}

/// How long a play keeps the icon busy: the moment, or under reduce motion its tint (in, held,
/// out) where it tints.
fn busy_for(moment: Moment, cx: &App) -> Duration {
    let m = &cx.theme().motion;
    if cx.reduce_motion() && moment.under_reduce() == ReducedMoment::Tint {
        m.icon
            .duration_tint
            .saturating_add(m.icon.duration_tint_hold)
            .saturating_add(m.icon.duration_tint)
    } else {
        moment.length(m)
    }
}

impl Sizable for IconMoment {
    fn size(mut self, size: Size) -> Self {
        self.size = size.into();
        self
    }
}

impl Render for IconMoment {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = (!self.still).then(|| self.player.sample(window, cx));
        draw(self, frame.map(|f| (f.pose, f.tint)), cx)
    }
}

/// The glyph posed by the sample (`None`: at rest), with the reduced tint mixed in.
fn draw(moment: &IconMoment, sample: Option<(Pose, f32)>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (pose, tint) = sample.unwrap_or((Pose::REST, 0.0));
    let base = moment.tone.unwrap_or(moment.color).of(theme);
    let color = if tint > 0.0 {
        over(Some(base), theme.colors.accent_text.opacity(tint))
    } else {
        base
    };
    let size = moment.size.of(theme);
    let glyph = glyph(moment.shown, moment.active, size, color, pose, theme);
    // The copied check keeps its tone, and the reduced tint its accent, under the pointer.
    match moment
        .hover
        .filter(|_| moment.tone.is_none() && tint <= 0.0)
    {
        Some(hover) => {
            let hover = hover.of(theme);
            glyph.group_hover(crate::press::GROUP, move |s| s.text_color(hover))
        }
        None => glyph,
    }
}
