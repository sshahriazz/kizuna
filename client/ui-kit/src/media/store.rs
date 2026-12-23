//! The picture cache as app state: what a picture shows this frame, the decodes it starts on
//! the background executor, the views told when one ends, and the sweep after each frame that
//! frees what left view from GPUI's atlas and keeps the cache within its budget.
//!
//! Everything here runs on the main thread; only [`decode::run`] runs on the background
//! executor, and it touches nothing but its own source and the pixels it returns. Running
//! decodes are never kept: a result is matched to its load by id when it comes back, so a load
//! dropped meanwhile (evicted, retried, replaced) just has its result thrown away.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    App, BorrowAppContext as _, EntityId, Global, Pixels, RenderImage, SharedString, Size, Window,
};

use super::bytes::ReadBytes;
use super::cache::{Cache, Counts, Lookup, Outcome};
use super::decode::{self, Decoded};
use super::limits::Limits;
use super::source::{Fit, MediaSource, Origin, Pool, Want, want};
use crate::ActiveTheme as _;

/// A load in progress.
pub(crate) struct Load {
    /// Which load this is: a result for a load that was dropped and filed again is ignored.
    id: u64,
    origin: Origin,
    /// When it was first asked for: the loading block shows from `delay-pending` after it.
    since: Instant,
    /// The views that drew it while it loaded: told when it ends, or is dropped.
    waiting: Vec<EntityId>,
    /// Set once it is dropped while decoding: a stoppable loader stops.
    stop: Arc<AtomicBool>,
    /// When its views were last told to draw again because none drew it (decoding): drawn
    /// again since, it is still wanted; not within [`STOP_AFTER_MS`], it stops. At most once
    /// each [`STOP_AFTER_MS`]: two views reused from their caches, each drawing only when told,
    /// would otherwise take turns being unseen and told, frame after frame (forever in a test
    /// window, which draws as soon as a view is told).
    nudged: Option<Instant>,
    /// Drawn since its views were last told to draw again.
    seen: bool,
    /// Its source's revival count and where it stood as this load began
    /// ([`MediaSource::retry_when`]).
    revived: Option<(Arc<AtomicU64>, u64)>,
}

/// How long a decoding load may go undrawn after its views were told to draw again before it
/// is stopped (its row has gone), in ms: a load time, not a design value (no token).
const STOP_AFTER_MS: u64 = 1000;

/// What a picture shows this frame.
#[derive(Clone)]
pub(crate) enum Shown {
    /// Decoded at the size asked for, or at another size of the same picture while that one
    /// decodes.
    Ready(Arc<RenderImage>),
    /// Still loading. `block`: `delay-pending` has passed, so the skeleton block shows.
    Loading { block: bool },
    /// Couldn't be loaded; stays so until [`retry`].
    Failed,
}

/// The app's picture cache.
#[derive(Default)]
pub(crate) struct Media {
    cache: Cache<Arc<RenderImage>, Load>,
    /// The bytes loaders read lately: one read per picture, whatever sizes it is drawn at.
    read: Arc<ReadBytes>,
    /// Decodes running on the background executor.
    running: usize,
    /// The sources being read by them: one size of a picture at a time, so the others decode
    /// from the bytes it reads, and a picture that never comes holds one decode, not all.
    busy: HashSet<SharedString>,
    /// The next load's id.
    next: u64,
    /// A sweep is deferred to the end of this frame.
    sweep_due: bool,
    /// Sweeps so far: a picture not drawn between two sweeps has left every atlas.
    sweeps: u64,
    /// The views of loads dropped from a full queue, told to draw again once it is down to
    /// half its limit (see [`Media::sweep`]).
    parked: Vec<EntityId>,
    /// Failed pictures that load again once their count moves on from where it stood.
    revivals: HashMap<SharedString, (Arc<AtomicU64>, u64)>,
}

impl Global for Media {}

