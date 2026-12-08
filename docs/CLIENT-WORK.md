# Client work: the trackable plan

**Owner decision (2026-12-08):** the GPUI desktop app is the only client being built. Flutter (mobile and Flutter web) comes later and must reuse the desktop's API integration, data layer and UI logic, not rewrite them. So the desktop code is restructured now so that this reuse needs no rewrite later, without building anything for Flutter yet. A React web app was considered and dropped; the web client will be Flutter web.

The same file tracks the desktop's look and feel: phase K grows and tidies the UI kit, so every screen C4 rebuilds is drawn from it.

This file is the checklist for that work: the order, the status and what "done" means. It sits beside [SERVER-WORK.md](SERVER-WORK.md). The architecture it changes is [docs/02 §15](02-ARCHITECTURE.md) and [docs/01 §6.1](01-SOFTWARE-DESIGN.md); the wiring rules it keeps are in [client-contract.md](design/client-contract.md). When a step's status changes, update it here, and in ROADMAP.md if the step is part of a slice, in the same commit.

**Status:** ✅ Done · 🚧 In progress · ⬜ To do · ⏸ Waits for an owner decision

## Why: what the review found (2026-12-08)

The transport is in good shape: the `Backend` trait is sans-IO (the caller passes the time and polls), the contracts are shared with the server, the stores are plain Rust, and mock and live share conformance tests. What blocks reuse sits above it:

1. **The app's orchestration is a GPUI entity.** `client/session/src/lib.rs` (1,244 lines) decides what to fetch when, subscribes again after `Welcome`, sends optimistically, retries and signs out, all through `Context<Self>`. Flutter can use none of it. It also imports the design system (`ScreenState`) and GPUI's `SharedString` into the store layer.
2. **View logic lives in the app crate.** `apps/kizuna-desktop/src/shell/server_messages.rs` (2,508 lines) and `server_channels.rs` (1,537) mix pure logic (rows, day dividers, list diffs, labels, announcements) with drawing, inside `impl ShellView`.
3. **Two screens per area.** The sample's message pane (`features/messaging`) and the live one (`shell/server_messages.rs`) are separate, against [the rule](design/client-contract.md) that real screens reuse the sample's.
4. **Coarse redraws.** The shell redraws on *any* session change (`shell/mod.rs:518`, `cx.observe(&session, …)`): a round-trip update or one profile redraws everything.
5. **The API layer is a set of closed enums.** Adding a command edits `Command`, `Reply`, the `wire()` match, the reply decoder, `HybridBackend::routes`, `MockBackend` and `Session`. IDs are `String`s, and `uuid_bytes(..).unwrap_or_default()` sends an empty ID on bad input. `BackendError::Server(String)` drops the server's `ErrorCode`.
6. **The docs promise more than the code does.** §15 describes bounded channels, a sync thread, a SQLCipher cache and an engine restarted after a panic. The code has unbounded channels (`live_backend.rs:128-129`), no local store, an in-memory outbox (lost on quit), and no network-change handling.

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

## Where we are going

```
contracts/*              wire protocol, shared with the server (unchanged)
client/                  ── PORTABLE: no gpui, no sockets, threads, clock or keychain; CI-compiled for wasm32
  core          domain types, Backend trait, MockBackend, rules, sample data
  protocol      sans-IO connection (handshake, heartbeat, backoff, outbox, resend, resume),
                per-context wire mapping, typed IDs, ApiError{code}
  store         Workspaces, Channels, Messages, People, derived values (unread defined once)
  engine        orchestration (today's Session logic): intents in → effects + changed topics out
  view          presenters: message rows, day dividers, sidebar sections, labels, a11y text
  rich-text     editor model (unchanged; already portable)
client/host-native       ── I/O: socket thread (tokio-tungstenite + rustls), HTTP, keychain,
                            sign-in loopback, later the SQLite + SQLCipher cache
client/session           ── the GPUI binding, thin: drives the engine, per-topic entities
client/ui-kit, ui-gallery   GPUI components and their workshop; grown and tidied in phase K
features/*               render view models; no logic, no mock:: reads
apps/kizuna-desktop      composition root: windows, launch, update, wiring; no screen logic
```

