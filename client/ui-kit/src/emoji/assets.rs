//! `EmojiAssets` (docs/04 §8.8.7 item 2, §8.8.6): emoji art rasterised on the background
//! executor, one picture per emoji, look and device size, kept in the app's one picture cache
//! (K22's [`crate::media`], through [`super::cache`]'s keyed view): deduplicated while in
//! flight, evicted within its byte budget and freed from GPUI's atlas by it.
//!
//! What this adds is the upload cap: a frame uploads at most 2 new sheets and a capped number
//! of new stills a window (R1: 0.1 ms a sheet at 32 px, 0.9 ms at 96 px); the rest show their
//! still, or nothing yet, and their views are drawn again next frame. A cell stays empty until
//! its still lands, with no fade. A picture the window drew in the last swept frame, or within
//! the picture cache's hold (`media::hold`: the cache drops nothing from an atlas until then),
//! is still on its atlas: a playing emoji's view, reused between the clock's ticks while other
//! frames sweep, uploads nothing new. Past that, it counts as new again when it comes back. One
//! whose view drew it last and hasn't drawn since counts too, but is drawn whatever the cap:
//! the view may have been reused (cached) all along, painting it and so keeping it on the
//! atlas (GPUI frees no tile a frame still paints), or off screen, and GPUI doesn't say which;
//! held back, a grid reused a while (the picker's) would blank its cells for frames whenever
//! it drew again.
//!
//! A rest frame whose raster failed falls back to the emoji's font still (and the view is
//! drawn again); any other failed look is drawn as text.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, EntityId, Global, ImageId, RenderImage, Window, WindowId};

use super::cache::EmojiSources;
use super::catalog::{Ref, catalog};
use super::sheet::SheetLayout;
use super::source::{EmojiArt, Look, builtin};
use crate::ActiveTheme as _;
use crate::media::{self, Shown};

/// New sheets a frame may upload (§8.8.6, from 0.9 ms a 96 px sheet).
const SHEETS_A_FRAME: u32 = 2;
/// New stills a frame may upload. A still is one cell, far smaller than a 32 px sheet of about
/// 70 cells (0.1 ms): 24 is under 0.1 ms at 36 px. `bench-emoji` measures it (§8.8.6).
const STILLS_A_FRAME: u32 = 24;

/// One picture: an emoji, its look and its device size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub emoji: Ref,
    pub look: Look,
    pub side: u16,
}

/// A picture ready to paint, and where its cells are.
#[derive(Debug, Clone)]
pub struct Art {
    pub image: Arc<RenderImage>,
    pub layout: SheetLayout,
}

#[cfg(feature = "test-support")]
impl Art {
    /// The pixel at the centre of cell `cell`, straight RGBA (GPUI holds BGRA).
    #[must_use]
    pub fn centre(&self, cell: u32) -> Option<[u8; 4]> {
        let (x0, y0) = self.layout.origin(cell);
        let mid = self.layout.side / 2;
        let at = (((y0 + mid) * self.layout.width() + x0 + mid) * 4) as usize;
        let bgra = self.image.as_bytes(0)?.get(at..at + 4)?;
        Some([bgra[2], bgra[1], bgra[0], bgra[3]])
    }
}

/// What [`get`] has for a key now.
#[derive(Debug, Clone)]
pub enum Have {
    /// Paint it.
    Ready(Art),
    /// On its way (or over this frame's upload cap): show the still, or nothing; the view is
    /// drawn again when it lands.
    Waiting,
    /// No art for it (no art bundled, or an emoji the build doesn't know): draw it as text.
    Missing,
}

/// A picture's last draw in a window: the cache's sweep count and the time then, and the view
/// drawing it.
#[derive(Debug, Clone, Copy)]
struct Drew {
    sweep: u64,
    at: Instant,
    view: EntityId,
}

/// The draw being made: the cache's sweep count, the time, and the cache's hold.
#[derive(Debug, Clone, Copy)]
struct Now {
    sweep: u64,
    at: Instant,
    hold: Duration,
}

/// A view's last two renders that drew emoji, by the cache's sweep count.
#[derive(Debug, Clone, Copy)]
struct Renders {
    last: u64,
    before: u64,
}

/// What a window has on its atlas, as far as the emoji know.
#[derive(Default)]
struct Seen {
    pictures: HashMap<ImageId, Drew>,
    views: HashMap<EntityId, Renders>,
    /// The sweep count it was last pruned at.
    pruned: u64,
}

impl Seen {
    /// Whether `drew` is on the atlas `now`: drawn in the last swept frame or since, or within
    /// the cache's hold.
    fn recent(drew: Drew, now: Now) -> bool {
        now.sweep.saturating_sub(drew.sweep) <= 1
            || now.at.saturating_duration_since(drew.at) < now.hold
    }