/// What `source` shows this frame in a box `size` (logical pixels) filled by `fit`, in the
/// view being drawn. A picture not decoded yet at this size starts loading, and the view is
/// drawn again when it is ready (or when its skeleton block is due).
pub(crate) fn request(
    source: &MediaSource,
    size: Size<Pixels>,
    fit: Fit,
    window: &mut Window,
    cx: &mut App,
) -> Shown {
    let mut want = want(size, window.scale_factor(), fit);
    want.animate = source.animate;
    let delay = cx.theme().motion.delay.pending;
    request_want(source, want, delay, window, cx)
}

/// What `source` shows this frame decoded for `want` (device pixels), in the view being drawn;
/// `delay`: when its skeleton block is due (zero: no block, and no wake to show one). For the
/// kit's own art, whose pixels are already the size drawn (emoji sheets, `crate::emoji`).
pub(crate) fn request_want(
    source: &MediaSource,
    want: Want,
    delay: Duration,
    window: &mut Window,
    cx: &mut App,
) -> Shown {
    // Not readable yet (its link isn't known): nothing is filed; the host draws again once it is.
    if !source.ready() {
        return Shown::Loading { block: false };
    }
    let view = window.current_view();
    let now = cx.background_executor().now();
    cx.update_default_global::<Media, _>(|media, cx| {
        media.request(source, want, view, now, delay, cx)
    })
}

/// Forgets `source`'s failures, so it loads again the next time it is drawn. Whether it had
/// any.
pub(crate) fn retry(source: &MediaSource, cx: &mut App) -> bool {
    cx.update_default_global::<Media, _>(|media, _| {
        media.revivals.remove(source.key());
        media.cache.forget_failed(source.key()) > 0
    })
}

/// New limits; the cache comes within them after the next frame.
pub(crate) fn set_limits(limits: Limits, cx: &mut App) {
    cx.update_default_global::<Media, _>(|media, cx| {
        media.cache.set_limits(limits);
        media.pump(cx);
    });
}

/// Forgets every picture but the kit's own art (emoji): decoded, read or loading (told to
/// stop). Nothing of an account signed out stays; what still shows one loads it again.
pub(crate) fn clear(cx: &mut App) {
    cx.update_default_global::<Media, _>(|media, cx| {
        // A read still running keeps its bytes in the old one.
        media.read = Arc::default();
        media.revivals.clear();
        let (pictures, loads) = media.cache.take(Pool::Pictures);
        for load in loads {
            load.stop.store(true, Ordering::Relaxed);
        }
        for image in pictures {
            cx.drop_image(image, None);
        }
    });
    cx.refresh_windows();
}

/// The limits in force.
pub(crate) fn limits(cx: &App) -> Limits {
    cx.try_global::<Media>()
        .map_or_else(Limits::default, |media| media.cache.limits())
}

/// How long a drawn picture is held now ([`Limits::hold`], at the emoji clock's rate): neither
/// evicted nor dropped from any atlas, so a window that drew it within the hold still has it.
pub(crate) fn hold(cx: &App) -> Duration {
    limits(cx).hold_at(cx.theme().motion.emoji.fps)
}

/// How many pictures of each kind the cache holds.
pub(crate) fn counts(cx: &App) -> Counts {
    cx.try_global::<Media>()
        .map_or_else(Counts::default, |media| media.cache.counts())
}

/// Every decoded picture.
pub(crate) fn decoded(cx: &App) -> Vec<Arc<RenderImage>> {
    cx.try_global::<Media>()
        .map(|media| media.cache.ready().cloned().collect())
        .unwrap_or_default()
}

/// How many frames have been swept: a picture drawn in no frame between two sweeps has been
/// dropped from every window's atlas, so drawing it again uploads it again.
pub(crate) fn sweeps(cx: &App) -> u64 {
    cx.try_global::<Media>().map_or(0, |m| m.sweeps)
}

/// The size `source` has at its source, once any size of it has decoded.
pub(crate) fn source_size(source: &MediaSource, cx: &App) -> Option<(u32, u32)> {
    cx.try_global::<Media>()?.cache.source_size(source.key())
}