Dependencies point one way: `features → session → engine → store / protocol / view → core → contracts`. When Flutter arrives it replaces `session`, `host-native` and `features` only; everything marked portable is reused as is.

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
- **Heavy work off the UI thread:** protobuf decoding and, later, rich-text parsing run on the socket thread.
- **Bounded hand-over** between socket and engine; overflow resyncs, the way the server handles slow sessions.
- **Measured:** `just bench-app` and `just bench-list` before and after; a step may not make them worse.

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
- The mock and the server speak through the same engine: sample data is served by `MockBackend`, so screens can't tell which backend is behind them ("the backend swaps whole", client-contract.md).

## The gate: a step is done only when all of this holds

1. **Nothing visible changes unless the step says so.** The inventory, ledger and accessibility snapshots are unchanged, or changed on purpose and reviewed.
2. **Layers hold.** `cargo xtask check-boundaries` and `just portable` (wasm32 check of the portable crates) pass. No gpui, sockets, threads, clock reads or keychain in portable code.
3. **Tests at every level:**
   - portable logic tested without windows, with a fake clock;
   - GPUI tests for wiring only;
   - the conformance suite (mock and live) for every command touched;
   - the real-socket live tests.
4. **Not slower.** `just bench-app` and `just bench-list` are no worse than the recorded baseline. No new work per event on the main thread.
5. **Checks pass:** nextest, clippy `-D warnings`, fmt, `just ledger`, `cargo machete`, `just deny`. New and touched files at about 500 lines or less.
6. **Docs agree:** this file, docs/02 §15 (and ROADMAP when the step is part of a slice) updated in the same commit. Committed locally; no push until the owner says.

Builds follow the machine-heat rule: `CARGO_BUILD_JOBS=2`, `--test-threads 2`, no back-to-back full gates.

## Baselines

Recorded 2026-12-08; C0.1 adds the frame times.

| Measure | Now | Target | Phase |
|---|---|---|---|
| Lines in `client/session/src/lib.rs` | 1,244 | ≤ 400 (a thin binding) | C1 |
| Lines in `shell/server_messages.rs` + `server_channels.rs` | 4,045 | 0 (one screen per area) | C4 |
| `mock::` reads in screen code (`mock-reads.toml`) | 316 | 0 | C4 |
| Non-test source files over 500 lines (client, features, desktop) | 61 | goes down only; new files ≤ 500 | every phase |
| Client logic checked for wasm32 in CI | 0 lines (5,800 checked by hand) | all portable crates | C0 → C4 |
| Commands in the closed `Command` enum | 17 | 0 (per-context files) | C3 |
| Ledger items `live` / `store` / `mock` | 44 / 4 / 148 | all `live` (follows the server slices) | C4 |
| `just bench-app`, `just bench-list` frame times | to record (C0.1) | no worse; better after C2 | C0, C2 |
| Raw `px(…)`, colour and duration literals in screens (`features/*`, desktop app) | 143 | deliberate exceptions only, each with a reason | K |
| Kit files over 500 lines (`client/ui-kit`) | 14 | 0 | K |

## C0. Guardrails (no visible change)

