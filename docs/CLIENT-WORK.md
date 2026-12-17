# Client work: Kizuna desktop v2, the trackable plan

**Owner decisions (2026-12-08):**
- **The desktop UI is rebuilt from scratch as v2.** It gets better architecture, design, colour, typography, animation and components, with micro-animations for icons and emoji. v1's UI is tagged and archived.
- **v2 starts now.** v1 was built against a mock because there was no API. The server now covers everything the sample showed, so v2 is built live first, straight against it.
- **Reuse stays a requirement.** Flutter (mobile and Flutter web) comes later and must reuse v2's API integration, data layer and UI logic without a rewrite. No Flutter code is built yet.

This file is the checklist for that work: the order, the status and what "done" means. It sits beside [SERVER-WORK.md](SERVER-WORK.md). The architecture it changes is [docs/02 §15](02-ARCHITECTURE.md) and [docs/01 §6.1](01-SOFTWARE-DESIGN.md). When a step's status changes, update it here, and in ROADMAP.md if the step is part of a slice, in the same commit.

**Status:** ✅ Done · 🚧 In progress · ⬜ To do · ⏸ Waits for an owner decision

**The work order and the live status are in [CLIENT-WORKLIST.md](CLIENT-WORKLIST.md):** 101 small tasks with their dependencies, the critical path, and a schedule for parallel agents. This file explains what each step means; the work list says what to do next.

## Why v2: what v1 taught us (review, 2026-12-08)

1. **v1 was built against a mock, then wired a second time.** There was no API, so every area got a sample screen (`features/*`, about 38,800 lines). Live screens were then added beside them (`shell/server_messages.rs` and `server_channels.rs`, 4,045 lines). Two screens per area is where the lingering code came from.
2. **The client speaks a small part of the API.** The catalog (`contracts/catalog.toml`) has 94 commands, 51 queries and 78 events. The client's closed `Command` enum has 17 commands, and adding one edits about seven places. IDs are `String`s, and `BackendError::Server(String)` drops the server's error code.
3. **Orchestration is a GPUI entity.** `client/session/src/lib.rs` (1,244 lines) decides what to fetch, when to resubscribe, and how to send optimistically, retry and sign out, all through `Context<Self>`. Flutter could use none of it.
4. **The redraw model came late.**
   - The shell observes the whole session, and every shell change also notifies the cached rail and sidebar (`shell/mod.rs:502-505`, `:518`).
   - Loading animations re-render whole screen views every frame (`motion::loop_phase`).
5. **The kit's API grew ad hoc.**
   - Components take positional arguments, including the theme: `button(id, label, style, focus, theme)`. There are no shared traits.
   - The switch and checkbox replay a pre-sampled spring, so a quick double toggle jumps (`choice.rs:260-282`).
   - docs/04 §13 promises motion helpers that don't exist.
   - 143 raw sizes, colours and durations sit in screens.
6. **What went right, and stays:**
   - the server (every user-facing slice done; what remains is production, compliance, scale and integrations);
   - the contracts and the sans-IO `Backend` trait;
   - the stores (plain Rust, no clock reads);
   - rich text;
   - the real-socket tests (`live_backend_tests.rs`). A conformance suite shared by the mock and the server does not exist yet (C32 builds it);
   - the hard kit internals: text editor, virtual list, focus and accessibility tree, shortcuts, overlay stacking, contrast checker, token generator.

| Part | v2 |
|---|---|
| Server, contracts, `client-core`, the stores, `rich-text` | **Kept,** and restructured by the core track (V1.C0–C3): engine out of GPUI, topics, typed API for the whole catalog |
| Kit internals: text editor, virtual list, focus and regions, accessibility, shortcuts, overlay stack, contrast checker, token pipeline, fonts, clipboard, pane arrangement | **Ported, not rewritten,** behind the v2 kit API, each with its tests (port audit, K0) |
| Non-UI parts of the desktop app: launch and session restore, sign-in loopback, updates, logging, licences, OS access | **Ported** into the v2 app (V2) |
| Design language, tokens, every visual component, every screen, the shell | **Rebuilt from scratch** |
| v1's UI crates (`features/*`, `client/ui-gallery`, `client/ui-kit`, `apps/kizuna-desktop`) | **Archived** (V0.2), then **deleted** once nothing ported from it (P6, 2026-12-17): the tag `ui-v1` keeps it (`git worktree add ../kizuna-ui-v1 ui-v1`) |
| Release tooling (`xtask release`, CHANGELOG, dev and prod channels) | **Kept.** Desktop dev releases pause from V0.2 until V4's "usable every day" |

## What we learned (research, 2026-12-08)

### What was checked, not assumed (2026-12-08)

| Check | Result | How |
|---|---|---|
| Contracts compile for the browser | **Yes, unchanged:** envelope, messaging, conversation, directory, identity, readstate, media | `cargo check --target wasm32-unknown-unknown` |
| Rich text compiles for the browser | **Yes, unchanged** (Loro, html5ever) | same |
| Today's client logic compiles for the browser | **Yes, about 5,800 lines unchanged:** `backend.rs`, `mock_backend.rs`, `mock.rs`, `rules.rs` and the four stores (`message_store`, `channel_store`, `people_store`, `workspaces`) | the files copied into a probe crate with only their real dependencies |
| The stores read the clock (a browser panic) | **No.** They take the time as a parameter. Only `MockBackend` reads it (3 places outside tests) | grep |
| `client-core` as a whole compiles for the browser | **No.** First `getrandom` (needs its browser backend), then Tokio's networking (`mio`); likely `ureq`, `keyring`, `ring` after. **All I/O, no logic** | probe crate |
| How tied to GPUI `Session` is | **46 uses of 6 kinds:** clock (13), `emit` (14), `notify` (10), `spawn` (5), timers (2), setup (2). Moving it out is mechanical | grep |
| How tangled `LiveBackend` is | **Moderately:** protocol logic is woven through about 300 lines of async loop; the about 600 lines converting commands to and from protobuf are already plain functions; 1,659 lines of real-socket tests are the safety net | reading |
| Flutter can load a Rust library | **Yes:** Dart build hooks (formerly "native assets") are stable since Dart 3.10 (`hook/build.dart`, `CodeAsset`, `@Native`). Flutter web reaches other code through `dart:js_interop`, chosen per platform with conditional imports | current Dart and Flutter docs |
| Workspace lints allow an FFI crate | **Not as they stand:** `unsafe_code = "forbid"` (Cargo.toml). A future Flutter binding needs one explicit, small exception | Cargo.toml |

**Not checked yet** (no Dart or Flutter installed): calling Rust from Dart, the cost of crossing that boundary, and Flutter web accessibility. Step F.1 checks them before any Flutter-facing design is fixed.

### What GPUI rewards (read in gpui-pre 0.3.15's source, 2026-12-08)

Paths are relative to the `gpui-pre` crate.

1. **A `notify` re-renders the view and every view above it** (`window.rs:2570-2581`). A view embedded with `.cached(style)` is reused only when it wasn't notified itself. Its layout comes from the given style, not from its contents (`view.rs:252-256`, `view.rs:544-550`).
   - A cached view that shows a model must observe that model and notify itself. Notifying the model alone doesn't touch the cache (`examples/view_example/example_editor.rs:49-61`).
2. **Some events redraw the whole window and bypass every cache** (`window.refresh()`, `window.rs:2741-2746`):
   - a mouse-down on any clickable element (`elements/div.rs:3075`);
   - a focus change (`window.rs:2782`);
   - a resize (`window.rs:3182`);
   - drag and drop;
   - turning reduce motion on or off.

   So a full redraw is what every click costs; cached frames are not the only budget.
3. **`with_animation` asks for the next frame and re-renders its view (and the views above it) each frame** (`elements/animation.rs:497`, `window.rs:3103-3106`).
   - `with_max_fps` and `with_steps` thin that out.
   - An SVG's timed transform moves it with no re-render at all (`elements/svg.rs:74-83`).
   - Divs have no transform: moving one is a layout change.
   - Springs (`with_spring`) can be retargeted and keep their velocity (`elements/animation.rs:132-170`).
   - There is no exit API: an element animating out has to stay mounted until its exit ends.
4. **Reduce motion is honoured by `with_animation`, springs, SVG transforms and GIFs.** A hand-written `request_animation_frame` loop must check `cx.reduce_motion()` itself (`window.rs:3098-3102`).
5. **Lists come in two kinds:**
   - `list()` keeps measured heights. It offers bottom alignment with tail follow for a chat log, `splice` that keeps the reader's place when history is prepended, and `remeasure_items` for edits and late images (`elements/list.rs:149-155`, `:489`, `:403-411`).
   - `uniform_list` measures one row and skips per-row layout. It suits members, channels and search results (`elements/uniform_list.rs:1-5`).
6. **Cost:**
   - Text shaping is cached across frames by text and style (`text_system/line_layout.rs:817-824`).
   - Big shadow blurs cover three times their radius (`window.rs:5027-5032`).
   - Images are decoded at full size with no downscaling (`platform.rs:3462-3486`).
   - A visible GIF draws every frame.
   - A `RenderOnce` component has no cache of its own: it renders whenever its parent does.
7. **Measuring:** the `profiler` feature gives per-view draw times, frame phases, a hang detector and an on-screen frame-time overlay (`profiler.rs:789-880`, `debug_overlay.rs`).

### What we take from other kits (2026-12-08)

- **Zed's `ui`, `theme`, `editor` and `component` crates:** GPL-3.0-or-later and not published, so ideas only, never code. The ideas worth taking:
  - small shared traits (`Disableable`, `Toggleable` with three states, `Clickable`) and a prelude;
  - a semantic colour enum that discourages raw colours;
  - status colours with a foreground, background and border;
  - a per-person hue palette with the local user's hue reserved;
  - a component registry that drives previews;
  - short motion (at most about 150 ms, hover instant).
- **gpui-component 0.12–0.13 (GPUI Kit, Longbridge):** Apache-2.0, and it pins the same `gpui-pre`. ADR 024 rejected it as *the* kit, and R2 (V1.G) as a dependency for complex widgets; the kit copies a few of its parts. Patterns worth taking:
  - a fixed state order (instance styles, then value states, then disabled last), pinned by tests;
  - a `Presence` helper (entering, present, exiting, absent) that keeps an element mounted until its exit animation ends;
  - transition state owned by the caller, so a virtualised row that scrolls out and back doesn't restart its animation;
  - a reduce-motion policy for each transition (movement finishes, fades continue);
  - retargetable springs for the switch knob and the tab indicator;
  - motion tokens on the theme.
- **Motion and colour practice** (Apple HIG, Material 3, Linear, Radix):
  - avoid motion on frequent interactions;
  - keep movement apart from fades;
  - exits are shorter than entrances;
  - under reduce motion, replace movement with short fades and tighten springs;
  - keep the saturated accent to small areas;
  - give each step of a colour scale one role.

## Where we are going

```
contracts/*              wire protocol and catalog, shared with the server (unchanged)
client/                  ── PORTABLE: no gpui, no sockets, threads, clock or keychain; CI-compiled for wasm32
  core          domain types (a message's body with its render form, C31), Backend trait,
                MockBackend (test fixtures), rules
  protocol      sans-IO connection (handshake, heartbeat, backoff, outbox, resend, resume),
                one module per context covering the whole catalog, typed IDs, ApiError{code};
                reads each body into its render form as it decodes (C31)
  store         Workspaces, Channels, Messages, People, …, derived values (unread defined once)
  engine        orchestration: intents in → effects + changed topics out
  view          view models: message rows, day dividers, sidebar sections, labels, a11y text;
                the render form re-exported from core for rows to hold, never parsed here
  rich-text     editor model (unchanged; already portable)
client/host-native       ── I/O: socket thread (tokio-tungstenite + rustls), HTTP, keychain,
                            sign-in loopback, later the SQLite + SQLCipher cache
client/session           ── the GPUI binding, thin: drives the engine, one small entity per topic
client/ui-kit (v2)       ── tokens v2 → theme; components with shared traits; motion; ported internals;
                            parts of gpui-base copied in (V1.G)
client/ui-gallery (v2)   ── every component, every state, theme and density; driven by the registry
features/* (v2)          one crate per area: screens drawn from view models and the kit only
apps/kizuna-desktop (v2) composition root: windows, launch, update, wiring; no screen logic
(tag ui-v1)              v1's UI: archived in V0.2, deleted 2026-12-17 (P6); only the tag keeps it
```

Dependencies point one way: `features → session → engine → store / protocol / view → core → contracts`, and `features → ui-kit`. When Flutter arrives it replaces `session`, `host-native`, `ui-kit` and `features` only; everything marked portable is reused as is.

### Design rules

**Minimal**
- The desktop engine stays on the main thread, driven by GPUI timers as `Session` is today; the socket thread decodes. No actor runtime, snapshot copying or serialization layer on desktop. Those are built only when Flutter needs them (F.2).
- No state-management framework and no dependency-injection container: plain structs, small traits for I/O (ports), wiring in the app.
- A port (trait) is written when its first real use arrives, never ahead of it.
- **Ready for either Flutter binding without building one:** the engine's intents, topics and view models are plain data (no closures, no references into stores, no GPUI types) and `Send`. flutter_rust_bridge can then translate them to Dart as they are, or each maps one-to-one to a protobuf message for raw `@Native`. View models describe a visible window, never a whole store, so what crosses the boundary stays small.

