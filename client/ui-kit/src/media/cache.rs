//! The picture cache's bookkeeping, apart from GPUI so it is tested as plain Rust: slots keyed
//! by source and size, a budget in bytes and in pictures, least-recently-drawn eviction, which
//! pictures left view since the last frame, and the queue of loads waiting for a decode.
//!
//! A frame is a **tick**: every lookup stamps its slot with the current tick, and
//! [`Cache::sweep`], run once after each drawn frame, moves to the next and notes the time of
//! the frame each slot was last drawn in. A slot drawn in the current tick, or within the
//! hold ([`Limits::hold`]), is neither evicted nor dropped from the atlas, so the bound is the
//! budget or what was drawn within the hold, whichever is larger, and a window that drew a
//! picture within the hold still has it on its atlas. By time, not by frames: what animates
//! is drawn at its own rate (the emoji clock's 30 fps), and frames between its ticks (a
//! 120 Hz display, another window, art landing) mustn't evict the sprite sheets still
//! playing, to rasterise them again at their next tick.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::SharedString;

use super::limits::Limits;
use super::source::{Pool, Want};

/// How a load ended.
pub(crate) enum Outcome<V> {
    Ready {
        value: V,
        bytes: usize,
        source: (u32, u32),
    },
    Failed,
}

/// What a lookup found.
pub(crate) enum Lookup<'a, V, P> {
    Ready(V),
    Pending(&'a mut P),
    Failed,
    Missing,
}

enum State<V, P> {
    /// Loading: `queued` until a decode starts on it.
    Pending { load: P, queued: bool },
    /// Decoded. `shown`: drawn since it last left view, so its tiles may be on the atlas.
    Ready {
        value: V,
        bytes: usize,
        source: (u32, u32),
        shown: bool,
    },
    /// Couldn't be decoded; kept so it isn't tried again every frame, until retried.
    Failed,
}

struct Slot<V, P> {
    want: Want,
    pool: Pool,
    /// The tick it was last looked up in.
    used: u64,
    /// When the frame it was last drawn in ended (the sweep after it).
    drawn: Option<Instant>,
    /// When it was made: the tiebreak among slots used in the same tick (older first).
    seq: u64,
    state: State<V, P>,
}

/// What a sweep took out, for the caller to act on.
pub(crate) struct Swept<V, P> {
    /// Decoded pictures that weren't drawn this frame: release their atlas tiles (once).
    pub left: Vec<V>,
    /// Decoded pictures evicted to stay within the budget.
    pub evicted: Vec<V>,
    /// Waiting loads dropped to keep the queue within its limit.
    pub cancelled: Vec<P>,
    /// Loads decoding that weren't drawn in this frame nor within the hold.
    pub unseen: Vec<(SharedString, Want)>,
}

/// How many slots of each kind there are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub ready: usize,
    pub shown: usize,
    pub waiting: usize,
    pub decoding: usize,
    pub failed: usize,
    pub bytes: usize,
}

/// The picture cache's bookkeeping: `V` is a decoded picture, `P` a load in progress.
pub(crate) struct Cache<V, P> {
    sources: HashMap<SharedString, Vec<Slot<V, P>>>,
    limits: Limits,
    /// Decoded bytes and slots, by pool.
    bytes: [usize; 2],
    slots: [usize; 2],
    tick: u64,
    seq: u64,
}

impl<V, P> Default for Cache<V, P> {
    fn default() -> Self {
        Self::new(Limits::default())
    }
}

/// `(used, seq, key, want)` of a slot, for ordering.
type Ranked = (u64, u64, SharedString, Want);

