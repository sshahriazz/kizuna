# GPUI's official crates: what changed and what we take (2026-12-18)

Read on 2026-12-18 from gpui.rs (every docs page: installation, the concepts
pages, accessibility, the four platform pages, release notes, migrations,
versioning, troubleshooting, examples), crates.io, the GitHub repo
`zed-industries/gpui`, and the published sources of `gpui-pre` 0.3.16,
`gpui-pre-platform` 0.3.16, `gpui` 0.3.0 and `gpui_platform` 0.3.0 (diffed
locally). Usage counts are from a grep over `apps/`, `client/` and `features/`
on `main` at `3e18f85`.

**Decision (owner, 2026-12-18):** we stay on `gpui-pre` 0.3.16 for now. We move
to the official crates later, as one upgrade (worklist **U1**): at the same time
every other workspace crate goes to its latest release and the code is updated
for all of them. Leak checks in the view tests (**U2**) need no upgrade.

## What changed

- **GPUI left Zed's repo.** It now lives in `zed-industries/gpui` (Apache-2.0,
  pre-1.0, no MSRV promise; it tracks the latest stable Rust). The official
  crates are `gpui` and `gpui_platform`, both **0.3.0, published 2026-12-09**
  through trusted publishing.
- **`gpui-pre` has probably stopped.** It was a weekly republish of
  `zed@<commit>` by one Zed contributor (0.3.0 on 2026-09-03 up to 0.3.16 on
  2026-12-07). No snapshot came out on 2026-12-14. That the line has ended is
  an inference from the dates; nobody announced it. The plan's "latest weekly
  snapshot" target (CLIENT-WORK.md, Baselines) no longer holds.
- **0.3.0 is nearly our 0.3.16.** The source diff is about 1,200 lines across
  32 files, mostly renames: `scheduler` → `gpui_scheduler`, `gpui_macos` →
  `gpui_platform_macos`, `gpui_windows` → `gpui_platform_windows`, `gpui_linux`
  → `gpui_platform_linux`, `gpui_ios` → `gpui_platform_ios`, `gpui_web` →
  `gpui_platform_web`, `gpui_apple` → `gpui_platform_apple`, `gpui_wgpu` →
  `gpui_renderer_wgpu`, `gpui_d3d11` → `gpui_renderer_d3d11`. The APIs we
  lean on (`aria_*`, `A11ySubtreeBuilder`, `on_a11y_action`,
  `use_keyed_state`, `property_test`, `SpringAnimation`) are the same in both.
- **Why not 0.3.0 now:** it ships **accesskit 0.24**, while our 0.3.16 already
  has **0.25**, and we use `gpui::accesskit` directly (`Node`, `Role`,
  `TextSelection`, `TextPosition`, `NodeId`; 35 uses). Moving to 0.3.0 would go
  backwards. The release after 0.3.0 brings accesskit 0.25 (it is in the
  "Unreleased" notes).
- **iOS and web are not new to us.** `gpui-pre-platform` 0.3.16 already
  depends on `gpui_ios` and `gpui_web` for those targets. What is new is that
  they are documented (see Platforms below).

## Coming in the next release (on `main`, not on crates.io yet)

The release notes have only an "Unreleased" section (changes since 0.3.0).
Additions worth using:

| Item | Use for us |
|---|---|
| `StatefulInteractiveElement::aria_disabled` | Disabled state in the accessibility tree; fits the kit's `wire_disabled` |
| Cached views rebuilt on persistent per-subtree frame records; stale replays fixed; faster replay | May relax K10's rule (a cached view that re-renders re-renders every cached view inside it). Re-measure with `bench-app` and the render-count tests |
| `BackgroundExecutor::spawn_blocking`, `dedicated()` / `dedicated_executor()`, `ForegroundExecutor::background_executor()` | Off-thread pools for sync work (SQLCipher, keychain) instead of ad-hoc threads |
| `App::on_missing_glyphs` (macOS, Windows) | Find tofu for CJK, Greek and emoji fallback |
| `Window::set_bounds` (other displays too; resize only on Wayland, web, iOS) | Window restore across displays |
| `Application::with_image_decoder`, `ImageDecodeLimits`; the built-in decoder refuses still images over 512 MiB and animation frames over 128 MiB | Safer decoding of untrusted chat images; room for AVIF/JXL; `with_clipboard_image_preferences` |
| `BackgroundExecutor::utc_now()` | Wall clock from the scheduler's clock (testable) |
| `gpui::queue` priority queue on every target | — |
| macOS: fewer main-thread stalls on 14+ (background Metal drawables); `active_window` right for dialogs; `MenuItem::disabled` works | Smoother frames, correct menus |
| Windows: much less CPU when idle or minimised; files can be dragged out of a window; copying an image offers PNG | Battery; drag attachments out |
| Linux: text antialiasing follows the settings portal; Vulkan tried first | — |
| `links = "gpui"` | Cargo refuses two copies of GPUI in one graph, so a mismatched pin fails at resolve time |

## Breaking changes that touch our code

Counts are uses in `apps/`, `client/`, `features/` today.

| Change | Our uses | What to do |
|---|---|---|
| `ImageFormat` is no longer a `Copy` enum: `Png` → `PNG` (old names deprecated for one release, values only, not patterns); `extension()` deprecated | 2 | `==` instead of `matches!`; map `mime_type()` to an extension ourselves |
| `FontFeatures(Arc::new(vec![…]))` → `FontFeatures::new([(tag, 1)])` with `FontFeatureTag` (`"liga".parse()`, `FontFeatureTag::CALT`); read with `tag_value_list()` | 7 | Rewrite the constructors |
| Images: `RenderImage::from_frames(ImageFrame { image, delay })`; `image.frame_duration(i)`; window icons take `Arc<BgraImage>`; raster decode errors under `ImageCacheError::Other` | 12 | Animated emoji (R1) path and any icon code |
| `SvgRenderer::new(assets, text_system)`; register bundled fonts with `add_fonts` before loading SVGs | 2 | Prefer `cx.svg_renderer()` |
| Screenshots and headless rendering return `gpui::BgraImage` (BGRA8, straight alpha), not `image::RgbaImage` | 6 | Update the shots harness and the bench's copy-back; convert with `image::RgbaImage::from_raw_bgra` (needs `image` ≥ 0.25.10) before saving; then confirm the baselines are byte-identical or review them |
| `BackgroundExecutor::timer` returns `gpui::Timer`, not `Task<()>` | 15 | `.await` is unchanged; where a task handle is kept, use `executor.spawn(executor.timer(d))` |
| `App` owns the menu bar: `App::set_menus`/`get_menus`; `Menu`, `MenuItem`, `OsMenu` (no `.owned()`); `MenuItem::Action` name is a `SharedString` | 2 | Small edits in the app menu |
| `#[gpui::test]` and `#[gpui::property_test]` install `env_logger` (`RUST_LOG` filters); a test calling `env_logger::init()` panics | 0 today | Use `try_init()` if ever added |
| Windows: `Window::bounds`, `window_bounds`, `set_bounds` and `WindowOptions::window_bounds` mean the visible frame, not the client area | 3 | Saved window sizes reopen smaller once; resize to the content size after opening if a fixed content size matters |
| `TextLayout` aligns in prepaint; `index_for_position` / `position_for_index` need no manual offset; `WrapAffinity` for the caret at soft wraps | text editor | Drop manual offsets in the kit's text editor; check caret and hit tests |
| `Underline { pad }` → `wave_thickness` | 20 mentions | Only where the struct is built by hand |
| `TouchEvent` gains `timestamp: Option<Instant>` | 0 | — |
| `windows-manifest` feature moves to `gpui_platform_windows` | — | `gpui_platform` still embeds the manifest by default |
| Removed: `BackgroundExecutor::scoped`, the `screen-capture` feature, `Scene::replay`, `guess_compositor` | 0 | — |
| Font names `.ZedSans`, `.ZedMono`, `Zed Plex …` no longer alias IBM Plex / Lilex | 0 | We load our own fonts |

The migration guide (gpui.rs/docs/reference/migrations/) has before/after code
for each; go through it oldest first.