    /// Whether `drew` may still be painted `now`: [`Self::recent`], or drawn by a view in its
    /// render before this one, which hasn't drawn since (reused, painting it all along, or off
    /// screen).
    fn kept(&self, drew: Drew, now: Now) -> bool {
        kept_by(&self.views, drew, now)
    }

    /// Notes that `view` renders at sweep `now`.
    fn rendering(&mut self, view: EntityId, now: u64) {
        let renders = self.views.entry(view).or_insert(Renders {
            last: now,
            before: now,
        });
        if renders.last != now {
            renders.before = renders.last;
            renders.last = now;
        }
    }

    /// Forgets the pictures no longer painted, and the views that drew none of the rest.
    fn prune(&mut self, now: Now) {
        let views = &self.views;
        self.pictures.retain(|_, d| kept_by(views, *d, now));
        let drawing: HashSet<EntityId> = self.pictures.values().map(|d| d.view).collect();
        self.views.retain(|v, _| drawing.contains(v));
    }
}

/// [`Seen::kept`], over the views' renders `views`.
fn kept_by(views: &HashMap<EntityId, Renders>, drew: Drew, now: Now) -> bool {
    Seen::recent(drew, now)
        || views
            .get(&drew.view)
            .is_some_and(|r| drew.sweep >= r.before)
}

/// What a window uploaded in the frame being drawn: the frame is the picture cache's sweep
/// count (it sweeps after every frame that draws a picture).
#[derive(Default)]
struct Uploads {
    sweep: u64,
    sheets: u32,
    stills: u32,
    /// Every upload so far, `(sheets, stills)`: the bench's count a frame is the difference.
    total: (u64, u64),
}

/// The emoji art of the app.
pub struct EmojiAssets {
    art: Option<Arc<dyn EmojiArt>>,
    sources: EmojiSources,
    /// Pictures on each window's atlas, as last drawn there (so the cap counts only new
    /// uploads, and a picture dropped meanwhile counts again).
    uploaded: HashMap<WindowId, Seen>,
    /// Pictures that couldn't be drawn (a file that doesn't parse): drawn as text.
    failed: HashSet<Key>,
    uploads: HashMap<WindowId, Uploads>,
}

impl Default for EmojiAssets {
    fn default() -> Self {
        Self::with_art(builtin())
    }
}

impl Global for EmojiAssets {}

impl EmojiAssets {
    fn with_art(art: Option<Arc<dyn EmojiArt>>) -> Self {
        Self {
            art,
            sources: EmojiSources::default(),
            uploaded: HashMap::new(),
            failed: HashSet::new(),
            uploads: HashMap::new(),
        }
    }

    /// Whether the art can draw `key` at all.
    fn possible(&self, key: Key) -> bool {
        let Some(emoji) = catalog().get(key.emoji) else {
            return false;
        };
        let can = self.art.as_ref().is_some_and(|art| match key.look {
            Look::Glyph => art.has_stills(),
            Look::Rest | Look::Sheet => art.has_animation(emoji),
        });
        can && !self.failed.contains(&key)
    }

    /// What is drawn for `key`: its font still once its rest frame failed.
    fn drawn_as(&self, key: Key) -> Key {
        if key.look == Look::Rest && self.failed.contains(&key) {
            Key {
                look: Look::Glyph,
                ..key
            }
        } else {
            key
        }
    }
}

/// Replaces the art (tests: [`super::TestArt`]; `None` draws text). The old art's pictures
/// leave the picture cache as any picture no longer drawn does.
pub fn set_art(art: Option<Arc<dyn EmojiArt>>, cx: &mut App) {
    let assets = cx.default_global::<EmojiAssets>();
    assets.art = art;
    assets.sources.reset();
    assets.uploaded.clear();
    assets.failed.clear();
    cx.refresh_windows();
}

/// Whether the build has Noto's stills (else every emoji is drawn as text).
#[must_use]
pub fn has_stills(cx: &mut App) -> bool {
    cx.default_global::<EmojiAssets>()
        .art
        .as_ref()
        .is_some_and(|a| a.has_stills())
}

/// Whether `emoji` can animate with this build's art.
#[must_use]
pub fn can_animate(emoji: Ref, cx: &mut App) -> bool {
    let Some(e) = catalog().get(emoji) else {
        return false;
    };
    cx.default_global::<EmojiAssets>()
        .art
        .as_ref()
        .is_some_and(|a| a.has_animation(e))
}

