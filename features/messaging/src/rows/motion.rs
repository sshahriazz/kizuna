//! A row's motion (docs/04 §7.3 rows 22, 25–30, 51–56 and 61; §8.6 `check`; §8.8.3), owned by
//! the row's view and kept with it (§7.1 rule 9): a row scrolled out and back, or drawn for the
//! first time, shows where things stand and never replays a moment.
//!
//! - **The fresh tint** (rows 25, 27, 30): your message on its way holds `accent-subtle` (or,
//!   where the identity has a `line-sent` edge, that edge in `accent-solid`); once it is sent,
//!   and its fade-in has ended, it settles to the surface (`duration-settle`). A message that
//!   came in at the bottom fades in tinted and settles the same way, unless another came less
//!   than `arrival-tint-quiet` before it. Under reduce motion none is shown (a tint that only
//!   decorates).
//! - **Failed and Try again** (rows 28, 29): the fill turns to `danger-bg` and back over
//!   `duration-small`; at once under reduce motion.
//! - **"Sending…"** (row 26) shows only once the message has been on its way `delay-pending`,
//!   fading in over `duration-micro` (at once under reduce motion).
//! - **The sent check** grows in as the server takes it (§8.6 `check`, riding on the row).
//! - **Jumped to** (row 22): `bg-highlight`, settling; under reduce motion held for a moment.
//! - **Reactions**: each chip's [`ReactionMotion`], kept by emoji: a new one fades in, yours
//!   pops and bursts, a chip at 0 fades out before it goes (rows 51–56), and the emoji plays at
//!   §8.8.3's moments (row 61).
//! - **Jumbo emoji** play once as the message arrives live at the bottom or as you send it, and
//!   loop while the pointer rests on one.
//!
//! A change made while the row isn't drawn (scrolled away, or in the model's window but off
//! screen) is taken settled: the row shows where things stand when it comes back, with nothing
//! played (§7.4).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui::{App, SharedString, Window};
use kizuna_client_view::channel::SendState;
use kizuna_ui_kit::emoji::{Cause, Playback, ReactionMotion};
use kizuna_ui_kit::motion::icon::Moment;
use kizuna_ui_kit::motion::{
    Cost, MomentPlayer, Presence, Tint, TintKind, Transition, Wake, choreography,
};
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::theme::Motion;

use super::cache::{PreparedChip, PreparedMessage};

/// How a row came to be drawn: arrived at the bottom while the reader was there (yours or
/// someone else's), or simply there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    pub at: Instant,
    pub yours: bool,
    /// It fades in with the fresh tint (not when another arrived just before it).
    pub tinted: bool,
    /// Not drawn by then, it is simply there when it is (the list's own arrival window).
    pub until: Instant,
}

/// What a message's motion reads of it.
#[derive(Clone, Copy)]
pub struct Shape<'a> {
    pub state: &'a SendState,
    pub chips: &'a [PreparedChip],
    /// How many jumbo emoji it shows.
    pub jumbo: usize,
}

impl<'a> Shape<'a> {
    pub fn of(m: &'a PreparedMessage) -> Self {
        Self {
            state: &m.row.state,
            chips: m.reactions.as_ref().map_or(&[], |bar| &bar.chips),
            jumbo: m.body.as_ref().map_or(0, |(_, jumbo)| jumbo.len()),
        }
    }
}

/// Where a message stands for its motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Yours on its way (sending, queued, held).
    Pending,
    Failed,
    /// Sent (yours) or posted (someone else's).
    Done,
}

impl Stage {
    const fn of(state: &SendState) -> Self {
        match state {
            SendState::Sending | SendState::Queued | SendState::Held => Self::Pending,
            SendState::Failed { .. } | SendState::Rejected { .. } => Self::Failed,
            SendState::Posted | SendState::Sent => Self::Done,
        }
    }
}

/// One reaction chip's motion, kept by emoji, with the chip as last drawn (a chip at 0 still
/// draws while it fades out).
pub struct ChipMotion {
    pub motion: ReactionMotion,
    pub chip: PreparedChip,
    /// Gone from the message since then: drawn at 0 until its fade-out ends.
    pub left: Option<Instant>,
}

impl ChipMotion {
    /// Gone from the message, fading out.
    pub const fn leaving(&self) -> bool {
        self.left.is_some()
    }
}

/// How long a chip takes to fade out (`row_item`'s exit).
fn exit(m: &Motion) -> Duration {
    let exit = choreography::row_item(m).presence.exit;
    exit.delay + exit.duration
}

/// The motion of one row (a message's; other rows have none).
pub struct RowMotion {
    fresh: Tint,
    /// The fresh tint is held, and settles from this time (its fade-in's end), once the message
    /// is sent or has arrived.
    settle_at: Cell<Option<Instant>>,
    jump: Tint,
    /// 1: the failed fill.
    failed: Transition<f32>,
    /// On its way since (row 26's wait), while it is.
    sending_since: Cell<Option<Instant>>,
    note: Presence,
    wake: Wake,
    check: RefCell<MomentPlayer>,
    stage: Cell<Stage>,
    chips: RefCell<Vec<ChipMotion>>,
    /// Emoji you just reacted with on this message: their chip pops when the model shows it.
    yours: RefCell<HashSet<SharedString>>,
    jumbo: Vec<Playback>,
}

