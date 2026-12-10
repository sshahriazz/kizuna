//! A reaction chip's motion (docs/04 §7.3 rows 51–56 and 61, §8.8.3, §8.8.5), owned by the
//! caller and kept with the message's reaction (§7.1 rule 9), so a row that scrolls back
//! doesn't replay:
//!
//! - **Row 51/55/56, the chip:** a new chip fades in (`duration-small`); at 0 it fades out and
//!   the chips after it close the gap at once. A chip already there is simply there.
//! - **Rows 51 and 56, its colour:** turns to "yours", or back, over `duration-small`.
//! - **Rows 53/55/56, its count:** cross-fades ([`CountRule::Reaction`]).
//! - **Row 52, the emoji you add:** grows from the burst's start scale with one small
//!   overshoot (`spring-lift`) in its fixed box; nothing around it moves.
//! - **Row 54, the burst:** once, only for your own add ([`super::Burst`]).
//! - **Row 61, the animation:** once with the pop and the burst when you add it, once when
//!   someone else's reaction adds a new chip, once when keyboard focus reaches the chip, in a
//!   loop while the pointer rests on it.
//!
//! Under reduce motion every change is at once: no fade, no pop, no burst, no play.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Window};

use super::play::{Cause, Playback};
use crate::ActiveTheme as _;
use crate::list_item::{CountFrame, CountMotion, CountRule};
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Cost, Presence, Spring, Transition};

#[derive(Debug, Clone, Copy, Default)]
struct Pending {
    /// You added it: the pop and the burst start at the next render (which has the theme).
    added: bool,
}

/// Caller-owned motion of one reaction chip. Clones share it.
#[derive(Debug, Clone)]
pub struct ReactionMotion {
    chip: Presence,
    yours: Transition<f32>,
    count: CountMotion,
    pop: Spring,
    burst: Transition<f32>,
    playback: Playback,
    pending: Rc<Cell<Pending>>,
    /// At 0 and faded out, as last drawn.
    gone: Rc<Cell<bool>>,
}

/// One frame of a reaction chip's motion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReactionFrame {
    /// The chip's opacity; drawn only while above 0 or entering.
    pub opacity: f32,
    /// Mounted (entering, there, or fading out).
    pub shown: bool,
    /// Takes input: not on its way out (a chip fading at 0 is a picture).
    pub interactive: bool,
    /// How far its colour has turned toward its value now (1: there).
    pub turned: f32,
    pub count: CountFrame,
    /// The emoji's drawn size (1 at rest).
    pub pop: f32,
    /// The burst is running: mount it.
    pub burst: bool,
}

impl ReactionMotion {
    /// A chip drawn as it already is (history, a row scrolled back): nothing moves.
    #[must_use]
    pub fn settled() -> Self {
        Self {
            chip: Presence::settled(),
            yours: Transition::new(),
            count: CountMotion::new(),
            pop: Spring::new(),
            burst: Transition::new(),
            playback: Playback::new(),
            pending: Rc::default(),
            gone: Rc::default(),
        }
    }

    /// A chip new to its message, live: it fades in.
    #[must_use]
    pub fn arriving() -> Self {
        Self {
            chip: Presence::new(),
            ..Self::settled()
        }
    }

    /// You added this reaction just now (from the picker or by pressing the chip): the emoji
    /// pops, the burst plays and the emoji plays once. Only when it is newly yours.
    pub fn you_added(&self, now: Instant) {
        self.pending.set(Pending { added: true });
        self.playback.play(Cause::Mine, now);
    }

    /// Someone else's reaction just added this chip, live: the emoji plays once (unless
    /// another emoji started for someone else's action within the last second). A count going
    /// up on an existing chip plays nothing.
    pub fn others_added(&self, now: Instant) {
        self.playback.play(Cause::Others, now);
    }

    /// The emoji's playback (hover and keyboard focus reach it through the chip).
    #[must_use]
    pub const fn playback(&self) -> &Playback {
        &self.playback
    }

    /// The chip is at 0 and has faded out (as last drawn): it takes no space, and its owner may
    /// drop the reaction. A count that rises again before then brings it back.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.gone.get()
    }

    /// The burst's progress, for the chip's [`super::Burst`].
    #[must_use]
    pub const fn burst(&self) -> &Transition<f32> {
        &self.burst
    }

    /// This frame of the chip, `count` people's reaction, yours or not, while rendering.
    pub fn sample(
        &self,
        count: u32,
        yours: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> ReactionFrame {
        let m = cx.theme().motion;
        let now = cx.background_executor().now();
        let reduced = cx.reduce_motion();
        if self.pending.replace(Pending::default()).added && !reduced {
            self.pop.jump_to(m.burst.emoji_from_scale, now);
            self.burst.jump_to(0.0);
        }
        let chip = self
            .chip
            .sample(count > 0, &choreography::row_item(&m).presence, window, cx);
        let target = if yours { 1.0 } else { 0.0 };
        let turning = choreography::recolour(&m, Cost::Rides);
        let at = self.yours.sample(target, &turning, window, cx).value;
        let turned = if yours { at } else { 1.0 - at };
        let count = self.count.sample(count, CountRule::Reaction, window, cx);
        let pop: f32 = self.pop.sample(
            1.0,
            &choreography::sprung(&m, Sprung::ReactionEmoji),
            window,
            cx,
        );
        let bursting = !reduced && self.burst_running(now, &m);
        self.gone.set(!chip.should_render());
        ReactionFrame {
            opacity: chip.opacity(),
            shown: chip.should_render(),
            interactive: chip.interactive(),
            turned: turned.clamp(0.0, 1.0),
            count,
            pop: pop.max(0.0),
            burst: bursting,
        }
    }

    /// Whether the burst is waiting to start or still on its way at `now`. Its own view starts
    /// it (booking its Leaf slot) and samples it each frame; this only reads a run already
    /// started, never starts one.
    fn burst_running(&self, now: Instant, m: &crate::theme::Motion) -> bool {
        match self.burst.target() {
            None => false,
            Some(target) if target < 1.0 => true,
            Some(_) => self
                .burst
                .sample_at(1.0, &choreography::burst(m), now, false)
                .status
                .is_moving(),
        }
    }
}