impl Media {
    fn request(
        &mut self,
        source: &MediaSource,
        want: Want,
        view: EntityId,
        now: Instant,
        delay: Duration,
        cx: &mut App,
    ) -> Shown {
        let key = source.key();
        self.revive(key);
        let shown = match self.cache.lookup(key, want) {
            Lookup::Ready(image) => Shown::Ready(image),
            Lookup::Failed => Shown::Failed,
            Lookup::Pending(load) => {
                load.seen = true;
                if !load.waiting.contains(&view) {
                    load.waiting.push(view);
                }
                let block = now.saturating_duration_since(load.since) >= delay;
                self.stand_in(key, want, block)
            }
            Lookup::Missing => {
                let id = self.next;
                self.next += 1;
                let load = Load {
                    id,
                    origin: source.origin.clone(),
                    since: now,
                    waiting: vec![view],
                    stop: Arc::default(),
                    nudged: None,
                    seen: false,
                    revived: source
                        .revived
                        .as_ref()
                        .map(|count| (Arc::clone(count), count.load(Ordering::Relaxed))),
                };
                self.cache.insert_in(key.clone(), want, source.pool, load);
                if !delay.is_zero() {
                    wake_after(key.clone(), want, id, delay, cx);
                }
                self.pump(cx);
                self.stand_in(key, want, delay.is_zero())
            }
        };
        self.schedule_sweep(cx);
        shown
    }

    /// `key` failed and its revival count has moved on since: its failures are forgotten, so
    /// it loads again now.
    fn revive(&mut self, key: &SharedString) {
        if self.revivals.is_empty() {
            return;
        }
        let moved = self
            .revivals
            .get(key)
            .is_some_and(|(count, at)| count.load(Ordering::Relaxed) != *at);
        if moved {
            self.revivals.remove(key);
            self.cache.forget_failed(key);
        }
    }

    /// What shows while `key` at `want` loads: another decoded size of it, else nothing yet
    /// or the skeleton block.
    fn stand_in(&mut self, key: &SharedString, want: Want, block: bool) -> Shown {
        self.cache
            .nearest(key, want)
            .map_or(Shown::Loading { block }, Shown::Ready)
    }

    /// Starts waiting loads, most recently drawn first, while fewer than the limit decode.
    fn pump(&mut self, cx: &mut App) {
        while self.running < self.cache.limits().decodes {
            let Some((key, want, load)) = self.cache.start_next(&self.busy) else {
                break;
            };
            let (id, origin, stop) = (load.id, load.origin.clone(), Arc::clone(&load.stop));
            self.running += 1;
            self.busy.insert(key.clone());
            let read = Arc::clone(&self.read);
            let picture = key.clone();
            let decoding = cx.background_executor().spawn(async move {
                let Origin::Fetch(fetch) = &origin else {
                    return decode::run(&origin, want, &stop);
                };
                let (fetch, kept, of) = (Arc::clone(fetch), Arc::clone(&read), picture.clone());
                let once = Origin::Fetch(Arc::new(move |stop: &AtomicBool| {
                    kept.read(&of, &*fetch, stop)
                }));
                let decoded = decode::run(&once, want, &stop);
                // A read that failed or was stopped kept nothing: only what didn't decode goes.
                if decoded.is_err() {
                    read.forget(&picture);
                }
                decoded
            });
            cx.spawn(async move |cx| {
                let result = decoding.await;
                cx.update(|cx| {
                    cx.update_default_global::<Media, _>(|media, cx| {
                        media.finish(&key, want, id, result, cx);
                    });
                });
            })
            .detach();
        }
    }

    /// A decode came back: files it (if its load is still wanted), tells the views that drew
    /// the load, and starts the next one.
    fn finish(
        &mut self,
        key: &SharedString,
        want: Want,
        id: u64,
        result: Result<Decoded, String>,
        cx: &mut App,
    ) {
        self.running = self.running.saturating_sub(1);
        self.busy.remove(key);
        let failed = result.is_err();
        let outcome = match result {
            Ok(decoded) => Outcome::Ready {
                value: decoded.image,
                bytes: decoded.bytes,
                source: decoded.source,
            },
            Err(error) => {
                log::warn!("couldn't load the picture {key}: {error}");
                Outcome::Failed
            }
        };
        // `None`: the load was dropped meanwhile, and the picture (never drawn, so never on
        // the atlas) goes with the outcome.
        if let Some(load) = self.cache.resolve(key, want, |load| load.id == id, outcome) {
            if failed && let Some(revived) = load.revived {
                self.revivals.insert(key.clone(), revived);
            }
            for view in load.waiting {
                cx.notify(view);
            }
        }
        self.pump(cx);
        self.unpark(cx);
    }