| Status | Step | What | Done when |
|---|---|---|---|
| ✅ | C0.0 | Review and feasibility checks (this file's "Why" section) | 2026-12-08 |
| ⬜ | C0.1 | Record the baselines: `just bench-app`, `just bench-list` (frame times into the table above) | Numbers in the table |
| ⬜ | C0.2 | ADR 038 "Portable client core" in docs/02 §17. Bring docs/02 §15 and docs/01 §6.1 in line with the code: mark the sync thread, bounded channels, local store and panic restart as planned, each with its phase here | ADR merged; no claim in §15 that the code doesn't keep |
| ⬜ | C0.3 | Split `client-core`. New `client/host-native` takes `live_backend` (and its tests), `gateway`, `health`, the HTTP and loopback parts of `sign_in` and `invite_preview`, the keychain `Vault`, and the file I/O of `prefs`. `client-core` keeps the types, the `Backend` and `Vault` traits, `MockBackend`, `rules` and `mock`. `MockBackend` takes the time from its caller (its 3 clock reads go). Decide where PKCE's hashing and randomness live: a pure-Rust crate checked for wasm32, or a port | `client-core` has no I/O dependency; all tests green |
| ⬜ | C0.4 | Mark portable crates with `[package.metadata.kizuna] portable = true`. `check-boundaries` refuses them gpui, gpui_platform, Tokio's `rt`/`net`, tungstenite, ureq, reqwest, keyring, rusqlite and rustls. Its source scan (like the token check) refuses `Instant::now`, `SystemTime::now` and `std::thread` in their non-test code | A probe dependency on gpui in `client-core` fails the check |
| ⬜ | C0.5 | `just portable`: `cargo check --target wasm32-unknown-unknown` of every portable crate. Add `targets = ["wasm32-unknown-unknown"]` to `rust-toolchain.toml` so every machine and CI has it; run in CI. If a portable crate ever needs randomness, enable `getrandom`'s browser backend for wasm32 only | CI job green on `client-core` and `rich-text` |
| ⬜ | C0.6 | Strict lints for portable crates: deny `unwrap_used`, `expect_used`, `indexing_slicing`, `panic` outside tests | Clippy green |

## C1. The engine and stores out of GPUI (no visible change)

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | C1.1 | `client/store`: move `Messages`, `Channels`, `People`, `Workspaces` and their tests from `client/session`, unchanged. `kizuna_session` re-exports them, so features don't change | Moved files compile for wasm32; tests green |
| ⬜ | C1.2 | `client/engine`: an `Engine` holding the backend, the stores and the account. It takes intents (`OpenChannel`, `SendMessage`, `LoadOlder`, `SignIn`, …), `poll(now)` and `next_wake()`, and returns what changed (topics), effects (HTTP calls, saving or clearing the session, announcements) and replies. The logic of `Session::apply`, `settle_stores`, `status_changed`, `slowed`, `subscribe` and sign-in/out moves here: the clock becomes a parameter, `emit` and `notify` become returned topics, `spawn` becomes effects | `client/engine` compiles for wasm32; has no GPUI type |
| ⬜ | C1.3 | `client/session` becomes the binding: it drives the engine from GPUI timers and the backend's `news()`, runs effects on the background executor, and turns topics into `SessionEvent`s. Its public methods stay and delegate, so no feature changes. `ScreenState` and `SharedString` stay on this side | `session/lib.rs` about 400 lines or less; every existing GPUI test green |
| ⬜ | C1.4 | Move `client/session/src/tests.rs` (1,144 lines) to engine tests in plain Rust with a fake clock; keep a few binding tests for the GPUI wiring | Engine tests run with no window; total coverage not lower |

## C2. Redraw only what changed (no visible change; faster)

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | C2.1 | Topics and a revision count per topic in the engine | Unit tests: each intent and event marks exactly its topics |
| ⬜ | C2.2 | Per-topic subscription in the binding. Choose between one small entity per topic, or one event filtered by topic, by measuring both on `just bench-app` | Choice and numbers written in ADR 038 |
| ⬜ | C2.3 | Replace the shell-wide observe (`shell/mod.rs:518`) and every feature's catch-all `SessionEvent` subscription with topic subscriptions | No `cx.observe(&session, …)` left |
| ⬜ | C2.4 | A test that counts renders: a profile arriving, or a round-trip update, doesn't redraw the message pane | Test green |
| ⬜ | C2.5 | Re-measure and record; the bench budget joins the gate | Frame times recorded; better than C0.1 |

## C3. The protocol as a state machine; a typed API (no visible change)

The riskiest phase: each step is its own commit, and the real-socket live tests must stay green throughout.

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | C3.1 | A monotonic millisecond time type in the `Backend` trait and the engine instead of `std::time::Instant`; hosts convert | Portable crates name no `Instant` |
| ⬜ | C3.2 | `client/protocol::Connection`: the state machine taken out of `LiveBackend::run`, `session`, `wait` and `connect`. Inputs: opened, frame bytes, closed, tick, send, resend, set session, retry now. Outputs: frames to write, open or close the socket, events, next wake. Fake-clock tests for backoff (seeded jitter), heartbeat timeout, outbox, resend after a drop, `UpdateRequired`, `SignedOut` and `Control.Reconnect` | Pure; wasm32 check green; new tests green |
| ⬜ | C3.3 | `host-native`'s socket driver: the Tokio thread owns the socket and feeds `Connection`; `LiveBackend` is driver + `Connection` behind the `Backend` trait | All 1,659 lines of live tests green, unchanged |
| ⬜ | C3.4 | A bounded queue from the socket thread to the engine; on overflow the connection resyncs instead of growing | Test: a burst beyond the bound ends in a resync, nothing lost |
| ⬜ | C3.5 | Commands and wire mapping per context: `protocol/src/wire/{identity,directory,conversation,messaging}.rs`, and the `Command` / `Reply` enums split by context. `wire()`, the reply decoder and `HybridBackend::routes` stop being shared matches | Adding a command touches its context's file, the engine and the mock only |
| ⬜ | C3.6 | Typed IDs (`Id<T>`, 16 bytes, shown as a UUID), parsed once where data enters; no `unwrap_or_default` on IDs | A bad ID is an error at the edge, never an empty ID on the wire |
| ⬜ | C3.7 | `ApiError` with the server's `ErrorCode`; `Refusal` for checks made on the device; one retry policy in the engine. Screens show permission denied, not found and try again by code | Conformance tests per code |
| ⬜ | C3.8 | Plan `HybridBackend`'s removal: list the commands still answered by the mock. Delete it when the list is empty | List in this file; deleted when empty |

## K. The kit: one look, grown on demand

K runs beside C1–C3. It touches `client/ui-kit`, `client/ui-gallery` and how screens are styled, not the engine, so it doesn't collide with that work. C4 builds every screen from what K leaves. The look itself is settled ([docs/04](04-DESIGN-LANGUAGE.md) v1.9: OKLCH palettes, light, dark and high contrast with 93 contrast checks, motion tokens and springs); K makes every screen keep to it.

**What we found (2026-12-08):**

- The kit is broad: 45 modules, about 19,350 lines. It has buttons; checkboxes, switches, radios, tabs and selects; form fields and setting rows; headings; cards and tables; lists; menus; overlays and toasts; the virtual list; the shell's panes; the screen states; and the rich-text editor. Animation is already almost all in the kit: only `launch.rs` animates on its own.
- Screens step around the kit with fixed values: 143 raw `px(…)`, colour and duration literals in `features/*` and the desktop app (dialog widths of 440 and 560, label columns of 90–180, list heights), where docs/04 says no view uses a raw value.
- Each screen draws its own list rows and cards: people and admin members, sessions, security activity, inbox, keybindings, agent activity and approvals, forum, panels. Which of them share a shape hasn't been checked.
- 14 kit files are over 500 lines; the largest are `text_editor.rs` (3,127), `menu.rs` (1,064) and `text_editor/menus.rs` (920).
- The screens' `label` functions build screen-reader text. That is presenter logic, so it moves to `client/view` in C4, not to the kit.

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

| Status | Step | What | Done when |
|---|---|---|---|
| ⬜ | K0 | Audit, no code change. Check each kit component against rules 2–4: builder shape, states, Gallery page, accessibility test. Map each screen's raw literals and local row or card to an existing component, a new token, or a candidate component (a candidate only where two screens share the shape). Compare the docs/04 §7.3 motion catalogue with what the kit implements | Audit table in this file |
| ⬜ | K1 | A ratchet. The source scan in `check-boundaries` counts, per file outside `client/ui-kit`, raw `px(`, `rgb(`/`rgba(`/`hsla(` and `from_millis(` into a checked-in list, like `mock-reads.toml`. The count may only go down | A new raw literal in a screen fails the check |
| ⬜ | K2 | Size tokens for what screens hard-code today: dialog widths, label columns, panel and list heights, picker cells. They go into `design-tokens.json` and docs/04 §4 (generated tables), then replace the literals | Raw-literal count down to the deliberate exceptions, each with a reason |
| ⬜ | K3 | API consistency. Bring the outliers K0 finds to rule 4's builder shape and full state set. The Gallery shows every component in every state, theme and density | Gallery complete; accessibility snapshots green |
| ⬜ | K4 | Promote the shared shapes K0 found to the kit (rule 2), deleting the screen copies in the same commit | No two screens draw the same row or card locally |
| ⬜ | K5 | Split the 14 kit files over 500 lines into focused modules; the public API stays the same | No kit file over about 500 lines |
| ⬜ | K6 | Motion. Every §7.3 catalogue entry is a kit function (overlay enter and exit, list insert and remove, pane open and close, the hop…), and reduce motion is honoured in one place. `launch.rs` uses these functions too | No `with_animation` outside the kit; `just bench-app` no worse. Smoothness under load needs C2 |
| ⬜ | K7 | The look-and-feel review, written as a checklist in this file. Each screen is checked in light, dark and high contrast; at three densities; with text at 90–130 %; in narrow and wide windows; and by keyboard only. Check it in the Gallery and in the app, against docs/04. C4 runs the review per area; fixes go into the kit first and the screen second | Checklist in this file; C4 uses it from C4.3 on |

## C4. Presenters and one screen per area ⏸

This is the one-screen migration the owner stopped on 2026-12-06 as too long at the time; its audit and staged plan were discarded and must be redone. **Starts only with the owner's go-ahead.** It follows the server slices area by area, and the sample stays the UX spec: nothing it shows goes missing ([client-contract.md](design/client-contract.md)). Anything the server can't serve yet shows as "coming soon" in its place. Each area's screen is built from the kit only (phase K's rules) and passes K7's look-and-feel review before it counts as done.