/// Whether `key` has no art (no art bundled, nothing for this emoji, or its raster failed):
/// draw the emoji as text instead. Cheap; call it while rendering.
#[must_use]
pub fn missing(key: Key, cx: &mut App) -> bool {
    let assets = cx.default_global::<EmojiAssets>();
    !assets.possible(assets.drawn_as(key))
}

/// The picture at `key` for the view painting now, while painting. Starts its raster if the
/// picture cache hasn't it or isn't drawing it; counts it against this frame's upload cap the
/// first time this window paints it.
pub fn get(key: Key, window: &mut Window, cx: &mut App) -> Have {
    let fps = cx.theme().motion.emoji.fps;
    let (key, source) = {
        let assets = cx.default_global::<EmojiAssets>();
        let key = assets.drawn_as(key);
        if !assets.possible(key) {
            return Have::Missing;
        }
        let Some(art) = assets.art.clone() else {
            return Have::Missing;
        };
        (key, assets.sources.source(key, &art, fps))
    };
    let image = match media::request_whole(&source, window, cx) {
        Shown::Ready(image) => image,
        Shown::Loading { .. } => return Have::Waiting,
        Shown::Failed => {
            cx.default_global::<EmojiAssets>().failed.insert(key);
            if key.look == Look::Rest {
                // Its font still instead, from the next frame on.
                window.request_animation_frame();
                return Have::Waiting;
            }
            return Have::Missing;
        }
    };
    let now = Now {
        sweep: media::sweeps(cx),
        at: cx.background_executor().now(),
        hold: media::hold(cx),
    };
    let sweeps = now.sweep;
    let id = window.window_handle().window_id();
    let assets = cx.default_global::<EmojiAssets>();
    let Some(layout) = assets.sources.layout(&source) else {
        return Have::Waiting;
    };
    let drawn = image.size(0);
    let (w, h) = (u32::from(drawn.width), u32::from(drawn.height));
    if (w, h) != (layout.width(), layout.height()) {
        // Not the picture its layout describes (a sheet past the cache's largest side).
        return Have::Missing;
    }
    let view = window.current_view();
    let seen = assets.uploaded.entry(id).or_default();
    if seen.pruned != sweeps {
        seen.prune(now);
        seen.pruned = sweeps;
    }
    seen.rendering(view, sweeps);
    let drew = Drew {
        sweep: sweeps,
        at: now.at,
        view,
    };
    let was = seen.pictures.get(&image.id).copied();
    if was.is_some_and(|d| Seen::recent(d, now)) {
        seen.pictures.insert(image.id, drew);
        return Have::Ready(Art { image, layout });
    }
    // Its view's again, after drawing nothing a while: counted, but drawn (module doc).
    let returning = was.is_some_and(|d| seen.kept(d, now));
    let uploads = assets.uploads.entry(id).or_default();
    if uploads.sweep != sweeps {
        *uploads = Uploads {
            sweep: sweeps,
            total: uploads.total,
            ..Uploads::default()
        };
    }
    let sheet = key.look == Look::Sheet;
    let (count, cap) = if sheet {
        (&mut uploads.sheets, SHEETS_A_FRAME)
    } else {
        (&mut uploads.stills, STILLS_A_FRAME)
    };
    if *count >= cap && !returning {
        window.request_animation_frame();
        return Have::Waiting;
    }
    *count += 1;
    if sheet {
        uploads.total.0 += 1;
    } else {
        uploads.total.1 += 1;
    }
    let seen = assets.uploaded.entry(id).or_default();
    seen.pictures.insert(image.id, drew);
    Have::Ready(Art { image, layout })
}

/// Forgets what window `id` had (it closed).
pub(crate) fn forget_window(id: WindowId, cx: &mut App) {
    if cx.has_global::<EmojiAssets>() {
        let assets = cx.global_mut::<EmojiAssets>();
        assets.uploaded.remove(&id);
        assets.uploads.remove(&id);
    }
}

/// New pictures uploaded to `window` in the last frame that drew one: `(sheets, stills)`
/// (tests of the cap; read it after the frame, before the next).
#[must_use]
pub fn uploads_this_frame(window: &Window, cx: &App) -> (u32, u32) {
    let id = window.window_handle().window_id();
    cx.try_global::<EmojiAssets>()
        .and_then(|a| a.uploads.get(&id))
        .map_or((0, 0), |u| (u.sheets, u.stills))
}

/// Every new picture uploaded to `window` so far: `(sheets, stills)` (the bench counts a
/// frame's as the difference).
#[must_use]
pub fn uploads_so_far(window: &Window, cx: &App) -> (u64, u64) {
    let id = window.window_handle().window_id();
    cx.try_global::<EmojiAssets>()
        .and_then(|a| a.uploads.get(&id))
        .map_or((0, 0), |u| u.total)
}