impl RowMotion {
    /// The motion of a message (`shape`) as first drawn: nothing moves, unless it `arrived`
    /// just now.
    pub fn new(shape: Shape<'_>, arrived: Option<Arrival>, now: Instant) -> Self {
        let stage = Stage::of(shape.state);
        let fresh = Tint::new();
        let settle_at = Cell::new(None);
        if stage == Stage::Pending || arrived.is_some_and(|a| a.tinted) {
            fresh.hold();
        }
        if let Some(arrival) = arrived.filter(|a| a.tinted && (!a.yours || stage == Stage::Done)) {
            // Someone else's (or yours, already sent): it settles once its fade-in ends.
            settle_at.set(Some(arrival.at));
        }
        let jumbo: Vec<Playback> = (0..shape.jumbo).map(|_| Playback::new()).collect();
        if let Some(arrival) = arrived {
            let cause = if arrival.yours {
                Cause::Mine
            } else {
                Cause::Others
            };
            for playback in &jumbo {
                playback.play(cause, now);
            }
        }
        let chips = shape
            .chips
            .iter()
            .map(|chip| ChipMotion {
                motion: ReactionMotion::settled(),
                chip: chip.clone(),
                left: None,
            })
            .collect();
        Self {
            fresh,
            settle_at,
            jump: Tint::new(),
            failed: Transition::new(),
            sending_since: Cell::new((stage == Stage::Pending).then_some(now)),
            note: Presence::settled(),
            wake: Wake::new(),
            check: RefCell::new(MomentPlayer::new()),
            stage: Cell::new(stage),
            chips: RefCell::new(chips),
            yours: RefCell::default(),
            jumbo,
        }
    }

    /// The message changed (`shape`, as it is now): its delivery and its reactions move, if the
    /// row drew last time the list did (`live`); otherwise each takes its end state at once.
    pub fn changed(&self, shape: Shape<'_>, now: Instant, live: bool) {
        let stage = Stage::of(shape.state);
        let was = self.stage.replace(stage);
        if stage != was {
            match stage {
                Stage::Done if was == Stage::Pending && live => {
                    // Sent: the check grows in and the tint settles once its fade-in is over.
                    self.check.borrow().play(Moment::Check);
                    if self.settle_at.get().is_none() {
                        let since = self.sending_since.get().unwrap_or(now);
                        self.settle_at.set(Some(since));
                    }
                }
                Stage::Done if was == Stage::Pending => {
                    // Sent while away: the check is there, the tint gone.
                    *self.check.borrow_mut() = MomentPlayer::resting(Moment::Check);
                    self.fresh.stop();
                    self.settle_at.set(None);
                }
                Stage::Pending => {
                    // Try again: back to the fresh tint, waiting again before "Sending…".
                    self.fresh.hold();
                    self.settle_at.set(None);
                }
                _ => {}
            }
            if !live {
                self.failed
                    .jump_to(if stage == Stage::Failed { 1.0 } else { 0.0 });
            }
            self.sending_since
                .set((stage == Stage::Pending).then_some(now));
        }
        self.reactions(shape.chips, now, live);
    }

    /// You reacted with `emoji` (from a chip or the picker): when the chip turns yours, it pops.
    pub fn you_reacted(&self, emoji: SharedString) {
        self.yours.borrow_mut().insert(emoji);
    }

    /// The row was jumped to: `bg-highlight`, settling.
    pub fn jumped(&self) {
        self.jump.play();
    }

    /// Each chip's motion: kept by emoji; new ones fade in (yours popping, someone else's
    /// playing once), ones gone from the message fade out at 0. Not `live`: each chip is as it
    /// is now, settled, and those gone are gone.
    fn reactions(&self, new: &[PreparedChip], now: Instant, live: bool) {
        let mut chips = self.chips.borrow_mut();
        let mut yours = self.yours.borrow_mut();
        let mut next: Vec<ChipMotion> = Vec::with_capacity(new.len());
        for chip in new {
            let mine_now = |old: Option<&PreparedChip>| chip.mine && !old.is_some_and(|o| o.mine);
            let old = chips.iter().position(|c| c.chip.emoji == chip.emoji);
            let kept = old.map(|at| chips.remove(at));
            let newly_yours = live
                && mine_now(kept.as_ref().filter(|c| !c.leaving()).map(|c| &c.chip))
                && yours.remove(&chip.emoji);
            let motion = match kept {
                _ if !live => ReactionMotion::settled(),
                Some(kept) if !kept.leaving() => kept.motion,
                // New to the message, or back before its fade-out ended: it fades in.
                _ => {
                    let motion = ReactionMotion::arriving();
                    if !newly_yours {
                        motion.others_added(now);
                    }
                    motion
                }
            };
            if newly_yours {
                motion.you_added(now);
            }
            next.push(ChipMotion {
                motion,
                chip: chip.clone(),
                left: None,
            });
        }
        // Chips gone from the message fade out at 0, then go.
        for mut gone in chips.drain(..) {
            if !live || gone.motion.is_gone() {
                continue;
            }
            if gone.left.is_none() {
                gone.left = Some(now);
                gone.chip.count = 0;
                gone.chip.mine = false;
            }
            next.push(gone);
        }
        *chips = next;
        // Yours already (a pick of an emoji you had reacted with): nothing to play.
        yours.retain(|emoji| !new.iter().any(|c| &c.emoji == emoji && c.mine));
    }