impl<V, P> Cache<V, P> {
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            sources: HashMap::new(),
            limits: limits.clamped(),
            bytes: [0; 2],
            slots: [0; 2],
            tick: 0,
            seq: 0,
        }
    }

    pub(crate) const fn limits(&self) -> Limits {
        self.limits
    }

    /// New limits; the next sweep brings the cache within them.
    pub(crate) fn set_limits(&mut self, limits: Limits) {
        self.limits = limits.clamped();
    }

    fn slot_mut(&mut self, key: &SharedString, want: Want) -> Option<&mut Slot<V, P>> {
        self.sources
            .get_mut(key)?
            .iter_mut()
            .find(|s| s.want == want)
    }

    /// A load waiting or decoding for `key` at `want`.
    pub(crate) fn pending_mut(&mut self, key: &SharedString, want: Want) -> Option<&mut P> {
        match &mut self.slot_mut(key, want)?.state {
            State::Pending { load, .. } => Some(load),
            _ => None,
        }
    }

    /// Files a new load for `key` at `want`, waiting for a decode; drawn this frame.
    #[cfg(test)]
    pub(crate) fn insert(&mut self, key: SharedString, want: Want, load: P) {
        self.insert_in(key, want, Pool::Pictures, load);
    }

    /// Files a new load for `key` at `want` in `pool`, waiting for a decode; drawn this frame.
    pub(crate) fn insert_in(&mut self, key: SharedString, want: Want, pool: Pool, load: P) {
        let slot = Slot {
            want,
            pool,
            used: self.tick,
            drawn: None,
            seq: self.seq,
            state: State::Pending { load, queued: true },
        };
        self.seq += 1;
        let slots = self.sources.entry(key).or_default();
        if let Some(old) = slots.iter_mut().find(|s| s.want == want) {
            if let State::Ready { bytes, .. } = &old.state {
                self.bytes[old.pool as usize] -= *bytes;
            }
            self.slots[old.pool as usize] -= 1;
            self.slots[pool as usize] += 1;
            *old = slot;
        } else {
            slots.push(slot);
            self.slots[pool as usize] += 1;
        }
    }

    /// Takes the waiting load to decode next: the one drawn most recently (what is on screen
    /// now comes first; older ones that scrolled away wait), the oldest among equals. Never one
    /// of a source in `busy` (another size of it is being read): it waits for that one.
    pub(crate) fn start_next(
        &mut self,
        busy: &HashSet<SharedString>,
    ) -> Option<(SharedString, Want, &mut P)> {
        let mut best: Option<((u64, Reverse<u64>), SharedString, Want)> = None;
        for (key, slots) in self.sources.iter().filter(|(key, _)| !busy.contains(*key)) {
            for s in slots {
                if let State::Pending { queued: true, .. } = s.state {
                    let rank = (s.used, Reverse(s.seq));
                    if best.as_ref().is_none_or(|(b, ..)| rank > *b) {
                        best = Some((rank, key.clone(), s.want));
                    }
                }
            }
        }
        let (_, key, want) = best?;
        match &mut self.slot_mut(&key, want)?.state {
            State::Pending { load, queued } => {
                *queued = false;
                Some((key, want, load))
            }
            _ => None,
        }
    }

    /// Ends the load for `key` at `want` that `is` recognises, with `outcome`; gives the load
    /// back (its waiting views). `None`: no such load (it was dropped meanwhile).
    pub(crate) fn resolve(
        &mut self,
        key: &SharedString,
        want: Want,
        is: impl Fn(&P) -> bool,
        outcome: Outcome<V>,
    ) -> Option<P> {
        let slot = self.sources.get_mut(key)?.iter_mut().find(|s| {
            s.want == want && matches!(&s.state, State::Pending { load, .. } if is(load))
        })?;
        let state = match outcome {
            Outcome::Ready {
                value,
                bytes,
                source,
            } => {
                self.bytes[slot.pool as usize] += bytes;
                State::Ready {
                    value,
                    bytes,
                    source,
                    shown: false,
                }
            }
            Outcome::Failed => State::Failed,
        };
        match std::mem::replace(&mut slot.state, state) {
            State::Pending { load, .. } => Some(load),
            _ => None,
        }
    }

    /// Forgets `key`'s failures, so the next draw tries again. How many there were.
    pub(crate) fn forget_failed(&mut self, key: &SharedString) -> usize {
        let Some(slots) = self.sources.get_mut(key) else {
            return 0;
        };
        let mut gone = 0;
        for slot in slots.iter().filter(|s| matches!(s.state, State::Failed)) {
            self.slots[slot.pool as usize] -= 1;
            gone += 1;
        }
        slots.retain(|s| !matches!(s.state, State::Failed));
        if slots.is_empty() {
            self.sources.remove(key);
        }
        gone
    }

    fn remove(&mut self, key: &SharedString, want: Want) -> Option<State<V, P>> {
        let slots = self.sources.get_mut(key)?;
        let at = slots.iter().position(|s| s.want == want)?;
        let slot = slots.swap_remove(at);
        if slots.is_empty() {
            self.sources.remove(key);
        }
        self.slots[slot.pool as usize] -= 1;
        if let State::Ready { bytes, .. } = &slot.state {
            self.bytes[slot.pool as usize] -= *bytes;
        }
        Some(slot.state)
    }

    /// `(used, seq, key, want)` of every slot `pick` takes, least recently drawn first.
    fn ranked(&self, pick: impl Fn(&Slot<V, P>) -> bool) -> Vec<Ranked> {
        let pick = &pick;
        let mut ranked: Vec<Ranked> = self
            .sources
            .iter()
            .flat_map(|(key, slots)| {
                slots
                    .iter()
                    .filter(move |s| pick(s))
                    .map(move |s| (s.used, s.seq, key.clone(), s.want))
            })
            .collect();
        ranked.sort_unstable_by_key(|&(used, seq, ..)| (used, seq));
        ranked
    }

    /// `pool`'s share of the budget: `(bytes, pictures)`.
    const fn share(&self, pool: Pool) -> (usize, usize) {
        let l = self.limits;
        match pool {
            Pool::Emoji => (l.emoji_bytes, l.emoji_pictures),
            Pool::Pictures => (l.bytes - l.emoji_bytes, l.pictures - l.emoji_pictures),
        }
    }

    fn over_budget(&self, pool: Pool) -> bool {
        let (bytes, pictures) = self.share(pool);
        self.bytes[pool as usize] > bytes || self.slots[pool as usize] > pictures
    }

    /// Ends the frame, at `now`, holding what was drawn within `hold`: notes the decoded
    /// pictures drawn neither in it nor within the hold (they leave the atlas), evicts the
    /// least recently drawn ones (failures too) while over the budget, and drops the least
    /// recently drawn waiting loads past the queue's limit. Nothing drawn in this frame or
    /// within the hold is evicted, nothing drawn in this frame dropped, nor any decode that has
    /// started. Then the next tick.
    pub(crate) fn sweep(&mut self, now: Instant, hold: Duration) -> Swept<V, P>
    where
        V: Clone,
    {
        let tick = self.tick;
        let mut swept = Swept {
            left: Vec::new(),
            evicted: Vec::new(),
            cancelled: Vec::new(),
            unseen: Vec::new(),
        };
        let held = |s: &Slot<V, P>| {
            s.used == tick
                || s.drawn
                    .is_some_and(|at| now.saturating_duration_since(at) < hold)
        };
        for slot in self.sources.values_mut().flatten() {
            if slot.used == tick {
                slot.drawn = Some(now);
            }
            if !held(slot)
                && let State::Ready { value, shown, .. } = &mut slot.state
                && *shown
            {
                *shown = false;
                swept.left.push(value.clone());
            }
        }
        // Each pool within its own share: one never evicts the other's pictures.
        for pool in [Pool::Pictures, Pool::Emoji] {
            if !self.over_budget(pool) {
                continue;
            }
            let idle = self.ranked(|s| {
                s.pool == pool && !held(s) && !matches!(s.state, State::Pending { .. })
            });
            for (_, _, key, want) in idle {
                if !self.over_budget(pool) {
                    break;
                }
                if let Some(State::Ready { value, .. }) = self.remove(&key, want) {
                    swept.evicted.push(value);
                }
            }
        }
        let is_queued = |s: &Slot<V, P>| matches!(s.state, State::Pending { queued: true, .. });
        let excess = self
            .sources
            .values()
            .flatten()
            .filter(|s| is_queued(s))
            .count()
            .saturating_sub(self.limits.waiting);
        // Only loads not drawn in this frame: dropping one this frame asked for would have its
        // view ask again at once, every frame, until the queue drained.
        let idle = self.ranked(|s| s.used < tick && is_queued(s));
        for (_, _, key, want) in idle.into_iter().take(excess) {
            if let Some(State::Pending { load, .. }) = self.remove(&key, want) {
                swept.cancelled.push(load);
            }
        }
        for (key, slots) in &self.sources {
            for s in slots {
                if !held(s) && matches!(s.state, State::Pending { queued: false, .. }) {
                    swept.unseen.push((key.clone(), s.want));
                }
            }
        }
        self.tick += 1;
        swept
    }

    /// Drops the load decoding for `key` at `want` (its result will be thrown away).
    pub(crate) fn drop_started(&mut self, key: &SharedString, want: Want) -> Option<P> {
        self.pending_mut(key, want)?;
        match self.remove(key, want)? {
            State::Pending { load, .. } => Some(load),
            _ => None,
        }
    }

    /// Takes out everything of `pool`: its decoded pictures, and the loads that were running or
    /// waiting.
    pub(crate) fn take(&mut self, pool: Pool) -> (Vec<V>, Vec<P>) {
        let (mut pictures, mut loads) = (Vec::new(), Vec::new());
        for (_, _, key, want) in self.ranked(|s| s.pool == pool) {
            match self.remove(&key, want) {
                Some(State::Ready { value, .. }) => pictures.push(value),
                Some(State::Pending { load, .. }) => loads.push(load),
                Some(State::Failed) | None => {}
            }
        }
        (pictures, loads)
    }

    pub(crate) fn counts(&self) -> Counts {
        let mut counts = Counts {
            bytes: self.bytes.iter().sum(),
            ..Counts::default()
        };
        for slot in self.sources.values().flatten() {
            match &slot.state {
                State::Pending { queued: true, .. } => counts.waiting += 1,
                State::Pending { .. } => counts.decoding += 1,
                State::Ready { shown, .. } => {
                    counts.ready += 1;
                    counts.shown += usize::from(*shown);
                }
                State::Failed => counts.failed += 1,
            }
        }
        counts
    }

    /// Every decoded picture.
    pub(crate) fn ready(&self) -> impl Iterator<Item = &V> {
        self.sources
            .values()
            .flatten()
            .filter_map(|slot| match &slot.state {
                State::Ready { value, .. } => Some(value),
                _ => None,
            })
    }

    /// The size `key`'s picture has at its source, once any size of it has decoded.
    pub(crate) fn source_size(&self, key: &SharedString) -> Option<(u32, u32)> {
        self.sources
            .get(key)?
            .iter()
            .find_map(|slot| match &slot.state {
                State::Ready { source, .. } => Some(*source),
                _ => None,
            })
    }
}