| Status | Step | What | Done when |
|---|---|---|---|
| ⏸ | C4.0 | Owner go-ahead; redo the audit (each area: sample parts, live parts, gaps) | Audit table in this file |
| ⬜ | C4.1 | `client/view`: move the pure logic of `server_messages.rs` (`entries`, `diff`, `row_label`, `delivery_label`, day names, announcement batching) and of `server_channels.rs` (sidebar sections) with its tests | Compiles for wasm32; the moved tests pass unchanged |
| ⬜ | C4.2 | Sample data behind `MockBackend`: the sample workspaces' data (`features/*/src/model.rs`, `client/core/src/mock.rs`) is served in the contract's shapes (client-contract.md, step 3) | `mock::` reads in `features/` go down per area |
| ⬜ | C4.3 | Messages: `features/messaging` draws view models for the sample and for real channels alike; delete `shell/server_messages.rs` once the inventory shows nothing is lost, and with the owner's OK | One message pane; inventory and ledger green |
| ⬜ | C4.4 | Sidebar and channels: the same for `shell/server_channels.rs` | One sidebar |
| ⬜ | C4.5 | Remaining areas in server-slice order (DMs, people, notifications, settings, overlays, admin), one row each, added as their server slices land | Each area has one screen |
| ⬜ | C4.6 | Split every touched file over about 500 lines | The over-500 count only goes down |