    /// `delay-pending` has passed for a load: its views draw again, to show the skeleton
    /// block if it still loads.
    fn wake(&mut self, key: &SharedString, want: Want, id: u64, cx: &mut App) {
        if let Some(load) = self.cache.pending_mut(key, want)
            && load.id == id
        {
            for &view in &load.waiting {
                cx.notify(view);
            }
            // Nudged and still undrawn: the sweep after this frame stops it.
            if load.nudged.is_some() {
                self.schedule_sweep(cx);
            }
        }
    }

    /// Sweeps once at the end of this frame, after every picture in it has been drawn.
    fn schedule_sweep(&mut self, cx: &mut App) {
        if std::mem::replace(&mut self.sweep_due, true) {
            return;
        }
        cx.defer(|cx| {
            cx.update_default_global::<Media, _>(|media, cx| media.sweep(cx));
        });
    }

    /// Ends the frame: frees from every window's atlas the pictures that weren't drawn in it
    /// (GPUI keeps a tile a window still paints, from a reused view, until it stops), evicts
    /// past the budget, and parks the views of loads dropped from the queue (they ask again,
    /// if they still show them, once it has room).
    ///
    /// Not at once: a load is dropped because its view didn't draw this frame, and a view
    /// reused from its cache shows its pictures without drawing them again. Two such views
    /// over a full queue would each drop the other's loads and be told to ask again, frame
    /// after frame, while the decodes that would drain it waited (and forever in a test
    /// window, which draws as soon as a view is told).
    fn sweep(&mut self, cx: &mut App) {
        self.sweep_due = false;
        self.sweeps += 1;
        let hold = self.cache.limits().hold_at(cx.theme().motion.emoji.fps);
        let swept = self.cache.sweep(cx.background_executor().now(), hold);
        for image in swept.left.into_iter().chain(swept.evicted) {
            cx.drop_image(image, None);
        }
        for view in swept.cancelled.into_iter().flat_map(|load| load.waiting) {
            if !self.parked.contains(&view) {
                self.parked.push(view);
            }
        }
        self.stop_unseen(swept.unseen, cx);
        self.unpark(cx);
    }

    /// Loads decoding that no view drew: their views are told to draw again (a view reused
    /// from its cache shows a picture without drawing it), at most once each
    /// [`STOP_AFTER_MS`]; one still undrawn that long after has gone from view, and is dropped
    /// and told to stop.
    fn stop_unseen(&mut self, unseen: Vec<(SharedString, Want)>, cx: &mut App) {
        let now = cx.background_executor().now();
        let after = Duration::from_millis(STOP_AFTER_MS);
        for (key, want) in unseen {
            let Some(load) = self.cache.pending_mut(&key, want) else {
                continue;
            };
            let due = load
                .nudged
                .is_none_or(|at| now.saturating_duration_since(at) >= after);
            if !due {
                continue;
            }
            if load.nudged.is_none() || load.seen {
                // Not told yet, or drawn since it was: told (again), once in a while.
                load.nudged = Some(now);
                load.seen = false;
                for &view in &load.waiting {
                    cx.notify(view);
                }
                wake_after(key, want, load.id, after, cx);
            } else if let Some(load) = self.cache.drop_started(&key, want) {
                load.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Tells the parked views to draw again once the queue is down to half its limit, so the
    /// loads they ask for again fit in it.
    fn unpark(&mut self, cx: &mut App) {
        if self.parked.is_empty() || self.cache.counts().waiting > self.cache.limits().waiting / 2 {
            return;
        }
        for view in std::mem::take(&mut self.parked) {
            cx.notify(view);
        }
    }
}

/// Redraws `key` at `want`'s views once `delay` has passed, if load `id` still runs.
fn wake_after(key: SharedString, want: Want, id: u64, delay: Duration, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| {
            cx.update_default_global::<Media, _>(|media, cx| media.wake(&key, want, id, cx));
        });
    })
    .detach();
}