    /// The chips to draw at `now`, in order (those fading out last), dropping any whose
    /// fade-out has ended (at once under reduce motion), so the bar goes with its last chip.
    pub fn chips(
        &self,
        m: &Motion,
        now: Instant,
        reduce: bool,
    ) -> std::cell::Ref<'_, Vec<ChipMotion>> {
        let exit = exit(m);
        self.chips.borrow_mut().retain(|c| {
            c.left
                .is_none_or(|left| !(c.motion.is_gone() || reduce || now >= left + exit))
        });
        self.chips.borrow()
    }

    /// Whether the row's height may change as it animates, with nothing new to show: its
    /// "Sending…" note may come in, or a chip is fading out (and the bar may go with it). Such a
    /// row draws uncached, so the list always lays it out at its height of the moment.
    pub fn reshaping(&self) -> bool {
        self.stage.get() == Stage::Pending || self.chips.borrow().iter().any(ChipMotion::leaving)
    }

    /// The jumbo emoji's playbacks, in order.
    pub fn jumbo(&self) -> &[Playback] {
        &self.jumbo
    }

    /// The sent check's moment.
    pub fn check(&self) -> MomentPlayer {
        self.check.borrow().clone()
    }

    /// The fresh tint starts to settle once its fade-in is over; until then, when to look
    /// again. A chip fading out: when its fade-out ends (the bar may go with it).
    fn settle(&self, m: &Motion, now: Instant, reduce: bool) -> Option<Instant> {
        let mut wake = None;
        if let Some(from) = self.settle_at.get() {
            let at = from + m.duration.arrive.enter;
            if now >= at {
                self.settle_at.set(None);
                self.fresh.play();
            } else {
                wake = Some(at);
            }
        }
        if !reduce {
            let exit = exit(m);
            let ends = self
                .chips
                .borrow()
                .iter()
                .filter_map(|c| c.left)
                .map(|left| left + exit)
                .min();
            wake = match (wake, ends) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        wake
    }

    /// This frame of the row's fills: the fresh tint's strength (1 full), how far the failed
    /// fill has turned (1 failed), and the jumped-to tint's strength.
    pub fn fills(&self, window: &mut Window, cx: &mut App) -> Fills {
        let m = cx.theme().motion;
        let now = cx.background_executor().now();
        if let Some(at) = self.settle(&m, now, cx.reduce_motion()) {
            self.wake.at(at, window, cx);
        }
        let turned = self.failed.sample(
            self.failed_target(),
            &choreography::recolour(&m, Cost::Row),
            window,
            cx,
        );
        Fills {
            fresh: self.fresh.sample(TintKind::Decor, window, cx),
            failed: turned.value.clamp(0.0, 1.0),
            jump: self.jump.sample(TintKind::Meaningful, window, cx),
        }
    }

    /// [`Self::fills`] at `now`, with no frame and no timer (tests).
    #[cfg(test)]
    pub fn fills_at(&self, m: &Motion, now: Instant, reduce: bool) -> Fills {
        self.settle(m, now, reduce);
        let turned = self.failed.sample_at(
            self.failed_target(),
            &choreography::recolour(m, Cost::Row),
            now,
            reduce,
        );
        Fills {
            fresh: self.fresh.strength_at(TintKind::Decor, m, now, reduce),
            failed: turned.value.clamp(0.0, 1.0),
            jump: self.jump.strength_at(TintKind::Meaningful, m, now, reduce),
        }
    }

    fn failed_target(&self) -> f32 {
        if self.stage.get() == Stage::Failed {
            1.0
        } else {
            0.0
        }
    }

    /// The "Sending…" note's opacity this frame: none until the message has been on its way
    /// `delay-pending`, then fading in. Other notes show at once.
    pub fn note(&self, sending: bool, window: &mut Window, cx: &mut App) -> Option<f32> {
        if !sending {
            return Some(1.0);
        }
        let m = cx.theme().motion;
        let due = self
            .sending_since
            .get()
            .map(|since| since + m.delay.pending);
        let now = cx.background_executor().now();
        let show = due.is_none_or(|due| now >= due);
        if let Some(due) = due.filter(|_| !show) {
            self.wake.at(due, window, cx);
        }
        let note = self.note.sample(
            show,
            &choreography::note(&m, Cost::Row).presence,
            window,
            cx,
        );
        note.should_render().then(|| note.opacity())
    }
}

/// One frame of a row's fills.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fills {
    pub fresh: f32,
    pub failed: f32,
    pub jump: f32,
}