## Already in 0.3.16, unused by us (0 uses)

- `SystemNotification`: post, replace and dismiss OS notifications (S10).
  This is local notification, not push, which stays on hold.
- `ExternalPaths` / `FileDragPaths`, `DragMoveEvent`: drop files in to attach
  (S5 attachments).
- `ActivityGuard`: holds off idle sleep, for long uploads.
- **Leak detection:** feature `leak-detection` (or `GPUI_LEAK_DETECTION=1`),
  `App::leak_detector_snapshot`, `App::assert_no_new_leaks(&snapshot)`,
  `WeakEntity::assert_released()`; `LEAK_BACKTRACE=1` for backtraces. → **U2**.
- Test aids: `PENDING_TRACES=1` shows where a pending task was created when a
  test hangs; `cx.executor().allow_parking()`; "Parking forbidden" means a test
  waits on work the scheduler cannot drive.
- Dev aids: the `inspector` feature (element inspector), the `hot-reload`
  feature (subsecond), `window.use_state` for element-local state.

## Platforms

| Platform | Renderer | Needs | Notes |
|---|---|---|---|
| macOS | Metal | `gpui_platform/font-kit`; full Xcode (not only the Command Line Tools) | `runtime_shaders` compiles shaders at start instead of build time; `GPUI_SHADERS_DIR` lets non-Apple hosts cross-compile Apple targets (precompiled shader releases are on GitHub) |
| Windows | Direct3D 11, DirectWrite | MSVC build tools + Windows SDK | Release builds use `fxc.exe`; set `GPUI_FXC_PATH` if it is not found |
| Linux, FreeBSD | Vulkan or OpenGL (wgpu) | `wayland` and/or `x11`; fontconfig | Wayland if `WAYLAND_DISPLAY` is set, else X11, no fallback if the chosen one fails; file dialogs need `xdg-desktop-portal` |
| Web | WebGPU or WebGL2 | Trunk; `gpui_platform::single_threaded_web()` on stable, or the default `multithreaded` feature on nightly with `SharedArrayBuffer` (HTTPS, `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp`) | `web_init()` before running; no accessibility, IME or clipboard notes in the docs |
| iOS | — | — | "Experimental" only; no docs page, no setup, no example |

Accessibility goes through AccessKit to VoiceOver (macOS), UI Automation
(Windows) and AT-SPI (Linux, both backends). Nothing is said for web or iOS.

**For our plan (Flutter for mobile and web later, docs/CLIENT-WORK.md):**
nothing changes now. GPUI on web and iOS would mean one UI codebase, but web
has no accessibility story yet and iOS is experimental. Keeping the engine and
stores wasm-compilable (V1.C1) keeps that door open. A later spike could build
the Gallery for `wasm32` with `single_threaded_web()` and check accessibility,
IME and clipboard before anyone weighs it against Flutter; that is not on the
worklist.

## How U1 runs

1. Wait until a `gpui` release after 0.3.0 is on crates.io with accesskit
   ≥ 0.25 (check its Cargo.toml), and pick the matching `gpui_platform`.
2. In the workspace `Cargo.toml`: `gpui = { version = "=X" }` and
   `gpui_platform = { version = "=X", features = ["font-kit"] }` (drop the
   `package = "gpui-pre…"` renames); the `wayland`/`x11` features where Linux
   builds need them. Keep the exact pins (pre-1.0).
3. Upgrade every other workspace dependency to its latest release in the same
   change (`cargo update` plus manual bumps of the version requirements),
   reading each one's changelog for breaking changes.
4. Fix the code for the table above and for the other crates' changes.
5. `cargo tree -d` shows one `gpui`; `cargo deny` stays green (licences,
   bans); `just portable` still passes.
6. The full client gate: check, clippy `-D warnings`, nextest, shots (baselines
   byte-identical or reviewed), the accessibility snapshots, `bench-app` and
   `bench-list` no worse than the Baselines table. The owner checks the macOS IME
   list and `just a11y` on a real window.
7. Update CLIENT-WORK.md's "GPUI version" row and the V1.0 step.