**Performance**
- **Redraws by topic.** The engine reports which topics changed after each poll: `Connection`, `Account`, `Workspaces`, `Channels(ws)`, `Messages(ch)`, `People`, `Outbox`. A view wakes only for the topics it reads.
- **One wake-up per topic per poll**, however many events arrived.
- **Incremental rows.** Rows are rebuilt from the list diff (today's `entries` + `diff`), never all at once; measured heights stay in the kit's virtual list.
- **Heavy work off the UI thread:** protobuf decoding and rich-text parsing run on the socket thread (bodies since C31: each parsed once per message version by the protocol as it decodes, its render form shared by every copy; the form's types are in `client-core`, which the protocol, the stores and the hand-over all reach, and `client-view` re-exports them).
- **Bounded hand-over** between socket and engine; overflow resyncs, the way the server handles slow sessions.
- **Cached regions, thin parents.** Each region is an entity view embedded with `.cached(style)`, observing only the topics it shows: rail, sidebar, header, message list, composer, members and status bar. A `notify` re-renders every view above it, so the parents' `render` stays thin.
- **A full redraw is budgeted too:** clicks, focus changes and resizes bypass every cache.
- **Animation lives in small views.**
  - Loops (spinner, typing dots) use an SVG timed transform or `with_max_fps`, never a frame request in a big view.
  - Motion animates opacity and colour before size and position.
  - Frequent actions (hover in dense lists, selection, typing) are instant or within 80 ms.
- **Lists by kind:**
  - the message log uses `list()`, bottom-aligned, with `splice` for history and `remeasure_items` for edits and late images;
  - fixed-height rows (members, channels, search) use `uniform_list`.
- **Images** are scaled down off the main thread before they are drawn, and freed from the atlas when they leave. No large shadow blurs.
- **Measured:** `just bench-app` (cached frames and a full redraw) and `just bench-list` before and after, with GPUI's `profiler` feature for per-view draw times. A step may not make them worse.

**Robustness**
- The protocol is a state machine tested with a fake clock (backoff, heartbeats, outbox, resend, resume). The real-socket tests stay.
- Typed IDs (`Id<Channel>` over 16 bytes), parsed once at the edge.
- `ApiError { code, message, retry_after, error_id }`, and one retry policy in the engine. Checks made on the device are a separate `Refusal`.
- Lifecycle intents: `Suspend`, `Resume`, `NetworkChanged`. The desktop wires sleep/wake and network change; mobile will need the same.
- Portable crates deny `unwrap`, `expect`, unchecked indexing and `panic!` outside tests: a panic in the engine takes down the main thread.
- `tracing` in portable crates, never `eprintln!`; each app installs its own logger.

**Maintainability**
- Files at about 500 lines or less (the owner's rule, 2026-12-06): new files never exceed it, and a touched file is split as part of the change.
- One file per server context for commands and wire mapping, so a new command never edits a shared `match`.
- Portable logic is tested as plain Rust (nextest, no windows); GPUI tests cover only wiring and drawing.
- **Live first.** Every v2 screen is built against the real server through the engine. `MockBackend` is a test fixture (engine and screen tests, the Gallery, `just shots`), never a second UI.
- **No v1 code is copied without review.** What is ported is listed in V1's port audit, and lands behind the v2 API with its tests.

## The gate: a step is done only when all of this holds

1. **Nothing visible changes unless the step says so.** The accessibility snapshots and `just shots` pixel diffs are unchanged, or changed on purpose and reviewed. A new or changed screen also passes K7's look-and-feel review against design language v2.
2. **Layers hold.** `cargo xtask check-boundaries` and `just portable` (wasm32 check of the portable crates) pass. No gpui, sockets, threads, clock reads or keychain in portable code.
3. **Tests at every level:**
   - portable logic tested without windows, with a fake clock;
   - GPUI tests for wiring only;
   - the conformance suite (mock and the real server, from C32 on) for every command touched;
   - the real-socket live tests.
4. **Not slower.** `just bench-app` and `just bench-list` are no worse than the recorded baseline. No new work per event on the main thread.
5. **Checks pass:** nextest, clippy `-D warnings`, fmt, `just ledger`, `cargo machete`, `just deny`. New and touched files at about 500 lines or less.
6. **Nothing half-built stays.** A step deletes what it replaces in the same commit. Once a kit API is in use, changing it follows the same three steps: the new API beside the old one, screens moved one crate per commit, the old API deleted.
7. **Docs agree:** this file, docs/02 §15 (and ROADMAP when the step is part of a slice) updated in the same commit. Committed locally; no push until the owner says.

Builds follow the machine-heat rule: `CARGO_BUILD_JOBS=2`, `--test-threads 2`, no back-to-back full gates.

## Baselines

| Measure | Now | Target | Phase |
|---|---|---|---|
| Catalog entries with a client path (commands / queries / events) | 80 / 43 / 66 by `just ledger` (C25, 2026-12-10: identity, directory, access, conversation, messaging, read state, media, audit and compliance complete, compliance's 14.3–14.7 waiting for their contract; was 77 / 41 / 64 after C20, 59 / 35 / 46 after C24, 54 / 34 / 46 after C23, 51 / 31 / 41 after C22, 38 / 20 / 27 after C21, 25 / 13 / 16 after C19, 11 / 7 / 9 before it) | all 94 / 51 / 78 | V1.C3 |
| Lines in `client/session/src/lib.rs` | 347 (C14, 2026-12-10; was 1,244: the logic moved to `client/engine`, the binding split into `effects`, `live`, `reads` and `views`) | ≤ 400 (a thin binding) | V1.C1 |
| Raw sizes, colours and durations in v2 screens | n/a | 0 from the first screen (a hard check, not a ratchet) | V1.8 |
| Files over 500 lines in v2 crates | n/a | 0 (new files ≤ 500) | every phase |
| Client logic checked for wasm32 in CI | 0 lines (5,800 checked by hand) | all portable crates | V1.C0 → V1.C3 |
| v1's frame times, the floor v2 must beat | on 0.3.15, 2026-12-08, median / p99 / max in ms. `bench-app`: typing 0.70 / 1.13 / 3.10; pointer 0.46 / 0.64 / 2.89; switching 2.74 / 9.61 / 10.20; panels 1.15 / 3.37 / 4.70; full redraw 1.12 / 1.21 / 1.25; history (100,000 messages) 1.47 / 2.78 / 5.98. `bench-list` frame work 1.07 / 1.85 / 2.89 (GPU and copy back, not judged: 6.28 / 9.03 / 37.50). 237 shots accepted, copied to `target/ui-v1-reference-shots/`. **v2's shell** (T5, 2026-12-17, `bench-app`): connection update (cached) median 0.12 / p99 0.27 / max 0.35 ms against v1's typing 0.70 / 1.13 / 3.10; pointer 0.05 / 0.33 / 0.36 (v1 0.46 / 0.64 / 2.89); switching 0.34 / 0.56 / 0.85 (v1 on 0.3.16 1.52 / 5.92 / 8.00); panels 0.14 / 0.33 / 1.03 (v1 1.15 / 3.37 / 4.70); full redraw 0.36 / 0.55 / 0.56 (v1 1.12 / 1.21 / 1.25); typing and history wait for the composer and the message list (F-T5) | v2 at or below v1 on every measure | V0.1, then every phase |
| GPUI version | `gpui-pre` 0.3.16 (P3, 2026-12-08; same or faster than 0.3.15: switching 1.52 / 5.92 / 8.00, history 1.36 / 1.94 / 2.34, `bench-list` 0.71 / 1.13 / 1.49; typing, pointer and redraw p99 within a few tenths of a ms; 237 shots byte-identical) | the latest weekly snapshot | V1.0, then weekly |

## V0. Freeze v1 and design v2 (no app code)

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | V0.0 | Review, research and feasibility checks (this file's first two sections) | 2026-12-08 |
| ✅ | V0.1 | **Freeze v1.** Record v1's numbers as the floor v2 must beat: `just bench-app` (cached frames and a full redraw), `just bench-list`, and a `just shots` set kept as a visual reference. Tag the commit `ui-v1` (tagged locally 2026-12-08 at `fc2b231`, v1 on GPUI 0.3.16). **Running v1 from the tag:** `git worktree add ../kizuna-ui-v1 ui-v1`, then in that folder `just desktop` (the app, against `KIZUNA_SERVER_URL`, default http://127.0.0.1:7400) or `just gallery` (the kit's Gallery); `just bench-app`, `just bench-list` and `just shots` work there too. It builds into its own `target/`, so expect a full build; remove it with `git worktree remove ../kizuna-ui-v1` | Tag exists; numbers in the table |
| ⬜ | V0.2 | **Archive v1.** Move `features/*`, `client/ui-gallery`, `client/ui-kit` and `apps/kizuna-desktop` to `archive/ui-v1/`, outside the workspace. Remove their justfile recipes and CI jobs, pause the desktop's dev releases, and adjust `check-boundaries` and the ledger test so the workspace is green without them. `client/core`, `client/session` and `client/rich-text` stay. A v1 build stays possible from the tag | Workspace builds and tests green without v1; the release job skips the desktop |
| ⬜ | V0.3 | **What v2 must have.** `docs/design/screen-inventory.md` and the catalog are the completeness list: nothing v1 showed goes missing unless the owner drops it. v1's look is reference, not spec | Inventory reviewed; every item has a v2 phase |
| ⬜ | V0.4 | **Design language v2** (docs/04 rewritten, v2.0, with the research above). **Identity:** a fully new identity (owner, 2026-12-08), chosen from three directions, each shown as a local HTML page with a sample chat screen. **Colour:** one OKLCH palette in that identity (no saturation setting), a role for each scale step, status triplets, per-person hues. **Typography:** a static-font type ramp; GPUI's text system doesn't use variable axes. **Also:** spacing, density and depth. **Motion:** movement apart from fades, durations, springs, the reduce-motion rule for each, and the choreography. **Iconography:** an icon micro-animation catalogue, built from SVG transforms that cost no re-render. **Emoji:** the set, its licence and how it animates (V0.7). **Components (§9) and states (§10).** Tokens: `design-tokens.json` v2, generated and contrast-checked | docs/04 v2.0; tokens generated; contrast checks green |
| ⬜ | V0.6 | ADRs in docs/02 §17: 038 portable client core (was C0.2; docs/02 §15 and docs/01 §6.1 brought in line); 039 desktop v2 (live first, kit v2, the rendering model, the archive); ADR 024 amended for gpui-component (was G0) | ADRs merged |
| ⬜ | V0.7 | Throwaway spikes, each measured and written up here. **(a) Animated emoji:** GPUI plays GIFs, but each visible one draws every frame; the best open animated set (Noto) is Lottie, which GPUI can't play. Compare sprite sheets, GIFs limited to visible and hovered, and a small Lottie renderer, on frame time and licence. **(b) gpui-component:** step G1. **(c) The catalog in the client:** write two contexts by hand, then decide whether a generator (`xtask`, from the protos and the catalog) pays off. **Verdict (c), C19, 2026-12-10: no generator; the other contexts are written by hand, in the same shape.** Identity and directory took 27 new wire entries (14 commands, 6 queries, 7 events), plus 5 entities and 2 derived values, in about 7,000 added lines: about 150 lines of code and 110 lines of tests per wire entry. Only about 35 of each entry's 150 lines are mechanical: the `Command`/`Reply`/`Push` variants, the wire arm, the builder in `requests.rs` and the retry kind's row. The other 115 are judgement a generator can't read from the protos: the core type and its checks against the contract's rules (most core shapes differ from their protos: typed IDs, enums, optional fields, nested listings), what the mock does, how the reply and the event change the store (keep what joined since the ask, latest-wins reorder, a kick versus a leave), the retry kind, and the intent's checks. The tests are per entry and per rule. 169 wire entries remain (69 commands, 38 queries, 62 events: access 42, messaging 38, conversation 31, integration 18, compliance 18, readstate 11, media 7, audit 2), plus 38 entities. A generator would save about 35 × 169 ≈ 5,900 of some 42,000 lines (about 14%). It would cost an `xtask` that reads the descriptors and the catalog, a mapping table for every field whose core shape differs, and hand edits wherever the mapping needs judgement. The Rust exhaustive matches (`kinds.rs`, the `Command` enums) and `just ledger` already catch a missing entry. Flutter reuses these crates (ADR 038), so the mapping is written once. Revisit only if a context costs much more per entry than identity and directory did | A verdict per spike in this file |

## V1. Foundations: the core track and the kit, side by side

Two tracks that touch different crates, so two agents can work on them at once (the machine-heat limit). Nothing in V1 draws an app screen.

### V1.0 GPUI current

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | V1.0 | Bump `gpui-pre` and `gpui-pre-platform` to 0.3.16. The API diff was checked on 2026-12-08: the one changed item we use, `run.glyphs[…]` in the ported text editor, still works through `Deref`. From then on, each Monday's release gets its own commit through the gate, and gpui-component follows (it pins an exact `gpui-pre`) | On 0.3.16; gate green |

### V1.C0 Guardrails

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | C0.3 | Split `client-core` (done 2026-12-09, work-list C1; PKCE settled 2026-12-10 in C14: the host supplies the randomness, `getrandom` on the desktop, and the engine makes the secrets and hashes the challenge with `sha2`, pure Rust; `kizuna_client_engine::sign_in`). New `client/host-native` takes `live_backend` (and its tests), `gateway`, `health`, the HTTP and loopback parts of `sign_in` and `invite_preview`, the keychain `Vault`, and the file I/O of `prefs`. `client-core` keeps the types, the `Backend` and `Vault` traits, `MockBackend`, `rules` and `mock`. `MockBackend` takes the time from its caller (its 3 clock reads go). Decide where PKCE's hashing and randomness live: a pure-Rust crate checked for wasm32, or a port | `client-core` has no I/O dependency; all tests green |
| ✅ | C0.4 | Mark portable crates with `[package.metadata.kizuna] portable = true`. `check-boundaries` refuses them gpui, gpui_platform, Tokio's `rt`/`net`, tungstenite, ureq, reqwest, keyring, rusqlite and rustls. Its source scan (like the token check) refuses `Instant::now`, `SystemTime::now` and `std::thread` in their non-test code | A probe dependency on gpui in `client-core` fails the check |
| ✅ | C0.5 | `just portable`: `cargo clippy --target wasm32-unknown-unknown` of every portable crate. Add `targets = ["wasm32-unknown-unknown"]` to `rust-toolchain.toml` so every machine and CI has it; run in CI. If a portable crate ever needs randomness, enable `getrandom`'s browser backend for wasm32 only | CI job green on `client-core` and `rich-text` |
| ✅ | C0.6 | Strict lints for portable crates: forbid `unwrap_used`, `expect_used`, `indexing_slicing`, `panic` outside tests | Clippy green |

### V1.C1 The engine and stores out of GPUI

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | C1.1 | `client/store` (done 2026-12-09, work-list C2; package `kizuna-client-store`): move `Messages`, `Channels`, `People`, `Workspaces` and their tests from `client/session`, unchanged. `kizuna_session` re-exports them, so features don't change | Moved files compile for wasm32; tests green |
| ✅ | C1.2 | `client/engine` (done 2026-12-10, work-list C13 and C14; every command the app sends is an intent, built in `requests.rs`; preferences and sessions-list topics; PKCE's secrets): an `Engine` holding the backend, the stores and the account. It takes intents (`OpenChannel`, `SendMessage`, `LoadOlder`, `SignedIn`, …), `poll(now)` and `next_wake()`, and returns what changed (topics), effects (HTTP calls, saving or clearing the session, announcements) and replies. The logic of `Session::apply`, `settle_stores`, `status_changed`, `slowed`, `subscribe` and sign-in/out moves here: the clock becomes a parameter, `emit` and `notify` become returned topics, `spawn` becomes effects | `client/engine` compiles for wasm32; has no GPUI type |
| ✅ | C1.3 | `client/session` becomes the binding (done with C16, 2026-12-10) (begun 2026-12-10 in C14: it drives the engine and runs its effects, `lib.rs` is 347 lines, 21 binding tests green; one small entity per topic is work-list C16): it drives the engine from GPUI timers and the backend's `news()`, runs effects on the background executor, and turns topics into `SessionEvent`s. `ScreenState` and `SharedString` stay on this side | `session/lib.rs` about 400 lines or less; binding tests green |
| ✅ | C1.4 | Move `client/session/src/tests.rs` (1,144 lines) to engine tests in plain Rust with a fake clock; keep a few binding tests for the GPUI wiring | Engine tests run with no window; total coverage not lower |

### V1.C2 Redraw by topic

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | C2.1 | Topics and a revision count per topic in the engine | Unit tests: each intent and event marks exactly its topics |
| ✅ | C2.2 | Per-topic subscription in the binding (C16 built the entity-per-topic default and proved isolation with render counts; T5 measured it against events filtered by topic, 2026-12-17: no measurable difference up to 512 views, one view woken per update against every view; kept, numbers in ADR 038). The default is one small entity per topic, because GPUI's cache is keyed on the view's own `notify`; an event filtered by topic is measured against it on `just bench-app` | Choice and numbers written in ADR 038 |
| ✅ | C2.4 | A render-count test harness for v2 screens (C16, 2026-12-10: `RenderCounts`, `rendered()`): a profile arriving, or a round-trip update, doesn't redraw the message pane | Harness in place; used from V2 on |
| ✅ | C2.5 | Re-measure with GPUI's `profiler` feature (per-view draw times) and record; the bench budget joins the gate. *Done in T5 (2026-12-17): `just bench-app` runs with the crate's `profiler` feature; every phase under v1's floor (Baselines); no view's own draw work reached GPUI's 0.5 ms per-view floor; CI's bench job runs it (informational, the floor off)* | Frame times recorded; under v1's floor (V0.1) |

### V1.C3 The protocol as a state machine; a typed API for the whole catalog

The riskiest phase: each step is its own commit, and the real-socket live tests must stay green throughout.

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | C3.1 | A monotonic millisecond time type in the `Backend` trait and the engine instead of `std::time::Instant`; hosts convert | Portable crates name no `Instant` |
| ⬜ | C3.2 | `client/protocol::Connection`: the state machine taken out of `LiveBackend::run`, `session`, `wait` and `connect`. Inputs: opened, frame bytes, closed, tick, send, resend, set session, retry now. Outputs: frames to write, open or close the socket, events, next wake. Fake-clock tests for backoff (seeded jitter), heartbeat timeout, outbox, resend after a drop, `UpdateRequired`, `SignedOut` and `Control.Reconnect` | Pure; wasm32 check green; new tests green |
| ⬜ | C3.3 | `host-native`'s socket driver: the Tokio thread owns the socket and feeds `Connection`; `LiveBackend` is driver + `Connection` behind the `Backend` trait | All 1,659 lines of live tests green, unchanged |
| ⬜ | C3.4 | A bounded queue from the socket thread to the engine; on overflow the connection resyncs instead of growing | Test: a burst beyond the bound ends in a resync, nothing lost |
| ✅ | C3.5 | Commands and wire mapping per context: `protocol/src/wire/{identity,directory,conversation,messaging}.rs`, and the `Command` / `Reply` enums split by context. `wire()`, the reply decoder and `HybridBackend::routes` stop being shared matches | Adding a command touches its context's file, the engine and the mock only |
| ⬜ | C3.9 | **The whole catalog in the client.** Each context's file covers all of its entries: request, reply, the event applied to its store, and the conformance test. Hand-written, per V0.7(c)'s verdict. **Identity and directory done (C19, 2026-12-10):** every command and query, and every event with a contract const (`directory.invite_created` and `invite_updated` have none yet), goes from intent to wire to store. Each has engine-harness and protocol round-trip tests; the conformance run is added with C32. **Conversation done (C21, 2026-12-10):** all 15 commands, 8 queries and 13 events, and the 4 entities: channel settings, archiving, joining, leaving and hiding, DMs and group DMs, threads and forums, with the `Dms`, `Threads` and `Forums` stores and topics. Of its derived values, `workspace_channels`, `channel_member_count` and `dm_list` are covered; `conversation_title` and `dm_preview` wait for `display_name` (S11), `thread_summary` and `slow_mode_remaining` for the message store (C22), `followed_threads_unread_count` for read states (C23). **Messaging done (C22, 2026-12-10):** all 15 commands, 12 queries and 16 events, and its 10 entities (with `Unfurl`'s link cards): replies with their original, thread replies also sent to the channel, forum posts started by their first message, edits with their earlier words, deletes, reactions and who reacted (`fetch_reactions`), pins, saved and scheduled messages, drafts, held messages, typing, a workspace's numbers, message search and resync (`fetch_channel_deltas`, also every reconnect's catch-up, with newer pages only where the server can't give deltas), with the `Pins`, `Saved`, `Scheduled`, `Drafts`, `HeldMessages` and `TypingNow` stores and topics; the message store is a folder now (F-C1). Of its derived values, `thread_summary`, `channel_pin_count`, `slow_mode_remaining` (its countdown holds only that channel's sends) and `typing_line` are covered, and the outbox is the local `Outbox`; each command has its conformance scenario, run on the mock and on the server (C32), and the simulation's own `Post` command is gone; `day_label` and `message_groups` wait for the message list (S3), `Body.rich` for C31, attachments and the `UploadQueue` for C24. **Read state done (C23, 2026-12-10):** all 3 commands, 3 queries and 5 events, and its 3 entities: marking read (marks show at once and go together a second later, forward only, dropped when nobody is signed in), every conversation's position and mention count, the "New messages" divider, the inbox with its tabs and counts, alerts (`Notice::Alerted`, the app asks `should_notify` before posting an OS notification) and the notification preferences (mutes, levels, the do-not-disturb schedule, the email digest), with the `ReadStates` and `Notifications` stores and topics; the heads of conversations not known yet come with the read states (messaging's `fetch_channel_deltas`, heads only). Its 10 derived values are covered (`channel_unread`, `channel_mention_count`, `workspace_unread`, `workspace_mention_count`, `new_messages_marker`, `followed_threads_unread_count`, `inbox_unread_count`, `should_notify`, `channel_muted`, `dnd_active`); each command has its conformance scenario, run on the mock and on the server; `unsubscribe_digest` is the email's link, opened in a browser, not the app's. **Media done (C24, 2026-12-10):** all 5 commands, the 1 query and both endpoints, and the `Attachment` entity and the `UploadQueue` local state: files begun, streamed by the host from disk (`kizuna-client-host-native`'s `media`: exact length, per-phase timeouts, never whole in memory) and gone again by the endpoint's answer (busy: the same ticket after its wait; spent or broken off: begun again, three times at most), previews made on the device and uploaded once their file is in, new profile pictures and workspace icons put to use once uploaded, download links asked for the files shown and used while good, and a channel's files a page at a time, with the `Uploads`, `Downloads` and `ChannelFiles` stores and topics; `kizuna-session` runs each upload on a thread of its own and hands the engine its progress and end. `media.attachment_updated` has no contract const (the server doesn't send it yet: a scanner, or a preview landing after its message). Sending files with a message is F-C24's (`Uploads::ready_files`, `settled` and `sent` are its seam). **Access done (C20, 2026-12-10):** all 18 commands, 6 queries and 18 events, and its 10 entities: roles (made, changed, ordered and deleted), who holds them (`set_member_roles`, each for good or until a time) and what roles and people may do (grants, with ends), a channel's list and its mutes, bans (a page at a time, with the timeouts in force), timeouts, automod's rules, effective permissions and rules screening, with the `Access` store and its `Access(workspace)` topic. Each change is checked first by the contract's rules, in the server's order, and none is retried (the gateway keys none: F-C21). `access.permissions_changed` is a hint: what was loaded of the person's permissions and screening goes stale and is fetched again once nothing is on its way, with the workspace's channels if they were asked for. Its 3 derived values are covered: `member_top_role` (`Access::top_role`), `member_list_groups` (the server's groups when it groups the page, else each member under their most senior hoisted role, online first) and `allowed_actions` (`EffectivePermissions::may` and `may_in`, which say why not: not granted, timed out, muted or the rules not agreed yet). A private channel can be made with its first people (`conversation.create_channel`'s `members`). Each command has its conformance scenario, run on the mock and on the server; the mock keeps roles, grants, channel lists, mutes, bans, timeouts, automod and screening as the server does (its admins list gave way to the Admin role: `make_admin` holds it). **Audit and compliance done (C25, 2026-12-10):** every entry with a contract: `fetch_audit_events`, exporting the person's data, deleting their account and undoing it in its grace period, their requests (`fetch_data_requests`), `audit.event_recorded` and `compliance.data_request_updated`, the `AuditEntry` and `DataRequest` entities and the export endpoint. Security activity and a workspace's audit log come a page at a time with the server's cursors (`AuditLog`: the first page, then the next; entries pushed live go in their place when they belong on the page); requests are kept newest first with each export's download (`DataRequests`), with the `AuditLog` and `DataRequests` topics. `kizuna-session` streams a ready export from the endpoint (`kizuna-client-host-native`'s `compliance`: exact length, never whole in memory) into a temporary file beside the one the person chose, owner-only, renamed into place only when it is whole, on a thread of its own. Each command has its conformance scenario, run on the mock and on the server. Consents, retention policies, legal holds and eDiscovery (14.3–14.7: 5 commands, 4 queries, 4 events and 4 entities) have no contract consts yet, so they wait for their slices; the audit log's CSV export is the viewer screen's. The client now speaks 80 of the catalog's 94 commands, 43 of its 51 queries and 66 of its 78 events. The rest is compliance's 14.3–14.7 and integration's | Every catalog entry has a client path and a test; `just ledger` (repurposed in V1.8) shows none missing |
| ✅ | C3.6 | Typed IDs (`Id<T>`, 16 bytes, shown as a UUID), parsed once where data enters; no `unwrap_or_default` on IDs | A bad ID is an error at the edge, never an empty ID on the wire |
| ⬜ | C3.7 | `ApiError` with the server's `ErrorCode`; `Refusal` for checks made on the device; one retry policy in the engine. Screens show permission denied, not found and try again by code | Conformance tests per code |
| ⬜ | C3.8 | Delete `HybridBackend`: in v2 the app always talks to the server, and the mock is for tests only | Deleted |

### V1.K The kit, v2

The look comes from design language v2 (V0.4). The kit makes every screen keep to it.

**Rules for the kit (from K0 on):**

1. **Screens are built from the kit only.** No raw sizes, colours or durations, and no animation of their own. A value the kit lacks becomes a token first.
2. **A component joins the kit when a second screen needs it, or when docs/04 names it**, never speculatively. It lands in the same commit that deletes the screen copies, together with:
   - its Gallery page: every state, in light, dark and high contrast, at each density;
   - an accessibility test;
   - its entry in docs/04 §9.
3. **The kit knows nothing of the app:** no session, no `mock::`, no contracts. It takes plain values and callbacks.
4. **One builder shape everywhere:**
   - a constructor taking the id and the required content, then `.variant()`, `.size()`, `.disabled()` and `.on_…()`;
   - every interactive component has the §10 states: hover, pressed, focus and disabled, plus loading and selected where they apply.
5. **Copied code stays inside the kit.** Code copied from gpui-base (V1.G) lives in `client/ui-kit/src/vendored/` with its Apache-2.0 notice and a header naming the source crate and version; no crate depends on gpui-component or gpui-base (`deny.toml`).
6. **Three built-in identities, one token system** (owner, 2026-12-09; replaces "one palette" of 2026-12-08). Matsuri (the default), Washi and Sumi each switch the whole identity: colours (four themes each: light, dark, high-contrast light and dark), fonts, shapes, shadows and depth, density values, motion character and the icon weight (one library, Phosphor). Screens never know which identity is active: colour, size, shape and motion come from the tokens alone, and the saturated accent stays on small areas. There is no saturation setting. Emoji are one set (Noto) in every identity; compact density, per-person name colours and the reaction burst are features of every identity, drawn in its style.

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | K0 | **Port audit** ([docs/design/kit-v2-port-audit.md](design/kit-v2-port-audit.md)). For each v1 kit module: port (proven internals, listed above) or rebuild (every visual component). For each port, what changes to fit rules 1–6 | Audit table in this file |
| ✅ | K1 | **Tokens v2 → theme.** Generated from `design-tokens.json` v2: light, dark and high contrast, sizes (including dialog widths and label columns, which v1 hard-coded), motion tokens on `Theme` (tests can zero them), and shadows computed once per theme | Theme snapshot test; contrast checks green |
| ✅ | K2 | **The component foundation:** (1) Shared traits over the press core: `Disableable`, `Toggleable` with a three-state `ToggleState`, `Selectable`, `Clickable`, `Sizable` with one `Size`. (2) `ui_kit::prelude`. (3) Builders that read `cx.theme()` in `render`. (4) A documented state order (instance styles, then value states, then disabled last), pinned by tests | Tests green; the Gallery shows the foundation |
| ✅ | K3 | **Motion:** (1) Retargetable springs (`with_spring`). (2) Movement apart from fades, each with its reduce-motion rule. (3) One `Presence` helper (entering, present, exiting, absent) for every overlay. (4) Transition state owned by the caller, for virtualised rows. (5) Loops as SVG timed transforms or `with_max_fps`, in small views. (6) The docs/04 v2 choreography and the icon micro-animations as kit functions. Check gpui-base's motion module first (G1) | A double toggle doesn't jump; loops cost no full-view re-render (render-count test) |
| ⬜ | K4 | **Ported internals behind the v2 API:** the text editor, the virtual list (with `list()`'s `splice` and `remeasure_items`, plus height estimates before rows are measured), focus and F6 regions, the overlay stack, shortcuts, the pane arrangement. Each keeps its v1 tests | Ported tests green |
| ⬜ | K5 | **Components,** per docs/04 v2 §9. Each comes with a Gallery page (every state, theme and density), an accessibility test, shots, and a registry entry. Complex widgets come through V1.G | All of §9 in the Gallery |
| ⬜ | K6 | **Colour in use:** status triplets and per-person hues (your own hue reserved), applied across components | Contrast checks green |
| ✅ | K8 | **Component registry:** a `Component` trait (scope, status, description, preview), kept by hand and checked by a test (no new dependency). It drives the Gallery, `just shots` and the keyboard tests | A missing component fails a test |
| ⬜ | K7 | The look-and-feel review, written as a checklist in this file ([Look-and-feel checklist](#look-and-feel-checklist-k7), below). Each screen is checked in light, dark and high contrast; at both densities; with text at 90–130 %; in narrow and wide windows; and by keyboard only. Check it in the Gallery and in the app, against docs/04. V2–V4 run the review per screen; fixes go into the kit first and the screen second | Checklist in this file; used from V2 on |

#### Look-and-feel checklist (K7)

A reviewer ticks this per screen (and per Gallery page the screen uses), against [docs/04](04-DESIGN-LANGUAGE.md) and the identity parts. **The sweep:** part A in each identity, in light and dark at both densities and in both high-contrast themes at comfortable; text at 90, 100 and 130 % and windows of 360 × 480, 800 × 600 and 1440 × 900 (plus one under 560 tall) in the default identity, light, comfortable; keyboard only and VoiceOver once. A screen passes when every line holds in every cell. A miss is fixed in the kit first (a token, a component or a variant), then on the screen, and the review runs again.

**A. Every identity** (section numbers are docs/04's)

1. **Grid.** Every gap, inset and size is on the 4-px grid; gaps between groups and regions are multiples of 8; half steps (2, 6, 10, 14) appear only inside controls and rows (§4).
2. **Alignment.** Controls in a row share `size-control` and one baseline; icons sit centred on whole pixels in their box, with no half-pixel blur in a 1× shot (§8.3); a hint under a checkbox, radio or switch lines up with its label (§5).
3. **Regions.** Rail, sidebar, main pane and right panel at their token widths; the message list is capped at 860 and centred when wide; the typing line is always reserved, so the list never moves (§5).
4. **Messages.** Plate, avatar column and gaps from the **D** tokens; continuations keep the avatar column empty and form runs within 5 minutes; the plate shows only on hover, on a mention of you and at the keyboard's place (§5, §9.6).
5. **Targets.** Every pointer target is at least 24 × 24 in both densities; a smaller drawing has a 24 × 24 hit area (§9.0).
6. **Depth.** Elevation matches meaning (a menu level 3, a dialog level 4); shadows fall straight down; no blur behind a surface, no glow, no gradient; no blurred shadow on anything repeated in a list (§4.1).
7. **Type.** Only §3.2 roles, asked for by name; the message list uses only `body`, `body-strong`, `small`, `caption`, `micro` and `code`; nothing people read is below `caption`; times and counts are tabular; hierarchy comes from weight and colour before size.
8. **Truncation.** Labels end-ellipsis, file names middle-ellipsis; buttons, badges, timestamps and errors never truncate; truncated text keeps its full text as the accessible name and in a tooltip (§3.5).
9. **Tokens only.** No raw colour, size, radius, duration or `with_animation` in the screen (`cargo xtask check-boundaries` clean); a missing value became a token in docs/04 first (§9.0, kit rule 1).
10. **Colour has a job.** The accent only marks you, what you can act on and what needs you, on small areas; status colours only for status; a person's hue only beside their name; colour is never alone: presence has a shape, unread a weight and a dot, a mention the bar and the pill, an error an icon and words (§1.3, §2.3, §11.1).
11. **States (§10).** Every interactive element shows rest, hover, pressed, focus-visible and disabled, plus selected, loading, error and read-only where they apply, with its family's tokens (§10.3). Hover and press are instant; no state moves anything or changes a border width or a text weight (except selected and unread nav rows); nothing behind an open overlay hovers.
12. **Focus.** Keyboard focus always draws `ring-focus` inside the control, composer included, never clipped and never on a pointer click (§11.2).
13. **Disabled and coming soon.** A disabled control's tooltip says why; a feature without its server part is shown in place, disabled, with the "Coming soon" tag, never hidden (§9.0).
14. **Screen states.** All seven are drawn: loading (skeletons shaped like the content, after `delay-pending`, never a window spinner), empty (§9.8 frame: icon, headline, one sentence, one primary action), populated, error ("Try again", the error ID behind "Details"), offline and reconnecting (cached content readable, the banner, server actions disabled with "You're offline"), permission denied (`lock`, who to ask) (§9.8, §10.4).
15. **Motion.** Only §7.3 and §8.6 rows play; the reaction burst is the one delight, only when you react; nothing loops, pulses or blinks for attention; loops run only while their process does, in leaf views; a new message makes room at once and fades; nothing re-wraps mid-animation; a row scrolled back doesn't replay (§7.1, §7.4).
16. **Reduce motion.** With the OS setting on, nothing moves, scales or loops: entrances take the reduced fade, icon moments tint `accent-text`, loops stand still, emoji show their still (§7.2.5). **Animate emoji** off stills emoji only.
17. **Contrast.** `contrast.rs` green for all four themes; by eye, text on every tinted message surface (hovered, mentioned, jumped to, pending, failed) reads clearly; in high contrast there are no soft shadows, raised edges are `border-strong` and levels 3–4 have the outline (§2.3, §4.1).
18. **Text size.** At 90 % and 130 % (⌘− / ⌘+) rows grow with their text, spacing stays, nothing clips or overlaps (§3.2, §11.1).
19. **Window sizes.** Compact (< 700): one column, the sidebar collapses to the rail, panels and pickers open as sheets, dialogs full width less 16, labels above fields. Medium: the right panel overlays. Wide: the full layout. Short (< 560): the tighter rhythm. No sideways scrolling of UI; overflow goes to a "More" menu; text never shrinks to fit; a sized pane is never moved by a density change (§5, §5.1).
20. **Keyboard only.** Everything is reachable and usable: F6 cycles the regions (a collapsed sidebar and sheets too); Tab follows visual order; composites are one Tab stop with roving focus; Esc closes the topmost overlay and focus returns to its trigger; no traps; focus is never lost to nowhere; each action's shortcut shows in its tooltip, its menu and on ⌘/ (§11.2).
21. **Screen reader.** Every Tab stop has a name (`every_tab_stop_on_every_screen_has_a_name` green); VoiceOver reads names as §11.3 says (presence in the name, the reactions summary, a message's position in the channel); errors are assertive, toasts polite; icons, the burst and the typing line are not announced.
22. **Voice.** Every string follows §12: plain and short, "you", sentence case, buttons name the action (never "OK" or "Yes"), errors say what happened and what to do with no codes, waiting says "…", no exclamation marks, emoji only in friendly empty states and welcomes, numbers with their noun.

**B. Each identity: what must be visibly true** (from its part and its D0 page in `docs/design/identity/`; a screen that looks the same in two identities has missed one of these)

| | Matsuri (default) | Washi | Sumi |
|---|---|---|---|
| Colour | Fuchsia on plum-white; person-coloured names and avatars when on; code blocks on a dark plum card in both themes, inline code a light chip | Tea-green on warm paper; the channel header's hash in tea-green (`text-header-glyph`) | Graphite; signal orange only on unread marks, the mention bar, you and actions; mention badges ink, not orange; a jumped-to message steel blue |
| Type | Bricolage Grotesque 800 titles and tile monograms; Plus Jakarta Sans text; Space Mono code | Fraunces 14pt 600 titles; Figtree text; DM Mono code | Plex Sans text and 600 titles; Plex Mono `caption`, so times, counts, category and day labels line up like a log; tabular figures in running text |
| Shape | 2-px edges on raised and interactive things (`border-edge` strong), 1-px dividers; rounded-square avatars and squircle tiles with a 2-px outline; the selected nav row's 2-px accent ring; a round 36-px send | Round and soft: avatars, tiles and pills fully round, no outline; buttons 12, rows 11, menus 20, composer 18, toasts a pill; hairline edges | Sharp: avatars 3–4, tiles and buttons 4, pills 3, rows 3, menus and dialogs 6; a 1-px rail edge; a 2-px lead line on code blocks |
| Depth | Stickers: a hard zero-blur ledge straight down on cards, composer, buttons, reaction chips and rail tiles; overlays add one soft layer; pressing removes the ledge | Paper: soft, low key-and-contact shadows per level; the composer's own softer shadow; no sticker, no rim | Flat: levels 1–2 have only their hairline (cards, composer, pill); only menus, popovers, toasts and dialogs cast one tight shadow |
| Structure (§9.0) | Time after the name; day label in a chip; round presence; dots wave; bell swings | As Matsuri | Time leads in a 34-px column; day label plain at the start with one rule; square presence; the ⌘K key cap after the workspace name; square dots stepping; bell ticks |
| Motion | Springy: arrive 160 ms, content 40 ms after its surface; the reaction lift peaks near 111 %; nothing else bounces | Soft and settling: arrive 200 ms, toast rises 12, pill 8 | Instant: a new message in the same frame, nothing that moves takes over 120 ms; your sent message's 3-px orange commit mark; toast and pill move 4; the lift never visibly overshoots |
| Icons | Phosphor duotone, marks regular | Phosphor regular | Phosphor light, marks light |

**C. Across identities**

1. Switching identity, theme or density changes no layout code: no screen names an identity (a search of the screens finds none); structure differences come only from §9.0 variants the kit reads.
2. The switch is one instant redraw (§7.3 row 17), with no animation; focus, scroll position, open overlays and pane sizes stay as they were.
3. All three identities pass part A on the same screen with the same regions, Tab order and accessible names.

### V1.G Complex widgets: gpui-component measured, parts copied (no dependency)

Owner, 2026-12-08: use more of the published GPUI ecosystem to build richer UI. Zed's own UI crates are GPL and unpublished, so gpui-component is the candidate: GPUI Kit, Longbridge, Apache-2.0. It already uses AccessKit roles (`Role::Button`, `TextInput`, `Tree`, `Slider` and more), and 0.13 pins `gpui-pre =0.3.16`.

**Outcome (R2 measured 2026-12-08/09, every claim verified by two independent checks; owner, 2026-12-09: copy, no dependency).** gpui-component 0.13 is not a dependency. It would double the release build (+5.73 MiB, +109 %), add 338 s (+121 %) to a clean build at two jobs and 110 crates on macOS that no feature turns off; depending on gpui-base alone doesn't help, because the base holds most of the heavy crates (lsp-types, ropey 2.0 beta, markdown, html5ever 0.27, jiff 1) and not the data table. What we take is copied into `client/ui-kit/src/vendored/` under Apache-2.0:

| Part | What we do | Task |
|---|---|---|
| Motion (gpui-base `motion`) | Copy and adapt to docs/04 §7: only its `TransitionState` is caller-owned (springs, `Presence` and keyframes keep element-keyed state, so they reset in virtualised rows), `Presence`, springs and keyframes jump to the end under reduce motion (§7.5 wants the reduced fade), `Continue` keeps the full duration (we want `duration-reduced`), and nothing knows our cost classes | K4 |
| Data table | Ours, on our virtual list (theirs measured 0.71 / 1.22 / 1.91 ms median / p99 / max at 100,000 rows; our list 0.71 / 1.13 / 1.49). Their table code (about 5,350 lines) is reference: Grid, Row and Cell roles, required cell labels, the keyboard model | K21 |
| Calendar and time field | Copy gpui-base's `CalendarState` logic (~1,260 lines) and `TimeField`; add a visible, announced keyboard cursor, a grid role and localised names (their date picker can't pick by keyboard; screen readers see no days) | K21 |
| Slider, tree, colour picker | Copy from gpui-base when the screen that needs it is built | K21, then per screen |
| Charts | Checked again at slice 4.6 (gpui-base has the plot primitives; the charts themselves are gpui-component's) | 4.6 |
| Highlighting | Decided in 6.6 with its own size measurement | 6.6 |

Write-up and verification: [docs/design/spikes/r2-gpui-component.md](design/spikes/r2-gpui-component.md). The rest of this section is the plan as it stood before the spike.

ADR 024's reasons still hold for everything that carries the design language: buttons, choices, menus, overlays, toasts, the text editor, the virtual list, the shell, the screen states. So G borrows only widgets that are costly to build and that we don't have, and wraps each inside the kit (rule 5).

| Need (slice) | gpui-component offers | Ours today |
|---|---|---|
| Admin tables: audit log (10.5), members, bans and timeouts (10.4), the roles matrix (10.1) | `table` (data table: virtualised rows and columns, column resize, sort) | `card::table` (static), `uniform_list` per screen |
| Schedule a message (7.5), the DND schedule (13.3), timeouts (10.4) | `time` (calendar, date picker, time field) | none |
| Workspace overview (4.6) | `chart` (line, bar, area, pie and more), `plot` | none |
| Role colours (10.1) | `color_picker` | swatches |
| Code blocks (6.6) | `highlighter` (syntect or tree-sitter, optional features) | plain `code_block` |
| Settings with a range (later: call volume) | `slider` | segmented control |

**The whole library, every module given a verdict** (0.12 source, about 80 modules; the README says 75+ components):

| Verdict | Modules |
|---|---|
| **Borrow candidates,** measured in G1 | `table`, `time` (calendar, date picker, time field), `chart`, `plot`, `color_picker`, `highlighter`, `slider` |
| **Look at in G1:** each may save work on a planned screen | `tree` (roles and channel access), `combobox` and `searchable_list` (people and channel pickers), `stepper` and `questionnaire` (onboarding; rules screening, 10.6), `carousel` (attachment viewer), `diff` (edit history, 7.1), `description_list`, `breadcrumb`, `title_bar` and `window_border` (our own window frame on Windows and Linux), `native_menu`, `speech` (dictation, later) |
| **Keep ours:** they carry the design language, and ours are built and tested | `button`, `checkbox`, `radio`, `switch`, `tab`, `select`, `menu`, `popover`, `hover_card`, `tooltip`, `dialog`, `sheet`, `notification`, `input`, `list`, `virtual_list`, `scroll`, `dock`, `resizable`, `sidebar`, `status_bar`, `toolbar`, `avatar`, `badge`, `tag`, `kbd`, `label`, `link`, `icon`, `spinner`, `skeleton`, `shimmer`, `progress`, `empty`, `alert`, `separator`, `group_box`, `form`, `setting`, `accordion`, `collapsible`, `live_region`, `inspector`, `theme`, `root` |
| **Ideas only:** chat-specific, and our message list is tuned for 100,000 rows | `message`, `bubble`, `attachment`, `message_scroller` (height estimates before rows are measured) |
| **Not needed** | `rating`, `pagination` (we virtualise instead), `command` (our quick switcher), `clipboard`, `history`, `marker`, `touch_selection`, `grid_layout`, `text` |

A "keep ours" module can move to "borrow" only if G1 shows it beats ours on accessibility, performance and fit with docs/04, and the owner agrees: replacing a built component is a removal.

**Costs to measure first:**
- Its non-optional dependencies include `lsp-types`, `ropey`, `markdown`, `notify`, `rust-i18n`, `schemars` and `jiff`.
- `gpui_component::init` installs its own theme global.
- Its GPUI pin must move in step with ours.

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | G1 | A measured spike on a branch, after V1.0 (so both sides are on 0.3.16); thrown away if it fails. (1) Add gpui-component 0.13 as a dependency of `client/ui-kit` only. (2) Bridge the theme from our tokens in all three themes, following theme changes. (3) Draw a 100,000-row table and the date picker in the Gallery. (4) Measure the release size (`just dist`) and the clean build time against today; the accessibility names and roles; how `just shots` compares with docs/04; and the table's frame time. (5) Compare gpui-base's motion module (`Presence`, springs, transition state) with K6's needs. (6) Try each "look at" module in the Gallery and move it to borrow or not needed. **If the size budget is exceeded, the theme can't match docs/04, or accessibility falls short:** copy the few widgets we need into the kit instead (Apache-2.0 allows it, with the licence notice) | Numbers and a verdict per widget in this file |
| ✅ | G2 | ~~The bridge in `client/ui-kit/src/borrowed/`~~ No bridge (2026-12-09): `deny.toml` bans gpui-component and gpui-base; copied code goes in `client/ui-kit/src/vendored/` with the Apache-2.0 licence, a NOTICE, and a header in each file naming the source crate and version (the first copy, K4, sets the folder up) | Ban in `deny.toml` (A3) |
| ⬜ | G3 | Each copied or rebuilt widget lands when its screen is built (kit rule 2), with a Gallery page, an accessibility test and shots. First the data table (10.5) and the date and time pickers (7.5, 13.3) in K21, then the colour picker (10.1); charts re-checked at 4.6; highlighting decided in 6.6 | One row per widget here as it lands |
| ✅ | G4 | ~~Upgrades in step with gpui-component~~ Not needed (2026-12-09): no dependency; copied code is ours and moves with each GPUI bump | n/a |

### V1.8 Gates for v2

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | V1.8 | **Rebuild the gates around the v2 crates:**<br>• `just shots` and the accessibility snapshots;<br>• `just bench-app` and `bench-list`, with a full-redraw frame and GPUI's `profiler` feature (per-view draw times);<br>• a hard `check-boundaries` ban on raw sizes, colours, durations and `with_animation` outside the kit;<br>• `just ledger` repurposed from "mock to live" to catalog coverage: every catalog entry has a client path, and every inventory item has a v2 screen or a phase | All gates run in CI on the empty v2 app |

## V2. The shell and sign-in, live

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | V2.1 | **The v2 app crate:**<br>• window, launch and session restore from the keychain (ported);<br>• server picker and sign-in through the system browser (ported loopback);<br>• updates, logging and licences (ported);<br>• connection states. | Signs in against kizuna-dev; launch tests green |
| ⬜ | V2.2 | **The shell as cached regions:**<br>• the rail, sidebar, header, main pane, right panel and status bar, each a cached view observing only its topics;<br>• the shell's own `render` only arranges them;<br>• splitters, the adaptive layout at every window size, and F6 regions.<br>Live data: workspaces, channels, connection | Render-count tests: a connection update redraws only the status bar; bench under v1's floor |

## V3. The reference slice: a channel, at full polish

This slice sets the quality bar every later area must meet.

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | V3.1 | **The message list,** live:<br>• history with lazy older pages, author grouping, day dividers, the "New messages" divider and the jump-to-present pill;<br>• replies, mentions, reactions, edits and tombstones, attachments, code blocks;<br>• typing, read state. | Every row kind in the Gallery and in shots; bench-list under v1's floor |
| ⬜ | V3.2 | **The composer:**<br>• rich text, drafts per conversation, reply and edit modes;<br>• mentions, emoji and attachments with upload progress;<br>• optimistic send (sending, sent, failed with Retry). | Conformance and engine tests for each command; accessibility snapshot green |
| ⬜ | V3.3 | **Motion and micro-animations:**<br>• send and arrive, reaction pop, unread pill, hover toolbar;<br>• icon micro-animations and emoji per V0.7(a);<br>• all under the reduce-motion rules. | K7 review passed with the owner |

## V4. Every other area, live, in order

Each row lands with: view models in `client/view` (tested as plain Rust); a screen from the kit only; engine and conformance tests for its catalog entries; accessibility, shots, bench and render-count tests; and K7's review.

| Status | Step | Area | Catalog slices it uses |
|---|---|---|---|
| ⬜ | V4.1 | DMs and group DMs | 9.1, 9.2 |
| ⬜ | V4.2 | Threads and the threads inbox | 9.3, 9.4 |
| ⬜ | V4.3 | Inbox and OS notifications, notification levels and the DND schedule | 13.1–13.3 |
| ⬜ | V4.4 | People: profiles, presence, custom status, the member list | 3.4, 4.3, 8.1, 8.4 |
| ⬜ | V4.5 | Workspaces: create, invite, join, switch, leave, overview | 4.1–4.7 |
| ⬜ | V4.6 | **Usable every day:** A.2's two-person check passes on v2, and dev releases resume (the archive is already gone: P6 deleted it on 2026-12-17) | Owner's check passed; v2 dev release published |
| ⬜ | V4.7 | Channels: browse, join, private channels, settings, details, personal sections, pins, saved and scheduled | 5.1–5.5, 7.5 |
| ⬜ | V4.8 | Search and the quick switcher; jump to a message | 12.1–12.3 |
| ⬜ | V4.9 | Forum channels | 9.5 |
| ⬜ | V4.10 | Settings: appearance, accessibility, keybindings, sessions and devices, security activity, export and erasure | 3.3, 3.5–3.7, 14.1, 14.2 |
| ⬜ | V4.11 | Admin: roles, channel access, moderation, rules screening, the audit log, Discover | 10.1–10.6, 4.8 |
| ⬜ | V4.12 | Onboarding and first run | 3.1, 3.2, 4.2 |
| ⬜ | V4.13 | Agents (when the server's phase 19 lands) | 19.x |

## V5. Offline and resilience (the C5 steps)

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | C5.1 | Desktop side of 2.4 (server done): resume token, one-round-trip deltas, "Resumed" / "Resynced", waiting for the heartbeat's head before treating a gap as lost (out-of-order publish, docs/02 §9.2) | Kill the network 5 s mid-conversation: nothing lost or duplicated |
| ⬜ | C5.2 | Lifecycle intents `Suspend`, `Resume`, `NetworkChanged`; the desktop wires OS sleep/wake and network change (check what GPUI and each OS offer) | Wake from sleep reconnects at once, not at the next backoff |
| ⬜ | C5.3 | A `LocalStore` port in the engine; SQLite + SQLCipher in `host-native` (`bundled-sqlcipher`, key in the keychain, docs/02 §15.3) | Store tests on a real file |
| ⬜ | C5.4 | A persisted outbox: survives quitting; replays on its own within `IDEMPOTENCY_WINDOW_HOURS`, otherwise shows "not sent" with Retry and Discard (§15.1) | A message queued offline is sent after a restart |
| ⬜ | C5.5 | Open from cache: the launch screen shows cached workspaces, channels and last pages, then syncs | Opens offline with the last state |
| ⬜ | C5.6 | The socket thread catches a panic and reconnects; the engine is kept panic-free by C0.6's lints | Test: a panic in the driver reconnects |

## F. When Flutter starts (deferred; listed so nothing is forgotten)

None of this is built now. The steps above make it possible; these make it real.

| Status | Step | What |
|---|---|---|
| ⏸ | F.1 | **A short test that picks the binding** (a few days). Install Flutter (3.38+, Dart 3.10+). Put the same engine surface (start, dispatch an intent, changes as a stream, read a 50-message window) behind both candidates, each built by build hooks: **(a) flutter_rust_bridge** (`flutter_rust_bridge_codegen integrate --integration-backend native-assets`, codegen ≥ 2.13.0-beta.2; its hook wraps `native_toolchain_rust`); **(b) raw `@Native`** (a hand-written `hook/build.dart` running cargo, the functions below, `NativeCallable.listener` as the waker: confirm in the `dart:ffi` API, fallback a Dart `ReceivePort`). Check: (1) iOS, Android and desktop builds through hooks; (2) Flutter web, including `--wasm`. (a) needs its `build-web` step (build hooks don't run for web) and the headers `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` (for shared memory). Check what those headers break: images and files from other origins, link-card images, the sign-in redirect. (b) on web is single-threaded and needs neither. (3) Per call and per frame, measure copy and decode times, app size, and how much glue code each needs. Pick (a) unless its backend is still beta or its web requirements don't fit |
| ⏸ | F.2 | The engine on its own thread for native Flutter, with copied snapshots for reads (the desktop doesn't need this) |
| ⏸ | F.3 | `host-web`: browser WebSocket, `fetch`, IndexedDB; what the browser may cache (encryption at rest is weak there) |
| ⏸ | F.4 | Web sessions: a token in browser storage is exposed to injected scripts; an HttpOnly cookie read when the socket opens is safer and needs a server change (the gateway accepts the cookie as well as a token in `Hello`) |
| ⏸ | F.5 | Sign-in per platform behind an `AuthRedirect` port: loopback (desktop, today), ASWebAuthenticationSession and Custom Tabs (mobile), full-page redirect (web); a ZITADEL client and CORS/Origin rules for each |
| ⏸ | F.6 | Mobile lifecycle and push (APNs, FCM): sockets die in the background, so resume becomes the normal path; push needs a server slot |
| ⏸ | F.7 | `client/ffi` is the one crate allowed `unsafe` (the workspace forbids it), whether hand-written or generated by flutter_rust_bridge; every other crate keeps the rule. Its functions get fuzzing (bad bytes, null pointers, double free) and Miri where it can run |
| ⏸ | F.8 | **Flutter web accessibility check:** the message list with VoiceOver and NVDA before Flutter web is committed to. Flutter web draws to a canvas; text, selection and screen readers go through its semantics layer |
| ⏸ | F.9 | Browser coverage: Flutter's own WebAssembly build runs by default on Chrome and Edge 137+; Safari 26.2+ and Firefox 147+ need `wasmAllowList`; older browsers fall back to its JavaScript build (Flutter 3.50 docs) |

**The boundary, whichever binding F.1 picks:** one crate, `client/ffi` (`kizuna-client-ffi`, a `cdylib`), the only one allowed `unsafe`, exposing the engine's surface and nothing else. With flutter_rust_bridge, it holds the Rust API that the generator reads (plain structs and enums, async functions, a `StreamSink` for changes) and the generated glue. With raw `@Native`, it holds about six hand-written functions:

| Function | Does |
|---|---|
| `kz_engine_new(config, len) -> *Engine` | Starts the engine (protobuf `Config`) |
| `kz_engine_dispatch(engine, intent, len)` | Sends an intent (protobuf `Intent`); returns at once |
| `kz_engine_take_changes(engine, out) -> bool` | Takes the changed topics since the last call (protobuf `ChangeBatch`) |
| `kz_engine_query(engine, query, len, out)` | Reads a view model, a visible window rather than a whole store (protobuf) |
| `kz_engine_set_waker(engine, callback)` | "There is news": the Dart side then calls `take_changes` |
| `kz_buf_free(buf)`, `kz_engine_free(engine)` | Frees what Rust handed out |

- (Raw `@Native` only.) The messages crossing it (`Config`, `Intent`, `ChangeBatch`, view models, errors) are one `client.proto`, generated for Rust with prost (as now) and for Dart with `package:protobuf`, and checked with `buf lint` and `buf breaking` like the server's.
- (Raw `@Native` only.) Rust owns every buffer it hands out until `kz_buf_free`; Dart copies what it keeps. A test checks that the Rust exports and the Dart `@Native` declarations match (hand-written for so few functions, or generated by ffigen from a cbindgen header: decide in F.1).
- Flutter web: the same surface from the wasm32 build. With flutter_rust_bridge, it builds with `build-web`, and the site is served with the cross-origin isolation headers; with raw `@Native`, the same functions are reached through `dart:js_interop`. Either way a Dart package `kizuna_client` hides native versus web, so screens are written once.

### What each phase makes reusable

| After | Flutter can reuse unchanged |
|---|---|
| V0 | The design tokens: Flutter's theme can be generated from `design-tokens.json` v2 |
| V1.C0 | Contracts, rich text, domain types, `MockBackend`, rules |
| V1.C1 | + the stores and all orchestration (what to fetch when, optimistic sends, retry, sign-in state) |
| V1.C2 | + the topic model Flutter's providers subscribe to |
| V1.C3 | + the protocol and the whole catalog: handshake, reconnect, outbox, resend, resume; typed IDs and errors |
| V3–V4 | + the view models: rows, dividers, sidebar sections, labels, accessibility text |
| V5 | + offline rules: the cache's logic (behind a port), the persisted outbox, lifecycle |

The kit and screens are GPUI and aren't reused. Flutter writes its widgets, a Dart binding, and one I/O host per platform.

## Decisions for the owner

| Status | Decision | Recommendation |
|---|---|---|
| ✅ | Rebuild the desktop UI from scratch as v2, live first, starting now; the server is ready for it (2026-12-08) | n/a (decided) |
| ✅ | ~~One palette~~ Three built-in identities, switchable in Settings; no saturation setting (2026-12-08; identities owner 2026-12-09) | n/a (decided). The tokens are generated per identity in OKLCH |
| ✅ | A fully new identity: personality, accent and feel all open; chosen from three directions (2026-12-08) | n/a (decided). Work list D0 and Q1 |
| ✅ | ~~The identity: Washi~~ (superseded 2026-12-09 by the row below). The identity: **Washi** (和紙, paper), from [docs/design/identity/](design/identity/README.md): warm paper neutrals, a tea-green teal accent, Figtree with Fraunces titles, round shapes, comfortable density, soft shadows, gentle motion, Tabler icons. Borrowed: Sumi's compact spacing as Washi's compact density; Matsuri's colour-per-person names (an option) and its burst on a new reaction (owner, 2026-12-08) | n/a (decided). Work list Q1; D1–D4 build on it |
| ✅ | **Three built-in identities** (owner, 2026-12-09, after viewing the pages again): **Matsuri** (祭り, the default for new users), **Washi** (和紙) and **Sumi** (墨), all from [docs/design/identity/](design/identity/README.md). Switching changes the whole identity: colours in four themes, fonts, shapes, shadows, density values, motion character and icon weight (one library, Phosphor, in a weight per identity: see the row below). Emoji: one animated set (Noto) everywhere. Washi's borrowings (compact density, per-person name colours, the reaction burst) become features of every identity, in its own style. Copy and voice are shared: an identity never changes the words | n/a (decided). Work list Q3; D11–D13 |
| ✅ | **One icon library: Phosphor** (MIT), in a weight per identity: Matsuri duotone, Washi regular, Sumi light; fill for active states (pinned, saved) in all three (owner's idea, 2026-12-09; weights proposed by the lead, changeable). Replaces Tabler for Washi and Bootstrap for Sumi: one icon list, one mapping, one asset pipeline; an identity switch changes only the weight | n/a (decided). D11 remaps §8 to Phosphor; K10 |
| ✅ | **Icon weights approved** (owner, 2026-12-09, after seeing `docs/design/identity/icon-weights.html`): Matsuri duotone (marks in regular), Washi regular, Sumi light; fill for the active set. A private forum keeps the `forum` glyph with a trailing `lock` | n/a (decided). docs/04 §0 and the identity parts; K10 |
| ✅ | New client crates are named `kizuna-client-<folder>` (`kizuna-client-host-native`, `kizuna-client-store`, later `kizuna-client-protocol`, `-engine`, `-view`), matching `kizuna-client-core` and the server's `kizuna-<layer>-<name>`; existing `kizuna-session` and `kizuna-rich-text` keep their names (lead, 2026-12-09) | n/a (decided). C1, C2 |
| ✅ | No window vibrancy: the sidebar and rail are opaque paper, as Washi draws them (v1 planned a blurred, see-through sidebar but never built it); the `bg-sidebar-translucent` token and the reduce-transparency rule go (owner, 2026-12-08) | n/a (decided). D3 |
| ✅ | Motion: hover, press and channel or workspace switches are instant; animation is for things that appear and leave. v1's message rise, presence ripple, list-load stagger, workspace slide, count odometer and theme cross-fade are dropped (owner, 2026-12-08) | n/a (decided). D4, docs/04 §7 |
| ✅ | Animated emoji (R1, verified): Noto Animated Emoji (CC BY 4.0, attribution in About), shipped as gzipped Lottie, rasterised off the main thread with `velato` (no default features) and `vello_cpu` into one sprite sheet per emoji and size, drawn by the kit; one 30 fps emoji clock for visible, playing emoji only. Not GPUI's `img()` GIF playback (display-rate re-renders, full-size decode, 62 MB per emoji). 50 animated emoji cost 0.65–0.80 ms a tick (measured). Write-up: [docs/design/spikes/r1-animated-emoji.md](design/spikes/r1-animated-emoji.md) | n/a (spike verdict). D6, K20 |
| ✅ | Design in code: an HTML reference and the Gallery, no Figma (2026-12-08) | n/a (decided) |
| ✅ | Animated emoji are in the first usable v2 (2026-12-08) | n/a (decided). R1 picks how; K20 builds it; V3 uses it |
| ✅ | macOS first: design, shots and VoiceOver on macOS; Windows and Linux checked at V3 and V4.6 (2026-12-08) | n/a (decided) |
| ✅ | Parallel work: 3 compiling agents plus 2 that don't compile, after freeing unused build caches; an independent reviewer agent for risky tasks (2026-12-08) | n/a (decided). Rules in the work list |
| ✅ | GPUI follows the latest `gpui-pre` weekly release, each in its own commit through the gate (2026-12-08) | n/a (decided). V1.0 takes 0.3.16 |
| ✅ | ~~Use gpui-component for complex widgets, behind our kit (2026-12-08)~~ superseded 2026-12-09 by the row below | n/a |
| ✅ | **No gpui-component dependency; copy what we need** (owner, 2026-12-09, after R2 was measured and verified): +5.73 MiB (+109 %), +338 s clean build and 110 crates weren't worth one data table. gpui-base's motion module and calendar logic are copied into `ui-kit/src/vendored/` (Apache-2.0); the data table is ours on our virtual list; `deny.toml` bans both crates | n/a (decided). ADR 024 amended (A3); K4, K21 |
| ✅ | The web client is Flutter web, not React (2026-12-08) | n/a (decided) |
| ✅ | Flutter builds and bundles the Rust core with **Dart build hooks** (`hook/build.dart`, code assets; Dart 3.10+, Flutter 3.38+), not Cargokit or per-platform Gradle, CMake and CocoaPods scripts (2026-12-08) | n/a (decided). The core's crates must keep building as a `cdylib` for every Flutter target; C0.5's checks grow mobile targets when F.1 starts |
| ✅ | Scope: the UI layer only. The server, contracts, `client-core`, the stores and rich text are kept, and the proven kit internals are ported (2026-12-08) | n/a (decided) |
| ✅ | v1's archive: tag `ui-v1` plus `archive/ui-v1/` outside the build; desktop dev releases paused until V4.6 (2026-12-08). The folder is deleted as soon as nothing ports from it any more, not at V4.6 (owner, 2026-12-09): work-list task P6, after K2, K5–K9, S1 and C33 (deleted 2026-12-17) | n/a (decided) |
| ⏸ | The binding on top of build hooks (owner, 2026-12-08: either is acceptable): **flutter_rust_bridge's build-hooks backend** (preferred) or **plain `extern "C"` functions bound with `@Native`** (fallback) | flutter_rust_bridge, if F.1 confirms its build-hooks backend has left beta and its web requirements suit our web deployment. Otherwise raw `@Native`. The core supports both the same way |
| ⏸ | Web session storage (cookie or token) | Decide with F.4; it changes the gateway |

## Follow-ups found while building

| Status | Step | What | When |
|---|---|---|---|
| ✅ | F-C33 | A previous person's `Prefs::account` can outlive their session if `init_live` finds no usable account (keychain unreadable or empty) or `sign_in_as` switches person. **Done in S1:** the app wipes it when a live session starts with nobody signed in (`start_session`) and before every browser sign-in hands the session a person (`AppView::signed_in`); signing out and the server ending the session wipe it through the session's own `Prefs` (the ones passed to `init_live`). Tested headless in `apps/kizuna-desktop/tests/account_state.rs`. The app's two wipes move into the engine after O1 (F-S1) | S1 |
| ⬜ | F-D6 | Emoji in text use the OS art today (GPUI can't draw a bundled COLRv1 Noto font on macOS or Windows); move text emoji to Noto as soon as GPUI can (owner, 2026-12-09: Noto everywhere, later). Check at each GPUI bump | At GPUI bumps |
| ⬜ | F-C1 | Oversized files moved by C1 and C2, split when their owner next changes them: `client/host-native/src/live_backend.rs` (1,209 lines) and its tests (1,659) in C10/C12; `client/core/src/backend.rs` (860) in C6–C8/C12; `client/core/src/mock.rs` (998) in C7; `client/store/src/message_store.rs` (851) and its tests (653) in C8 (split into `message_store/` by C22); `client/session/src/lib.rs` (1,239) and `tests.rs` (1,122) in C16; `hybrid_backend.rs` (567) is deleted by C18 | With each owner |
| ⬜ | F-C2 | Nine unused `[workspace.dependencies]` entries left from v1 (arboard, gpui_platform, image, kizuna-session, log, objc2, objc2-app-kit, objc2-foundation, winresource): drop each when v2 doesn't need it (K1 and S1 decide). `image` is resolved: K22's picture decoder uses it (2026-12-10) | K1, S1 |
| ⬜ | F-K5 | Windows and Linux: read reduce motion and increase contrast from the OS (K5 reads them on macOS through AppKit; GPUI passes only text size elsewhere) | S13 (before Windows and Linux are checked) |
| ⬜ | F-K16 | Tooltips handed to K16 by K17 and K18 that K16 (written before they landed) did not wire. **The rail tile and the rows are done (K23, 2026-12-10).** Left: the reaction chip's "who reacted": the engine has it since C22 (`MessagingIntent::FetchReactors`); the kit's tooltip wiring waits for the message list | With the message list (S-tasks) |
| ⬜ | F-C21 | Mutations the gateway doesn't key never go again by themselves, though several are naturally idempotent: `open_dm`, `create_thread`, `hide_channel`, `set_thread_following`, `leave_group_dm`, join and leave channel. Messaging's (C22) are the same: `pin_message` and `unpin_message`, `add_reaction` and `remove_reaction`, `set_saved`, `cancel_scheduled_message`, `delete_message`, `review_held_message`. Read state's (C23) are too: `mark_read` (forward only), `set_notifications_read` and `set_notification_prefs` (both set a state, not a step). Media's (C24) are too: a begin (`begin_upload`, `begin_preview`, `begin_picture`) lost on a dropped connection fails the upload until Retry, and `cancel_upload` isn't sent again (the sweep deletes what was never sent). Access's (C20) are too, all 18: most set a state (`update_role`, `set_member_roles`, `grant` and `revoke`, a channel's access, mutes, bans and timeouts and their ends, `update_automod`, `update_rules_screening`, `agree_to_rules`), but `create_role` makes a new role each time and `reorder_roles` sends a whole order, and `delete_role` refuses a role already gone. Compliance's (C25) are too: `request_data_export` and `request_account_erasure` answer with the request already open, and `cancel_account_erasure` with the one already undone. If the gateway keyed them (slice 6.3's idempotency), the engine could mark them Keyed and retry them | Server: the gateway; then one line each in `client/engine/src/kinds/mod.rs` |
| ⬜ | F-K22 | Animated GIF and WebP pictures play in messages: K22 draws only their first frame. Decode the frames scaled down as a still is (`media`), pause them off-screen and under reduce motion, sharing K20's animation approach where it fits. SVG pictures stay unsupported (decided 2026-12-10). Also: the cache counts frames app-wide, so with two windows open and the cache over budget one window can evict a picture the other still shows (decoded again when that window next draws it); count per window if multi-window use shows it | The message attachments screen task |
| ⬜ | F-K21 | The data table has no horizontal scrollbar: the kit's scrollbar (K11) is vertical only, so a table wider than its box scrolls sideways by the wheel's or the trackpad's sideways part (Shift+wheel where the OS turns it sideways, as macOS does) and by the keyboard bringing the cursor's column into view (`client/ui-kit/src/table/keys.rs`). The fix is a horizontal bar sharing the list bar's look and keys (decided 2026-12-11) | Before S18 or S14 ship a wide table |
| ⬜ | F-C32 | Mock and server disagreements C32 found and left (the server is the spec; fix the mock when its owner next changes it, or close a `Gap`): strangers' profiles and presence (the `StrangersShow` Gap; the sample shows them); the mock rate-limits sending only (the server limits every class, and Discover joins per account and address); revoking the current session signs you out on the server, the mock answers 0; `fetch_members` match tiers and order, confirmed usernames, `joined_at`, roles and groups; Discover sort tiers, the total past the offset, language and category checks; presence `away` and do-not-disturb expiry; `search_people` (`invited` needs ManageInvites, confirmed usernames only, id tie-break); invites need `manage_invites` (the mock checks ownership or membership); `update_workspace` ignores `default_channel` in the mock; a team's non-default channel counts and lists only who joined it (the mock uses the workspace); channels in common don't model an Admin co-member seeing #moderators; the ban check in `invite_members` and 30-day personal invites; the 100-owned-workspaces limit and server-wide slugs; the mock never sends identity pushes to other sessions. **From C22:** the mock never sends scheduled messages or reminders by itself; nobody else types; search ignores `from:`, `in:` and `has:` and has no cursor; held words come from the `MockBackend::hold_words` helper (one list for every screened workspace); `make_admin` of the mock's own person counts only for messaging's checks. **From C23:** mock alerts skip do not disturb by presence only (the schedule's window is not worked out; the mock has no time zones); a schedule saved with an empty time zone is kept as UTC (the server uses the person's profile time zone); unknown time zone names are accepted (the server refuses them); only direct mentions made through `someone_mentions_me` are counted and notified (broad mentions, a DM's every message, replies and reactions are not produced, though C22's sends now make them possible to model). **From C24:** the mock doesn't rate-limit media commands (the server: 2 a second, 12 at once), reads the pixel size of PNG and GIF only (the server reads JPEG and WebP too), and has no upload concurrency limit (the server answers busy). **From C20:** sending, the sidebar and a channel's `can_post` still follow C21's templates, not the access lists, mutes, timeouts or screening (the server refuses a timed-out, muted or waiting sender: `TIMED_OUT`, `AGREE_FIRST`); `fetch_members` gives no roles or groups yet; a ban deletes no messages (`deleted_messages` 0) and, as kicking, counts the last mock member out rather than the person; automod's words don't hold messages (C22's `hold_words` helper does) and its link block isn't applied; the workspace's other members and the person's other sessions hear none of the role, grant, list, mute, ban, timeout, automod or screening events (only `permissions_changed` comes); nothing is written to the audit log. **From C25:** a workspace's log records only `channel.updated` and `channel.slow_mode_changed` (the server writes 30 actions); revoking a session records no `auth.session_ended`; the seeded sign-ins are dated when each device was last seen, not when it signed in; audit reads aren't rate-limited (the server: 1 a second, 5 at once); a workspace's live log is checked on the mock only (the test node doesn't run the server's live log); exports never expire or fail by themselves, and an erasure never starts running (no `TOO_LATE_TO_UNDO`); signing in elsewhere reuses one of the mock person's devices | With each mock owner; each closed one gets a scenario |
| ⬜ | F-C24 | Files sent with a message: the client's `send_message` carries none yet (C22 left the wire's `attachment_ids` empty for C24, and C24 stopped at the media context's own entries). `SendOptions` gains the files, the engine sends a message once its uploads are settled (`Uploads::ready_files`, `settled` and `sent` are the seam), the mock's send checks them as the server's does, and conformance's `World::send_files` hook gives way to the real send | With the composer's attachments (the screen task that attaches files), or before |
| ⬜ | F-C31 | What C31's render form doesn't cover yet: ~~the person's own pending sends keep their words as text~~ (done in O4: `Outgoing.body` is a `Body` built once when the send is queued, or when a kept one is shown again; the landed message shares its form). Scheduled, held and earlier-version texts (`ScheduledMessage`, `HeldMessage`, `MessageRevision`) stay plain `Option<String>`: give them a `Body` when a screen shows them formatted. Sending a formatted body is the composer's (V3.2; `messages::body` sends plain text only). A link written in text that two runs with different marks split (`https://kizuna` plain, `.app` bold) isn't linked, though the server's link card finds it (the builder looks for links per run) | the screens that show scheduled, held and earlier versions; V3.2 |
| ⬜ | F-C11 | What a resync (C11: the hand-over from the socket thread overflowed, or the server's `Control.Resync`) doesn't bring back: profile and other changes left out on overflow aren't fetched again, as the catch-up asks only for people whose names it doesn't know (the same gap as on a plain reconnect); and a resync can send a few page or subscribe fetches twice. `HANDOVER_LIMIT` is 3,072 since O1 (the server's 2,000-event replay plus C11's 1,024; about 1.5 MB typical, about 190 MB at the worst) | When a store's owner makes its catch-up complete |
| ⬜ | F-O2 | What O2's network watch doesn't do yet: it is a probe of the default route every 5 s (`client/host-native/src/network.rs`, live sessions only), not a push from the OS. A push-based watcher per OS (macOS: SystemConfiguration or `nw_path_monitor`) needs an exception to the no-`unsafe` rule or a new dependency, which is the owner's call. The probe can't see a change that keeps the same source address, and IPv6 temporary-address rotation causes a harmless extra check ping. Windows and Linux are untried (the same GPUI sleep and wake hooks and `std` probe run there). Check on a real macOS build that the probe (a UDP socket connected to a documentation address, nothing sent) raises no Local Network prompt | The prompt check with S1's first real build; the rest by V4.6 |
| ⬜ | F-C20 | Two owners of the capability and channel-permission names: core keeps `CAPABILITIES` and `CHANNEL_PERMISSIONS` (C20) because the only crate that exports them, `kizuna-contract-authz` (`Capability::ALL`, `ChannelPermission::ALL`), depends on tonic, tokio and the SpiceDB client, so a portable crate can't use it. The fetch_roles and fetch_effective_permissions scenarios check both lists against the real server meanwhile. Fix: move the plain name lists into a portable contract crate both sides depend on | With the next change to the authz contract |
| ⬜ | F-O1 | What O1 left: the status bar (docs/04) has only "Synced" and "Syncing…", no place for "Resumed" / "Resynced" (`Engine::last_sync` has them; the design decides whether and where they show). The conformance scenario `resume_after_a_blip` covers a resume on the real server, not a resync (forcing one there takes the 60 s `REPLAY_AGE` or a restart); the mock, the scripted gateway and the engine tests cover it; a test hook on the server (a shorter `REPLAY_AGE` in the test node) would let conformance cover it too. Nor does conformance cover a broken socket (no goodbye: the server's `Replaced` path, where the old connection still looks alive): the conformance `Conn` can only close cleanly, and `LiveBackend` has no way to drop its TCP abruptly; a test hook to cut it (or a proxy in the test) would. The replay limits (2,000 events, 60 s) are the server's constants, copied by the mock (`client/core/src/mock_backend/sessions.rs`) and sized into `HANDOVER_LIMIT`: they belong in the envelope contract. A gap waits `GAP_GRACE` (2 s) after an event or the heartbeat shows it, a guess to tune once real traffic is measured (under database load a late event can miss it: one extra fill). A replay the app falls behind on (past `HANDOVER_LIMIT`, pushes left out) ends its poll in a resync after `Event::Replayed`: the alerts it held are let go before the resync's read states arrive, so an alert for a message read elsewhere meanwhile can show; holding them until the resync's `fetch_read_states` is answered would close it | With the status bar's design, or when the envelope contract next changes |
| ⬜ | F-T2 | Gaps T2's accessibility baselines show (none fails a check yet): the Pane preview exposes nothing inside its group (the Scrollbar's lines fixed by K11, 2026-12-10); Splitter nodes carry no value or position in the tree (K9 sets them: check whether GPUI drops them); the press specimen's held plates were named twice (fixed by K12); an empty field has an empty `TextRun ""` child. The resting scroll thumb is decorative (owner, 2026-12-10; the hovered and dragged thumb meet 3:1). Also from the owner the same day: docs/04 §9.10's "tall windows" means not short (≥ 560 px). From K15: `aria-haspopup` can't be expressed in GPUI 0.3.16 (AccessKit's `has_popup` isn't reachable from an element), so menu buttons (`Button`/`IconButton::popup`) are heard collapsed or expanded but not as opening a menu. From K17: GPUI 0.3.16 refreshes the whole window on mouse up, so a click redraws every cached view; that is the framework's, not ours, so render-count tests check hover only | K11 did the scrollbar; the rest with K9 follow-up, press core and text editor | Baselines updated; the decision in docs/04 |
| ✅ | F-C9 | (done in O1, 2026-12-11: `UpdateRequired` is followed by `Status::Suspended`, quiet, so Retry's welcome is a real reconnect; `Connecting` when a backoff wait ends and on Retry; a new session starts the attempts over) Kept from the old socket thread by C9 and C10 ("same behaviour"), to change in one small task afterwards: `UpdateRequired` leaves the status at a stale `Connected`, so after Retry and Welcome the engine sees connected → connected and doesn't run `messages.connected()` (`client/engine/src/events.rs:72`); no `Connecting` when a backoff wait ends or on Retry during one; a new session during backoff keeps the attempt count. **Found by C10 (2026-12-10):** the round trip in `Status::Connected { rtt }` is now whole milliseconds (`Connection` runs on `Moment`s; the old thread measured `Instant`s), so a local server shows 0 ms; the connect timeout counts from `Connection::new` in `LiveBackend::start_with`, not from the thread's first poll of the opening (microseconds apart); the driver's waits are floored to whole ms by `HostClock` (it ticks at or after `next_wake`, never early). **Changed by C10 (review):** the host's writes are bounded by `Connection::write_limit` (opening: the connect deadline, as the old thread's timeout covered the `Hello`; open: one heartbeat; a goodbye: `GOODBYE_TIMEOUT`, 1 s); before, a server that stopped reading held a session write, and so the beats and their silence check, or the goodbye on stop, forever. A write given up on is a lost connection; a goodbye given up on, an abandon | After C10 | Status events tested; the real-socket tests updated deliberately |
| ✅ | F-C17 | (done in O1, 2026-12-11: `Connection::set_session` with another token answers every command in flight or waiting `Refusal::NotConnected`, and forgets the session to resume) Commands in flight or in the outbox when the session token changes are re-sent under the new token (`Connection::set_session` keeps `in_flight` and `outbox`; `welcomed` re-sends them), so a send typed as person A can run as person B. The window is small (sign-out goes through an anonymous connection first, which answers UNAUTHENTICATED). Fix: on a token change, the connection answers its `in_flight` and `outbox` with a refusal (found in C17's review, 2026-12-10; older than C17) | C5.1 / O1, or a small protocol task before sign-in switching ships | A protocol test: commands queued as A are refused, never sent under B |
| ⬜ | F-S3 | What S3's channel view models can't show yet: (1) "Jump to first unread" has no engine intent to call: the store's window loads only the newest, older and newer pages, not the page around a seq (the contract's `HistoryAnchor::AroundSeq`), so the pill's model is ready and its jump isn't (S15's jump to a message needs the same intent); (2) no saved mark on a row: the client knows saved messages only from the saved list (`messaging.fetch_saved`), which nothing fetches until the saved panel asks; (3) people a message mentions who never wrote in the loaded history show as "@Someone": the engine asks for the profiles of authors only (`People::want` in `events.rs` and `settle.rs`), so it should also ask for the people a loaded message mentions; (4) your messages on their way show their mention tokens raw (`<@…>`), as `Outgoing.text` is a plain `String` until O4's outbox carries a `Body` (F-C31); (5) closed by O7: a send whose own push came before its answer showed twice until the answer; its own push now names the send's key and lands it | (1) a store and engine task before S4 ships the pill, shared with S15; (2) S14 (saved); (3) S4 (mentions, live), a small engine change; (4) O4 with F-C31; (5) done (O7) |
| ⬜ | F-S1 | What S1 left for later: (1) **the Kizuna mark** (§8.1): **done in K24 (2026-12-17):** the launch screen draws the kit's `Mark` (`kizuna-mark.svg` at `size-mark` in `accent-solid`) above the status, centred, in a leaf view of its own that fades it in once (§7.3 row 69); it stays where it is when "Taking longer than usual" appears (`apps/kizuna-desktop/src/launch/view.rs`). (2) **The main window's size** isn't in the spec: it opens at GPUI's default (cut to the screen), never under `layout-window-min-width` × `layout-window-min-height`, centred. (3) **F-C33's wipe is in the app** (`Prefs::account` wiped at launch when a live session starts with nobody signed in, and before every `sign_in_as`, `app_view/mod.rs`); once O1 lands it moves into the engine (ForgetAccountState when the signed-in person changes) so one owner decides, and the app's two wipes go. (4) **The licences window** uses the kit's settings page and waits for a design (S17's About). (5) **Releases:** the release build target and the size budget (`desktop_budget_mb` in the justfile) take the new crate at V4.6. (6) **F-O2's Local Network prompt** is checked on S1's first real macOS build. (7) F-C2's unused workspace entries: S1 uses arboard, gpui_platform, kizuna-session, log and winresource again. (8) **No app menu on Windows or Linux:** GPUI 0.3.16 draws menus only on macOS (`set_menus` only keeps the items elsewhere), so the licences, the appearance switch and Quit (its shortcut still works) can't be reached there; S17's Settings and About take the first two, and a Quit item goes in the shell. (9) **Release builds need `#![windows_subsystem = "windows"]`** in `main.rs`, or Windows opens a console window beside the app; debug builds keep the console for the log. (10) **The wipe-order test** (`tests/account_state.rs`) checks the account state is gone after a browser sign-in, not that the wipe comes before `sign_in_as`: the wipe could move after it and the test would still pass. (11) **The sign-in loopback listener reads one connection at a time** (`client/host-native/src/sign_in/loopback.rs`): a local program holding a connection open delays the browser's answer for up to its 1 s budget each time (a denial of service from this computer only; Cancel still works). (12) **`Startup::from_env`'s `Prefs::app()` is untested:** setting the variables it reads takes `std::env::set_var`, which is `unsafe` in edition 2024 | (1) done (K24); (3) after O1; (5), (8), (9), (10), (11) V4.6; (6) the owner's first kizuna-dev check; (12) when the app takes its settings through a test hook (V4.6); the rest with S17 |
| ⬜ | F-O4 | What O4 left: (1) **done in O5 (2026-12-17):** `kizuna-session` opens the signed-in person's database (`LocalStores`, the app's `LocalDbs`) as the session starts, before the first poll, and again after each browser sign-in, and hands it to the engine (`Engine::open_local`, which shows its snapshots and calls `keep_outbox`); a database that can never be read (`KeyLost`, `Unreadable`) is wiped and started over (`LocalDbs::open_or_start_over`), any other failure (the keychain locked, `Newer`) is logged and the outbox stays in memory; (2) **done in O5:** on `ForgetAccountState` and before a sign-in opens the next person's, the session wipes the database of the person it last opened for (`LocalDbs::wipe`), opened or not; (3) no status tells the person their outbox is in memory only (a log line today); (4) the key window is measured from when a send was written, not when it first went (earlier, so safe); within one run a send unanswered for more than a day still goes again by itself (the connection's in-memory outbox); (5) a send held for review isn't kept, so after a restart it no longer shows as yours until a moderator decides | (3) with the status bar's design; (4), (5) when they matter |
| ⬜ | F-K20 | Small items K20's reviews left, none a defect today: (1) `Limits::hold` (`media/limits.rs`) is public and not clamped, so a caller could set an hour and stop all eviction: clamp it (at most 1 s) in `clamped()`; its doc says the hold is zero "while the clock is stopped" but it is zero only when the theme's emoji fps is 0 (reduce motion); (2) `coming_back_to_an_emoji_loops_it_again` calls `hover()` directly, not through GPUI's pointer events, and nothing tests `rebuild` while an emoji is hovered (hover, type a search, hover the same emoji again, it loops); (3) `stills_check` compares only at 136 px. | One small kit task, with the next kit change to `media/` or the picker (before S5 uses the picker) | K20 | S5 |
| ⬜ | F-O6 | What O6 left: (1) restarts stopped after rapid panics show `Status::Offline`, whose words say offline; a status of its own ("Can't connect", with Retry) needs core, the engine, the session's labels and the banner. (2) A restart doesn't resume: the resume token is private to the panicked `Connection`, so the welcome is a new session and a signed-in engine catches up in full; protocol could hand the token over (as it would after a drop). (3) The default panic hook still prints the panic's message to stderr before the supervisor's line; the app sets no hook of its own | When the status bar's states are next designed (1); when the protocol's resume is next changed (2) |
| ⬜ | F-S2 | What S2 left for later: (1) **Read state on the rail and in the sidebar:** no unread pills, mention badges or bold unread rows yet (the rail and channel list models read no `Topic::Head`; C23's screens). (2) **Collapsed categories:** the tree draws every category expanded; collapsing needs the preference read by `ChannelListModel`. (3) **The sidebar's list is the first 200 rows** (`Window::top(MAX_ROWS)`) in a scroll area, not virtualized. (4) **Not built yet, shown as coming soon:** the rail's Direct messages, Create a workspace and Discover communities tiles and the sidebar's Inbox and Threads open a place whose main pane says what it will do; the header's Members (with the count), Pinned messages, Notifications and Call, the sidebar's workspace menu (its chevron) and Direct messages section, and the account strip's presence picker are disabled with a reason; the right panel says what it will hold (S8, S9, S10, S11, S12, S14, S18). (5) **No custom title bar,** so no centred search trigger (S15); the connection banner runs across the top of the main area, above the channel header (§9.5), not over the right panel. (6) **Announcements:** nothing draws `Session::announcement()` yet; the kit's connection banner and the status bar are polite live regions, and the engine announces the same connection changes, so a session-wide live region must not repeat them. (7) **The main pane keeps S1's content** (who is signed in, the refused-appearance failure, Sign out) until S4's channel screen takes it. (8) **The account strip's presence and status:** the sample shows an online dot and a status ("Reviewing v2"); until S11 the avatar shows you online (even while offline) as a disabled presence-picker button with a reason, and the status line says "Status coming soon". (9) **Layout sync:** the sizes are sent only when the pointer or a key comes up, and a change from another device that arrives during a drag can be lost. (10) **The sidebar's head is the kit's pane header,** so the workspace name is in `title`, not `title`'s workspace variant: the kit's `TitleKind` needs a workspace kind (app crates set no text style by hand); the whole head is not yet the menu button §9.5 asks for (only its chevron is). (11) **The rail's Tab stop** stays on the last tile focused instead of following the open workspace, and the rail is buttons, not a list. (12) **The rail's loader** shows at once, as an icon with no words (it should wait `delay-pending` and say what loads). (13) **The channel header:** no member count or faces, the glyph's size and tone are not checked against §9.5, and a private forum has no trailing `lock`. (14) **Coming-soon places can be activated** (the rail's tiles, Inbox, Threads): the owner should confirm that, or make them disabled with a reason like the header's. (15) **Headings and names:** the main pane's heading order (the channel's level 1, then S1's level 2) needs a pass, and "Inbox" is heard twice when it is open (its row and its heading). (16) **Test gaps the re-check left (2026-12-17):** focus into the right panel and back is tested only in the wide (docked) window, not the medium/compact overlay; nothing asserts the status bar's polite live property (GPUI's debug tree omits it); no fixture shows "Synced" at rest (all are mid-sync) | (1) C23 screens; (2), (3) S14; (4) each named task; (5) S15; (6) S5 or T5's a11y pass; (7) S4; (8) S11; (9), (11)–(13), (15) a shell follow-up; (10) S12; (14) the owner |
| ⬜ | F-T5 | What T5's `bench-app` leaves: (1) **v1's typing and history phases** have no v2 screen yet: add them (typing into the composer, 100,000 messages scrolled up with pages loading) to `apps/kizuna-desktop/benches/app_frames/` with the composer and the message list, judged against v1's typing 0.70 / 1.13 / 3.10 and history (0.3.16) 1.36 / 1.94 / 2.34; the connection update then gets its own floor (today it borrows typing's). (2) **Per-view draw times:** GPUI's profiler journals a view only when its own work in a draw phase reaches 0.5 ms (`VIEW_TIMING_FLOOR`), and no v2 view does, so the bench's per-view picture is the render counts; revisit if a GPUI bump lowers the floor or makes it settable. (3) The profiler's draw counts include the draws `render_to_image` makes for the copy back (about two per frame). (4) CI's clippy lints the bench without the `profiler` feature only: the `cfg(feature = "profiler")` half (`profile.rs`) is linted on owner runs (`cargo clippy -p kizuna-desktop --all-targets --features profiler`) | With S3 / the composer screen; (4) at T6's next change |
| ⬜ | F-O7 | What O7's review left: `MockBackend` names its sends' keys (`Backend::key`) but keeps the trait's default `send_keyed` (`client/core/src/mock_backend/serve.rs:259`), which sends a kept send as a new command under a new key, against the trait's rule that a backend naming its keys keeps the one it is given. Nothing runs a kept outbox against the mock yet. (Also found, fixed in O7: a send landed by a page or resync answer the store then ignored lost its row until the next fetch; a send now lands only by a message the store took.) | With F-O4 (1), or when a test first runs a kept outbox against the mock Also (re-check, 2026-12-17): the early return for a landed send's late answer (`client/engine/src/events.rs:98-100`) skips `messages.slow_mode(...)` and the `slowed(...)` check, so a slow-mode countdown or rate limit carried on that answer isn't started; the next send may be refused once (the retry policy handles it) |
| ⬜ | F-O5 | What O5 left: (1) **not kept between runs:** people's names and presence (a kept page's authors are known by id only, until their profiles are fetched), read states and heads (no unread on a cached launch until the server answers), the workspace policy (Create a workspace waits for the server), DMs, threads' and forums' own windows, a window scrolled back from the newest page (only a window at its newest is kept, its newest `HISTORY_PAGE_MAX` messages); (2) someone in no workspace isn't opened from the store (an empty rail isn't kept), so their launch still waits for the connection; (3) nothing says the window shows saved state while it catches up (the status bar says Connecting or offline; with F-O1's "Resumed" / "Resynced"); (4) snapshots are written `SNAPSHOT_EVERY` (5 s) after a change, at once on sleep and on quit: a crash loses at most the last 5 s, which the next resync brings back; (5) the outbox and the snapshots share one `FORMAT` (1): a change to either's stored shape bumps it and drops both; (6) `KIZUNA_NO_KEYCHAIN` runs and the Sample open no database; (7) **DMs and channels outside a workspace's list don't come back from the cache** (only channels the kept sidebars list open again): fix with S8 (DMs) and S14 (browsing and joining channels you haven't joined); (7b) a workspace that is gone has its windows found only through its channel list (a window of its channel the list didn't hold stays until it is no longer recent); (8) **review, 2026-12-17:** a database whose keychain entry is gone (`NoEntry`, read as `KeyLost`) starts over, which drops kept unsent messages if that was transient: probe the keychain first, and tell the person how many sends were dropped; (9) a failed `open_local` isn't tried again during the run (the outbox stays in memory until the next launch); (10) encoding and the SQLCipher write run on the main thread, up to about 2 MB a window: move them off it, or keep a row per message; (11) the quit hook itself (`cx.on_app_quit`) is untested; what it runs (`Session::at_quit`) is | (1) with the screens that show each (C23, S11, S8); (2), (3) with the status bar's design; (7) with S8 and S14; (4)–(6), (7b), (9) when they matter; (8), (10) before V4.6; (11) with a GPUI quit test harness |
