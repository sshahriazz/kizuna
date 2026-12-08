# R1: animated emoji spike (Kizuna desktop v2)

Date: 2026-12-09. GPUI `gpui-pre` =0.3.16, macOS, Apple M1 (8 cores), headless (no window opened).
Nothing in the repo was changed. Every number says **measured**, **computed** (arithmetic on measured
data) or **estimated** (reasoning, not run).

**Caveat on timings:** other builds were running on the machine throughout (1-minute load average
12–45 on 8 cores). Medians were repeated (3 interleaved rounds) and agree with each other. Tails
(p99, max) are inflated by the load and should not be read as GPUI's tails. A later 2-round set ran
under heavier contention (the static baseline itself went from 0.7 to 2 ms). It is in
`repeat2.log`, and it keeps the same order between the approaches.

## Verdict

- **Set: Google's Noto Animated Emoji (CC BY 4.0).** It is Washi's emoji family, has the most
  animations of any open set (881 animated: 502 smileys, 118 animals and nature, and more), and its
  Lottie source is tiny. Fluent Emoji Animated (MIT) is the only OSI-licensed alternative, but it is a
  3D style that doesn't match Noto. It is also APNG, which GPUI can't play (see Licences).
- **Approach: (c) feeding (a).** Ship the **Lottie JSON** and rasterise it on a **background thread**
  with **velato + vello_cpu** (pure Rust, CPU only, Apache-2.0 OR MIT). The rasteriser renders at the
  exact device pixel size into **one sprite sheet per emoji and size** (a single-frame
  `RenderImage`). The kit's element draws one cell with `window.paint_image` (the image bounds are
  offset; GPUI crops the sub-tile itself). A **shared 30 fps emoji clock** notifies only the views
  holding playing, visible emoji.
  - Why not (b), GPUI's own GIF/WebP through `img()`: upstream files are 512 px and GPUI decodes every
    frame at full size (62 MB of RAM per emoji, measured). `img()` re-renders its view at the display
    rate rather than the GIF's rate. It also needs an element id to animate, has no play-once or hover
    control, and runs a separate clock for each image. Pre-shrunk frames drawn by the kit (b') work,
    but at 96 px they churn the atlas (see the numbers).
  - Why not pre-rendered WebP sheets in the binary: about 15 MB per 100 emoji for the 32 px and 96 px
    sizes (about 130 MB for all 881, computed). Lottie is 0.6 MB per 100 gzipped, and rasterising costs
    about the same as decoding a WebP.
- **Policy (for D6): animate on a moment, not in a loop.** Under §7.4 ("nothing loops for
  attention"), emoji rest on a still frame. They play once when they appear live, when you add a
  reaction, and while hovered (looping while the pointer is over them). At most 8 play at once
  (§7.4 Leaf rule). Emoji inline in text stay static font glyphs (GPUI text has no inline elements).

## Numbers

### Per tick on the main thread: 50 animated emoji, every one changing frame each tick (worst case)

Bench: 14 message rows, 10 of them with 5 reaction chips each (50 different emoji), each tick being
one step of the 30 fps clock. **Judged:** `window.draw` (layout, shaping, paint), the median over
3 interleaved runs of each run's median. All **measured**.

| Config (asset px → drawn px, structure) | Ticks in the first loop (frames being uploaded), median / p90 | Steady ticks, median / p90 / p99 | Best run's steady median |
|---|---|---|---|
| Static baseline, 32→16, one flat view (the same re-render, frame 0 always) | 0.59 / 0.62 ms | 0.70 / 1.13 / 2.00 ms | 0.52 ms |
| (b') frames, 32→16, flat | 0.74 / 0.83 | 0.87 / 1.18 / 3.41 | 0.58 |
| (a) sheet, 32→16, flat | 0.79 / 0.93 | 0.80 / 0.92 / 1.20 | 0.53 |
| `img()`, 32→16, flat (doesn't advance headless, see below) | 0.91 / 1.15 | 0.83 / 0.95 / 1.62 | 0.57 |
| Static baseline, 32→16, cached row views (10 rows notified) | 0.63 / 0.69 | 0.62 / 0.69 / 0.83 | 0.50 |
| (b') frames, 32→16, cached rows | 0.74 / 0.83 | 0.68 / 0.76 / 1.01 | 0.67 |
| Static baseline, 96→48, flat | 0.63 / 0.69 | 0.67 / 0.72 / 0.80 | 0.58 |
| **(b') frames, 96→48, flat** | **1.42 / 1.66** | **1.30 / 1.56 / 2.89** | **1.25** |
| (a) sheet, 96→48, flat | 0.70 / 0.79 | 0.65 / 0.76 / 0.97 | 0.58 |

- **What a tick costs is mostly the re-render of the views notified, not the emoji.** The
  emoji's own share is about 0.0–0.2 ms for 50 (computed: each mode minus the static baseline).
- **(b') at 96 px doubles the cost** (and was 3–5× the baseline in the busier second set). The 50
  emoji's frames are 107 MB, over GPUI's 64 MB budget for inactive atlas tiles (`window.rs:1228`).
  The cache evicts least recently used first, and a looping animation always needs the least recently
  used frame next, so frames are re-uploaded every tick. Sheets are painted every tick, so they are
  never inactive and never churn.
- **GPU and copy back:** about 9–11 ms median in every mode (reported, not judged). That is
  dominated by reading back an 1800×2200 image, which a real window doesn't do. This bench can't
  measure the cost of presenting on screen.

### Startup, decode and upload

| What | Cost | Thread | |
|---|---|---|---|
| Lottie parse (velato), per emoji | median 1.6–2.0 ms, max 12.6 ms | background | measured |
| Lottie raster, 32 px, 30 fps, all frames of one emoji | about 4 ms (all 100: 396 ms single-threaded; per frame median 0.046 ms) | background | measured |
| Lottie raster, 96 px, one emoji | about 11 ms (all 100: 1,078 ms; per frame median 0.118 ms) | background | measured |
| Decode of a small animated WebP, 32 px (the GPUI decode path), per emoji | median 4–6 ms | background (GPUI's asset loader) | measured |
| Decode of a 32 px sheet as WebP, per emoji | median 4.5–6.5 ms | background | measured |
| Decode of a 96 px animated WebP / sheet, per emoji | median 20–40 ms / 25–55 ms | background | measured |
| **Upstream 512 px animated WebP, decoded the way GPUI does** | **median 235 ms and 62 MB each (max 97.5 MB)** | background | measured |
| Upstream 512 px GIF (1f600), decoded the way GPUI does | 97 ms, 49 frames, 51 MB | background | measured |
| First upload of 50 sheets to the atlas, 32 px | about 5 ms total (0.1 ms per sheet) | **main** | computed: opening the window with sheets minus the static baseline |
| First upload of 50 sheets, 96 px | about 45 ms total (about 0.9 ms per sheet; one run 750 ms under load) | **main** | computed, same way |
| Frames (b') upload | spread across the first loop; no visible cost at 32 px, +0.8 ms per tick at 96 px | main | measured |

So the kit should spread sheet uploads out: at most about 2 new 96 px sheets per frame, with the
rest showing the still until loaded (estimated from 0.9 ms per sheet).

### Memory (decoded RGBA, held twice: in the `RenderImage` on the CPU, and in the atlas)

| | Per emoji | 50 on screen | All 100 | |
|---|---|---|---|---|
| 32 px frames | 235 KB | 11.8 MB | about 24 MB | measured (50); computed (100) |
| 32 px sheet (includes empty cells) | 305 KB | 15.3 MB | about 31 MB | measured / computed |
| 96 px frames | 2.1 MB | 107 MB (**over the 64 MB inactive budget: churn**) | about 214 MB | measured / computed |
| 96 px sheet | 2.7 MB | 137 MB | about 275 MB | measured / computed |
| Upstream 512 px WebP through `img()` | 62 MB (median) | about 3.1 GB | n/a | measured (per emoji) / computed |

So the kit needs an LRU byte budget for each size (for example 32 MB). Only emoji that are playing
hold a sheet, and stills come from the font or a one-cell image.

### Asset and binary size for 100 emoji (the 100 most popular; all measured except the 881 line)

| Format | Size |
|---|---|
| Lottie JSON, raw / gzip -9 | 4.80 MB / **0.60 MB** |
| Upstream 512 px animated WebP | 51.1 MB |
| Upstream 512 px GIF | 126.7 MB |
| 32 px, 30 fps: animated WebP (lossy q80) / sheet PNG / sheet WebP lossy / sheet WebP lossless | 3.83 / 11.88 / 3.46 / 3.72 MB |
| 96 px, 30 fps: animated WebP (lossy q80) / sheet PNG / sheet WebP lossy | 11.21 / 57.37 / 12.84 MB |
| Binary added by velato + vello_cpu + serde_json (stripped, compared with a probe using only `image`) | **≤ 0.73 MB** |
| All 881 animated emoji as gzipped Lottie (computed from the 100) | about 5.3 MB |

Animations: 1.0–4.25 s, median 2.33 s; 60 fps Lottie, 140 frames median. At 30 fps, 7,287 frames for
100 emoji. 98 of the 100 use track mattes, all 100 use gradients, 23 use precomps, 3 use masks, 1 uses
expressions and 2 have image layers with no image assets. Velato drew all 100 without errors. The
sheets checked by eye (1f600, 1f979, 1fae3, 1f631) match the upstream animation. The one using
expressions (1f619) was not checked individually.

## How GPUI 0.3.16 handles animated images (read in the source)

- `img()` (`elements/img.rs`):
  - Sources are `ImageSource::{Resource, Render(Arc<RenderImage>), Image, Custom}`.
  - GIF and WebP are decoded by `ImageAssetLoader` on the background executor, **every frame at full
    size**, RGBA swapped to BGRA (`platform.rs:3563-3610`).
  - APNG is decoded as a still PNG (first frame only).
  - Frames advance in `request_layout` by each frame's delay, and only if:
    - the element has an **id** (`global_id.is_some()`); without `.id()` it stays on frame 0;
    - **`window.is_window_active()`** (focused): an unfocused but visible window freezes;
    - **not `cx.reduce_motion()`**: it freezes on whatever frame it was on, not a chosen still.
  - While animating it calls `window.request_animation_frame()` in every layout. That notifies the
    current view on the next frame, so the view **and all its ancestors** (`window.rs:2793`)
    re-render at the **display rate** (60 or 120 Hz), not the GIF's rate (about 30 fps for Noto).
    Compared with a 30 fps clock, that is 2–4× the main-thread work (estimated). `with_max_fps`
    doesn't apply.
- `RenderImage` (`assets.rs`) holds `SmallVec<[Frame; 1]>` and its delays. Each `(image id, frame)`
  is its own atlas tile.
- `paint_image(bounds, image_bounds, ..)` (`window.rs:5857`) crops to `bounds ∩ image_bounds` and
  computes the sub-tile, so **sprite sheets work with no GPUI change**. Atlas textures are 1024²;
  larger tiles get their own texture, up to 16384² (`gpui-pre-apple/metal_atlas.rs`). The upload
  (`replaceRegion`) runs on the main thread during paint.
- The atlas cache (`window.rs:1228-1440`):
  - After each frame, tiles not painted become inactive. Inactive bytes over 64 MB are evicted,
    least recently used texture group first.
  - Images whose frames total more than 64 MB are evicted as soon as they're inactive.
  - Dropped `Arc<RenderImage>`s are reaped. `window.drop_image` frees one now.
- Scene-level animation (`scene.rs:89-130`) moves only monochrome sprites (SVG). There is **no
  GPU-only path for colour images**: every emoji frame change is a re-render of its view path.

## Visibility and reduce motion

| Situation | `img()` | Kit clock (proposed) |
|---|---|---|
| Row scrolled off in `list()` or `uniform_list` | Automatic: not rendered, so no frame requests | Automatic: not painted, so it doesn't re-register |
| Clipped inside a non-virtual `overflow_scroll` div | **Keeps animating** (still laid out) | Registers only if `bounds` meet the content mask at paint |
| Window minimised, occluded or on another Space (macOS) | Automatic: occlusion stops the display link (`gpui-pre-macos/window.rs` `window_did_change_occlusion_state`), so no frames | The timer pauses through `observe_window_visibility`, so there are no idle wake-ups either |
| Window covered on Windows, or Linux without `suspended` | Keeps drawing (no occlusion signal, per `platform.rs:86-106`) | Same limit; also pauses when the window isn't focused |
| Window not focused | Freezes (`is_window_active`) | Pause (Discord does this too) |
| Reduce motion | Freezes on its current frame | Never starts; shows the still |

**Still frame:** an animation's first frame is not the static glyph's pose (1f600 starts on a slight
smile; 1f631 starts before the scream). For a still, use the **static Noto Color Emoji** image, or
better, a **rest frame** per emoji that the build picks (the frame closest to the static glyph), so
playback starts and ends there without a jump (proposed, not measured).

**Limits:** at most 8 playing at once (the §7.4 Leaf rule); a ninth shows its still. Play once on
arrival or add; loop only while hovered. Because the clock is shared, the cost depends on how many
views it notifies, not on how many emoji are playing.

## Cost class for §7.4

- The emoji's own drawing is **Leaf** (≤ 0.2 ms for 50, measured).
- A clock tick, though, re-renders the views it notifies and their ancestors, so its real class is
  that of the **smallest view holding the playing emoji**:
  - **Row** (≤ 2 ms) if message rows are cached views and only the playing rows are notified
    (0.62–0.68 ms measured with 10 rows notified);
  - **Region** (≤ 3 ms, one at a time) if the clock notifies the message list (0.70–0.87 ms measured
    for this bench's 14 simple rows; v1's full app redraw is 1.12 ms median).
- Either way, **(a) sheets and (b') small frames stay within Leaf/Row and far under the 8 ms
  frame** at medians. The p99 is ≤ 3.4 ms even under heavy machine load. The exceptions are (b') at
  96 px (atlas churn) and `img()` on upstream 512 px files (RAM).

## What the kit must build (K20; D6 decides the policy)

1. **`EmojiAssets`:**
   - Bundled gzipped Lottie for the chosen subset, plus a codepoint → asset table.
   - Rasterises with velato + vello_cpu on the background executor at the device pixel size, using
     `try_append` (never `append`, which panics). Output: one sheet `RenderImage` per (emoji, px),
     with the BGRA swap.
   - In-flight dedupe, an LRU byte budget, and `window.drop_image` on eviction.
   - At most about 2 new large sheets uploaded per frame.
2. **`EmojiClock`** (a global):
   - One timer at a motion token's fps (30).
   - Runs only while some emoji registered as playing and visible in the last painted frame, the
     window is visible and focused, and `!cx.reduce_motion()`.
   - Each tick notifies only the registered views (`window.current_view()` recorded at paint), then
     clears; elements re-register when painted.
3. **`AnimatedEmoji` element:**
   - A fixed box (so the reaction pop's size change doesn't move the layout).
   - Draws the still or rest frame, or the current cell via `paint_image` with offset image bounds.
   - `PlayMode::{Once, WhileHovered, Loop(n)}`, with playback state owned by the caller and keyed by
     message id, so virtualised rows don't replay (§7.1.9).
   - Registers only when inside the content mask; the cap of 8 is enforced by the clock.
4. **Static path:** the Noto Color Emoji font (OFL) for emoji in text and for stills. Animated emoji
   appear only where an emoji is its own element: reaction chips, emoji-only (jumbo) messages, the
   picker on hover, and composer suggestions.
5. **Build step (xtask):**
   - Fetch or pin the Lottie subset and gzip it.
   - Compute the rest frame per emoji.
   - Write the attribution notice (CC BY 4.0) for the About screen.
6. **Tests:**
   - Render count: a tick re-renders only the registered views.
   - Reduce motion: no timer, still frame.
   - Clipped or off-screen: no registration.
   - A `bench-emoji` like this spike's, judged at ≤ 1 ms per tick for the emoji's share.

## Licences

- **Noto Animated Emoji: CC BY 4.0.**
  - The official FAQ at https://googlefonts.github.io/noto-emoji-animation/ (text in its
    `bundle.js`) says: "Animated Noto Emoji is licensed under CC BY 4.0. See the full license for all
    details." It links https://creativecommons.org/licenses/by/4.0/legalcode. The same FAQ says:
    ".json and 512x512 .avif, .webp, and .gif are available."
  - Google's announcement (2022-09-13) says: "The artwork is available under the CC BY 4.0 license."
    https://developers.googleblog.com/updates-to-emoji-new-characters-new-animation-new-color-customization-and-more
  - Assets: `https://fonts.gstatic.com/s/e/notoemoji/latest/<codepoint>/{lottie.json,512.webp,512.gif}`.
    The list is `https://googlefonts.github.io/noto-emoji-animation/data/api.json` (881 icons).
  - **This is a content licence, not OSI.** It is acceptable as content with attribution in About
    (as with DB-IP); the attribution must name Google and the licence, and say the files were
    modified (re-rendered).
- **Noto Color Emoji (static):** fonts under SIL OFL 1.1; tools and most images under Apache-2.0.
  https://github.com/googlefonts/noto-emoji
- **Fluent Emoji Animated (Microsoft): MIT.**
  https://github.com/microsoft/fluentui-emoji-animated ("Animated PNGs, size 256x256px"; 447 animated
  emoji; about 1.3–2.0 MB each; about 5 GB in Git LFS). The static set is
  https://github.com/microsoft/fluentui-emoji (MIT). It is 3D, unlike Noto, and APNG, which GPUI
  shows as a still.
- **Software, all OSI:**
  - velato 0.13.0 (Apache-2.0 OR MIT), https://github.com/linebender/velato
  - vello_cpu 0.5.0 and vello_common 0.5.0 (Apache-2.0 OR MIT)
  - their dependencies: kurbo, peniko, color, fearless_simd, bytemuck, guillotiere, etagere,
    hashbrown, serde_json and others (MIT, Apache-2.0, Zlib, Unicode-3.0)
- **Rejected:**
  - dotlottie-rs (MIT): bundles C++ ThorVG through bindgen, and its build script downloads files
    (`minreq` build-dependency).
  - rlottie (MIT bindings): needs the system C++ rlottie library.
  - thorvg-rs (MIT): a C++ build.
  - lottie-rs: GPL-3.0, not allowed.

## Couldn't measure, and why

- **`img()`'s animation cost:** the headless window is never "active" (`TestWindow::is_active`
  returns false), so `img()` never advances. Its display-rate re-rendering is read from source; the
  2–4× is an estimate.
- **On-screen presentation, frame pacing and power:** headless only (no window opened, per the
  rules). The GPU column is dominated by the copy back.
- **Windows and Linux:** macOS M1 only.
- **Quiet-machine tails:** load average 12–45 the whole time. Medians are stable across runs; p99 and
  max are not.
- **Visual check of all 100 velato renders:** only 4 were looked at, and the one using expressions
  wasn't.
- **The real v2 message list's re-render cost:** v2 doesn't exist yet. The bench's rows are simpler
  than real ones, so the tick cost in the real app will be about one re-render of whatever view the
  clock notifies.

## Files

- `src/lottie.rs`: the velato → vello_cpu `RenderSink`.
- `src/bin/prep.rs`: rasterising, sheets and frames, and the upstream decode timings.
- `src/bin/bench.rs`: the headless GPUI bench (modes `frames`, `sheet`, `static`, `img`; structures
  `flat`, `rows`).
- `encode.sh` (img2webp and cwebp), `run-matrix.sh`, `run-repeat.sh`.
- Logs: `prep.log`, `encode.log`, `matrix.log`, `repeat.log` (the main table), `repeat2.log` (busier).
- `shots/`: rendered bench frames. `assets/`: downloaded upstream files (data only).
- `out/`: generated sheets and WebPs (the frame PNGs were deleted; regenerate them with `prep`).

## Independent verification (2026-12-09)

Seven claims were checked by two independent skeptics each, against the gpui-pre 0.3.16 source, crates.io and Google's pages. All seven hold (14 of 14 votes, high confidence). Refinements the kit (K20) and D6 must carry:

- `img()` also stops animating under reduce motion, and its frame request marks the innermost rendering view dirty; with non-cached ancestors most of the window re-renders each display frame.
- The atlas "too big" test is one frame's bytes × frame count against 64 MiB (whole-texture bytes for frames over 512 px); flagged frames are evicted at once, others by texture group, least recently used first.
- A sprite cell needs no content mask: `paint_image(cell_bounds, sheet_bounds_offset, …)` crops to the overlap. The sampler is linear, so pad each cell with a 1–2 px gutter to stop the neighbour bleeding in at fractional scales.
- `drop_image` may free a tile one frame later. GPUI doesn't re-export `image`: depend on the same `image` 0.25. Frames are straight alpha, BGRA.
- `velato` must be used with `default-features = false` (its default pulls the GPU `vello` and `wgpu`); choose `vello_cpu` features explicitly. A few dependencies are Zlib or Unicode licensed (permissive, OSI-approved).
- CC BY 4.0 attribution in About must name the creator (Google, Noto Emoji), say the files are modified (re-rendered), state the licence with a link, link the source where practical, and keep the warranty disclaimer reference. The Lottie canvas is 1024 × 1024; the raster files are 512 × 512.