impl<V: Clone, P> Cache<V, P> {
    /// What `key` at `want` is now; stamps it as drawn this frame. A decoded picture found here
    /// is about to be drawn, so it counts as shown again.
    pub(crate) fn lookup(&mut self, key: &SharedString, want: Want) -> Lookup<'_, V, P> {
        let tick = self.tick;
        let Some(slot) = self.slot_mut(key, want) else {
            return Lookup::Missing;
        };
        slot.used = tick;
        match &mut slot.state {
            State::Ready { value, shown, .. } => {
                *shown = true;
                Lookup::Ready(value.clone())
            }
            State::Pending { load, .. } => Lookup::Pending(load),
            State::Failed => Lookup::Failed,
        }
    }

    /// Another decoded size of `key` with the same fit, to draw while `want` decodes (a
    /// density or display change): the smallest that covers `want`, else the largest. Stamped
    /// as drawn.
    pub(crate) fn nearest(&mut self, key: &SharedString, want: Want) -> Option<V> {
        let tick = self.tick;
        let covers = |w: Want| w.width >= want.width && w.height >= want.height;
        let best = self
            .sources
            .get_mut(key)?
            .iter_mut()
            .filter(|s| {
                s.want != want && s.want.fit == want.fit && matches!(s.state, State::Ready { .. })
            })
            .min_by_key(|s| {
                let area = u64::from(s.want.width) * u64::from(s.want.height);
                if covers(s.want) {
                    (false, area)
                } else {
                    (true, u64::MAX - area)
                }
            })?;
        best.used = tick;
        match &mut best.state {
            State::Ready { value, shown, .. } => {
                *shown = true;
                Some(value.clone())
            }
            _ => None,
        }
    }
}