## C5. Offline and resilience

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
| C0 | Contracts, rich text, domain types, `MockBackend`, rules |
| C1 | + the stores and all orchestration (what to fetch when, optimistic sends, retry, sign-in state) |
| C2 | + the topic model Flutter's providers subscribe to |
| C3 | + the protocol: handshake, reconnect, outbox, resend, resume; typed IDs and errors |
| K | The design tokens: Flutter's theme can be generated from `docs/design/design-tokens.json`. The kit's widgets are GPUI and aren't reused |
| C4 | + the presenters: rows, dividers, sidebar sections, labels, accessibility text |
| C5 | + offline rules: the cache's logic (behind a port), the persisted outbox, lifecycle |

Flutter still writes its widgets, a Dart binding, and one I/O host per platform.

## Decisions for the owner

| Status | Decision | Recommendation |
|---|---|---|
| ✅ | The web client is Flutter web, not React (2026-12-08) | n/a (decided) |
| ✅ | Flutter builds and bundles the Rust core with **Dart build hooks** (`hook/build.dart`, code assets; Dart 3.10+, Flutter 3.38+), not Cargokit or per-platform Gradle, CMake and CocoaPods scripts (2026-12-08) | n/a (decided). The core's crates must keep building as a `cdylib` for every Flutter target; C0.5's checks grow mobile targets when F.1 starts |
| ⏸ | When C0–C3 start: now, beside the server work, or after it. They wire no screens, so they don't conflict with server-first, but they take time from it | C0 and C1 soon: they are small and stop new client code from landing in the wrong layer |
| ⏸ | When K (the kit) starts | K0 and K1 with C0: an audit and a check, no visible change. Then K2–K6 beside C1–C3; they touch the kit and screen styling, not the engine, so two agents can work side by side |
| ⏸ | C4 (one screen per area) go-ahead | After the server covers an area, area by area |
| ⏸ | The binding on top of build hooks (owner, 2026-12-08: either is acceptable): **flutter_rust_bridge's build-hooks backend** (preferred) or **plain `extern "C"` functions bound with `@Native`** (fallback) | flutter_rust_bridge, if F.1 confirms its build-hooks backend has left beta and its web requirements (a separate `build-web` step; cross-origin isolation headers) suit our web deployment. Otherwise raw `@Native`. The core supports both the same way, so C0–C5 don't wait on this |
| ⏸ | Web session storage (cookie or token) | Decide with F.4; it changes the gateway |

## Follow-ups found while building

| Status | Step | What | When |
|---|---|---|---|
