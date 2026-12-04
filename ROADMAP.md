# Kizuna roadmap

Revised 2026-12-04 after the [pre-Phase-2 review](docs/REVIEW-before-phase-2.md).

The delivery plan, phase by phase and slice by slice, with live status. This file is the **single source of truth** for what is done and what comes next. The reasoning behind each piece lives in the design docs ([software design](docs/01-SOFTWARE-DESIGN.md), [architecture](docs/02-ARCHITECTURE.md), [database](docs/03-DATABASE-DESIGN.md), [design language](docs/04-DESIGN-LANGUAGE.md)).

**Progress:** 20 of 100 numbered slices done (Phases 17–18 are not sliced yet) · Step 0 (doc fixes) done · current: **slice 3.1** (sign in with ZITADEL)

**Status legend:** ✅ Done · 🚧 In progress · 🟡 Partly done · ⬜ To do

## How every slice is built

Each slice is small (about 1–5 days), **visible** (something new on screen; an ops-only slice is made visible through an OpenObserve dashboard or a `kizuna` CLI command instead), **testable** (at least one automated end-to-end check) and **demoable**:

1. Design the UI in GPUI against the mock backend (all states, keyboard-operable, screen-reader-labelled).
2. Define the contract: commands and events in the contract crate, with golden tests. The protocol stays at v0, with breaking changes allowed, until the first tester build; then it is frozen (N and N-1, `buf breaking` in CI).
3. Build the server side: handler, task or actor placement, storage, audit, metrics.
4. Implement the commands in the live backend. One conformance suite runs against both the mock and the live backend. The app swaps the whole backend at once, never per feature; commands the server doesn't implement yet return `UNAVAILABLE`.
5. Verify: unit + integration + end-to-end tests and a demo script, then merge.

A slice is **done** only when it meets the Definition of Done in the [software design, §7](docs/01-SOFTWARE-DESIGN.md). Mock screens for Phases 10–19 are sketches, not specs: each is redesigned against the contract when its slice starts.

## Delivery order

Slice IDs keep their phase numbers, so the build order differs from the numbering. The rule: get data shapes, keys, identifiers and the protocol right first, because they force rewrites; add infrastructure behind ports just before its first consumer, because that is cheap. Each milestone ends with a human check.

| Status | Step | Slices, in order | Human check |
|---|---|---|---|
| ✅ Done | **Step 0: doc fixes** | ADRs 027–037 written; software design, architecture, database and roadmap updated to match (no code) | The owner reviews the revised docs |
| ⬜ To do | **Milestone A: two people chat on two machines** | 2.1 → 2.2 → 2.3 → 2.10 → 3.1 → 3.2 → 3.3 → 2.9 → 4.1 → 4.2 → 5.1 → 6.1 → 6.2 → 6.3 → 2.11 | Demo with a second person on a second machine: create an account, sign in, join by invite, chat. VoiceOver pass over the Phase 1 shell (open since 1.3) and the new sign-in, join and channel screens. The dev server goes to testers here |
| ⬜ To do | **Milestone B: usable every day** | 2.4 → 7.2 → 7.4 → 8.3 → 8.1 → 9.1 → 7.3 → 13.1 → 13.2 → 11.1 → 7.1 → 6.4 | The owner and the testers use Kizuna as their everyday chat; VoiceOver pass over replies, mentions, unread, presence, DMs, notifications and uploads. Replies and mentions come before unread (8.3) because mention badges count them; presence comes before DMs, whose list shows it |
| ⬜ To do | **The rest** | Each infrastructure slice lands just before its first consumer: 2.6 once there is something to break (after Milestone A) · 2.7 before 7.5 or 11.2, whichever comes first · 2.5's JetStream part before 12.2 · 2.8's Valkey L2 with 15.5. Compliance slices 14.3–14.7 come after the production identity policy (Phase 16). Everything else follows phase order | Each phase ends with its demo scripts run and a VoiceOver pass over its screens |

**Before community testers** (v1 is for teams and communities): `@everyone` / `@role` mentions computed on read (8.3), the search permission filter cached per user (12.2), and basic moderation and anti-spam (10.4 with reports, gateway rate limits from 2.3, invite limits from 4.2) come forward.

**Real data** may enter only after 2.11 (off-site backups and a restore drill) and 16.1 (MFA enforced in ZITADEL); see the [software design, §8](docs/01-SOFTWARE-DESIGN.md).

## Phases

| Phase | Name | Visible outcome |
|---|---|---|
| 0 | Project setup | App window and server talk; CI green; local infra up |
| 1 | Design system and full mock shell | The whole product is clickable with mock data |
| 2 | Runtime and realtime foundation | Live connection with resume and rate limits; runtime dashboard in OpenObserve; ZITADEL and SpiceDB running; NATS private; backups off-site with a restore drill |
| 3 | Identity (ZITADEL) | Create an account and sign in with ZITADEL, join by invite, sessions, profile |
| 4 | Workspaces and membership | Create/join workspaces, member list, switcher |
| 5 | Channels | Real channels and categories in the sidebar |
| 6 | Messaging core | Real-time chat between two clients |
| 7 | Message interactions | Edit, delete, reply, react, mention, pin, save |
| 8 | Presence and awareness | Presence dots, typing, unread badges |
| 9 | Threads and DMs | Thread panel, DMs, group DMs, forums |
| 10 | Roles, permissions, moderation | Role editor, overwrites, bans, audit viewer |
| 11 | Files and media | Uploads, previews, unfurls |
| 12 | Search | ⌘K and full-text search |
| 13 | Notifications | Inbox, OS notifications, preferences |
| 14 | Compliance features | Export, erasure, retention, legal hold, eDiscovery |
| 15 | Scale and resilience hardening | Small-box load proof, zero-loss restarts, chaos reports; scale-out when needed |
| 16 | Production identity policy | MFA enforced in ZITADEL, corporate SSO through ZITADEL, session policies (with 2.11, unlocks real data) |
| 17 | Voice and video (optional) | Voice channels, huddles, screen share |
| 18 | Integrations | Webhooks, slash commands, bots |
| 19 | AI agents | Agents act as users under delegated grants via MCP |

## Slices

Columns: **UI** = what you see · **Server** = what is built · **Test / Done when**

### Phase 0: Project setup

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ✅ Done | 0.1 | Workspace and toolchain | `kizuna-desktop` opens a window showing name, version, commit | Cargo workspace, pinned toolchain, crate skeletons (Architecture §3) | CI runs fmt, clippy `-D warnings`, test, deny, audit; window opens in a GPUI test |
| ✅ Done | 0.2 | Dev infrastructure | Splash shows **Server: reachable / unreachable** plus a dependency checklist (Postgres 18 ✓ · NATS ✓ · Valkey ✓ · OpenSearch ✓ · OpenObserve ✓ · OpenBao ✓ · SeaweedFS ✓), polled every 2 s | `kizuna serve` exposes `/livez` and `/readyz`, and `kizuna doctor` checks every dependency and version. Mac: Postgres.app 18.7 + `brew install nats-server valkey`. Dokploy: OpenSearch, OpenObserve, OpenBao and SeaweedFS (`kizuna-dev`) | `kizuna doctor && just test-e2e` pass; stopping any dependency flips its item red within 2 s; `kizuna doctor` refuses Postgres < 18 |
| ✅ Done | 0.3 | Telemetry to OpenObserve | Diagnostics panel shows client/server versions, uptime, live server CPU/RSS, and the last trace ID (click → opens the trace in OpenObserve; Copy; keyboard-reachable) | `tracing` + OpenTelemetry → OTLP/HTTP to **OpenObserve** (logs, metrics, traces); W3C `traceparent` continued, `x-trace-id` returned; redaction layer on stdout, spans and logs; `/diagz`. No `/metrics` endpoint: OTLP push only (ADR 025) | One request's log and trace are in OpenObserve under the same trace ID (and span ID); its duration is on the span and in the route's `http.server.request.duration` histogram. Metric points cannot carry the trace ID yet (the Rust SDK has no exemplars) |
| ✅ Done | 0.4 | Config and secrets | Environment badge in the header (DEV muted · non-prod environments in prod mode amber · PROD red, announced to screen readers); Diagnostics shows environment, mode and how many secrets came from OpenBao / env / files; `kizuna config` prints the effective config and each secret's source (never values) | Layered config: TOML → `KIZUNA__SECTION__KEY` overrides → secrets from env → **OpenBao KV** (AppRole login, read, revoke) → secrets dir (dev fallback with a warning). `[deployment] mode` guard: prod refuses fake auth (was PIN login), secrets from files, unreachable OpenBao and plain HTTP to remote hosts, listing every violation at once | Prod mode with PIN auth refuses to boot (test); also tested: secrets on disk, plain HTTP, all violations listed, clean prod boots, override typos rejected, OpenBao login/read/revoke against a fake server; verified live against dev OpenBao (5 secrets from OpenBao) |
| ✅ Done | 0.5 | Licence gate | Diagnostics → "Open-source licences" screen lists every dependency and its licence (generated): ↑/↓/Home/End move through the crates, the selected crate's licence text shows alongside, Esc goes back; announced as a list box | `cargo-deny` licence allowlist; `cargo-about` notices embedded in both binaries (`kizuna licenses`); infra licence register `deploy/licence-register.toml` | GPL, AGPL, LGPL, BUSL and SSPL fixture crates are rejected and MIT/BSL-1.0 controls pass (`cargo xtask licence-gate-selftest` in CI); stale notices or an unregistered image fail CI |

### Phase 1: Design system and full mock shell

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ✅ Done | 1.1 | Tokens, themes and Gallery | Gallery window (`just gallery`, Window → Gallery): colours, contrast, type, spacing, depth, motion (playable); follow-system / light / dark / high-contrast switch (keyboard-operable radio group). **Adaptive layout:** size classes compact / medium / wide (§5.1), 360 × 480 minimum; the splash and licences screens use the theme and reflow | `client/ui-kit`: tokens, themes following the OS, bundled Inter + JetBrains Mono (subset, OFL in the notices), motion tokens, size classes | Token snapshot test against `design-tokens.json`; contrast checker (69 checks, AA and 7:1) in CI; Gallery tests switch themes by keyboard and resize through all three size classes; CI rejects colour literals outside the kit |
| ✅ Done | 1.2 | **Keyboard and focus foundation** | Gallery "Keyboard" page: a keyboard-only walkthrough with live key caps and a type-ahead channel list; visible `glow-focus` on every focusable thing; theme switch and section index are one tab stop each; **⌘/ shortcut sheet** (modal in the window, also Help → Keyboard Shortcuts) | none | `client/ui-kit` `focus`: roving lists (arrows, Home/End, type-ahead), **F6 / Shift-F6 regions** with memory (skipping panes not on screen), focus return when overlays close, Tab trapped only in modals (Esc exits), focus recovered when a pane disappears. `shortcuts`: one registry, rebindable, conflict detection per key context, refuses unknown keys and plain characters; feeds key bindings, the sheet, menus and `aria-keyshortcuts`. Desktop app moved onto it. **Tests:** exact Tab order in wide and compact windows, both directions, wrapping (no trap); roving + type-ahead; F6 cycle and memory; modal trap and focus return; every Gallery action done by keyboard only; no conflicts on macOS, Windows, Linux |
| ✅ Done | 1.3 | **Accessibility tree** | Gallery: **accessibility inspector** pane (header button or ⌘⌥I; beside the content when wide, below it otherwise, an F6 pane): the live tree as a screen reader gets it (role, name, state, position in set, keys; focused node highlighted), problems found, the OS settings in effect, and text-size buttons | none | Every Gallery, splash and licences element a person can reach or read has a role and a name: headings, landmarks, lists whose items say what they show, `a11y::text` labels for prose, spoken forms of symbols and keys; `selected` / `toggled` / position in set on options and radios. `client/ui-kit` `a11y`: OS settings (reduce motion → end states; increase contrast → High contrast when following the system; reduce transparency recorded), **text size 90–130 %** (⌘+ / ⌘− / ⌘0, type in rems, rows grow with text), the tree as data with `problems()`. Desktop reads the OS settings with safe `objc2` calls and turns the tree on as VoiceOver does. **CI test** (macOS job, `just a11y`): real windows for splash, licences, Gallery wide and compact, ⌘/ sheet and inspector; fails on an unnamed control or landmark, a focusable element with no role, a tab stop missing from the tree, or any change from `tests/a11y/*.txt`. **Tests:** inspector by keyboard and as an F6 pane; text-size keys and limits; OS settings applied. **Still open:** the VoiceOver pass is per phase (at the end of phase 1); NVDA and Orca before release |
| ✅ Done | 1.4 | **Rich-text engine** | Gallery: single-line and multi-line inputs and a **Notion-style rich editor** (WYSIWYG: bold, italic, strike, inline code, links, spoilers; bullet and numbered lists nested 3 deep, quotes, code blocks; inline mention chips) | none | Built on proven crates, no home-grown document core (ADR 026): **Loro** (rich text with formatting marks, stable cursors, undo manager; every draft is a Loro document so drafts can later sync between devices), **html5ever** (formatted paste), **pulldown-cmark** (markdown paste and copy), **arboard** (HTML + plain clipboard on macOS, Windows, Linux), **unicode-segmentation** (graphemes, words). Typing markdown converts as you type and the markers disappear (`**b**`, `- `, `1. `, `> `, ```` ``` ````; ⌘Z right after undoes just the conversion); ⌘B / ⌘I / ⌘⇧X / ⌘E / ⌘⇧8 / ⌘⇧7 / ⌘⇧9. Paste: formatted text from browsers, Google Docs, Word, Notion, Slack keeps what the schema supports; markdown is converted; ⌘⇧V pastes plain text; copy writes HTML + plain text. IME composition (Chinese / Japanese / Korean), selection by mouse and keyboard (word, line, across blocks), undo / redo, grapheme-safe caret movement; exposed to screen readers as a text field with value and selection (synthetic text runs). **Test:** keyboard editing matrix; IME composition simulated; paste corpus (Google Docs, Word, Notion, Slack, GitHub HTML; markdown); a11y snapshot shows value; Loro round trip (export → import → same document) |
| ✅ Done | 1.5 | **Composer commands** | Gallery composer: **/ menu** (type to filter, ↑ ↓ Enter, Esc; turn into list / quote / code block, insert mention, and custom commands from a registry: app and integration commands plug in later), **selection toolbar** (B · I · S · code · link, roving focus), **⌘K link dialog** (edit or remove a link), **context menu** on right-click, Ctrl-click, touch-and-hold (touch screens) and the keyboard (Shift-F10 / Menu key): Cut · Copy · Paste · Paste as plain text · Select all, then Format ▸ and Turn into ▸ (one reusable `ContextMenu` for messages, channels and people later), **@ mention picker** (mock people), block handle to move a block by mouse or ⌥⇧↑ / ⌥⇧↓ | none | One command registry feeds the / menu, the toolbar, shortcuts and the ⌘/ sheet; menus are keyboard-only operable and announced (listbox with active option); **Test:** every command by keyboard; menu filtering; focus never leaves the editor while a menu is open |
| ✅ Done | 1.6 | **Overlay and focus layers** | Gallery: menu, context menu, popover, tooltip, dialog, sheet, toast | none | One overlay system: anchored positioning that flips at window edges, stacking order by elevation, Esc / click-outside dismissal, focus moved in and restored out, `aria-modal`-equivalent for dialogs, toasts announced politely (live region). **Test:** open/close every overlay by keyboard only; focus returns to the trigger |
| ✅ Done | 1.7 | Core components | Gallery page per component, every state (all keyboard-operable, all labelled) | none | Component tests: focus, keyboard, disabled, a11y snapshot, motion respects reduce-motion |
| ✅ Done | 1.8 | VirtualList | Gallery: 100k mock messages, anchored scroll, prepend without jump | none | Bench: no frame > 16 ms; prepend keeps the anchor; screen readers get position-in-set ("message 3,412 of 100,000") without materialising all rows; arrow-key navigation between messages |
| ✅ Done | 1.9 | App shell | Rail, sidebar, main and right panel; resizable (by keyboard too), collapsible, sizes persisted | none | Layout tests; sizes restored after restart; F6 region cycling works across the real shell |
| ✅ Done | 1.10 | Mock screens | Every screen in §6.3 navigable with mock data, all states, **keyboard-only** | none | Screen-inventory checklist 100 %; navigation tests; a11y snapshot per screen |
| ✅ Done | 1.11 | Backend trait and MockBackend | Dev menu: simulate offline / latency / errors / server restart | none | Views show the right banners and states under each simulation; status changes are announced to screen readers |
| ✅ Done | 1.12 | **Launch screen** | The main window's first frame: the mark's rings draw on (600 ms), tails fade in, then a glow breathes while the app gets ready; it fades up and out over the first screen, built behind it. Every launch plays the short intro and stays only as long as loading takes beyond it. After 0.6 s it says what it is doing (restoring the session, connecting, loading workspaces); after 5 s "Taking longer than usual" with Retry, Work offline and Details. Reduced motion: the mark stands still. Developer → Replay launch: normal, slow, stuck, offline (also `--launch=`) | none | Each step is real work (the mock connection is awaited); offline opens at once; the log records time to first frame and to ready. **Tests:** draw-on geometry (the rings interlock, mirrored, gaps where one passes under), intro timing, status after 0.6 s, slow after 5 s, Retry, Work offline, stuck never hands over, offline hands over, hand-over after the intro; a11y snapshot (progress indicator, live status, the slow panel). Live steps land with 2.3 (connection), 3.1 (session from the keychain), 3.6 (synced theme and layout) and 4.1 (workspace list) |

### Phase 2: Runtime and realtime foundation

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ✅ Done | 2.1 | Small runtime | `kizuna ops tree`: long-lived tasks with restart counters and queue depth; OpenObserve **Runtime** dashboard (`deploy/openobserve/dashboards/runtime.json`): task restarts, slow handlers, circuit-breaker state, queue depth over time | Tokio tasks with `catch_unwind` and restart, `JoinSet`, bounded channels, an in-process broadcast hub, graceful shutdown. kameo supervises only long-lived stateful tasks (restart limits). Postgres, NATS, OpenBao and SpiceDB get circuit breakers, not supervision. The watchdog records slow handlers as metrics and never restarts anything. Registry, partitioned supervisors, hibernation, router and leases wait for 15.5 (ADR 030). *Done 2026-12-04:* `platform/kernel` (kameo 0.22 under our own API, with the restart backoff kameo lacks: 5 ms doubling to 1 s, ±25 % jitter; 5 restarts in 5 s, then down and alerted); breakers on Postgres, NATS and OpenBao; every HTTP handler under `catch_unwind` and the watchdog; SIGTERM drains (`/readyz` 503 `draining`, then reverse start order); the dependency probes are the first supervised task; `/readyz` now depends on Postgres only (ADR 034, from 2.10). `kizuna ops tree` reads `/opsz` on a loopback-only admin listener (`[server] admin_listen`). The Runtime dashboard and the `kizuna-task-down` alert are code in `deploy/openobserve`, applied to dev by `kizuna doctor --apply-observability` (the alert emails the operators; in dev through Mailpit, checked by firing a copy of it) | A panicking task is restarted within 50 ms; a Postgres restart drops no sockets (the breaker opens and closes, nothing else restarts). *Met:* restart in < 50 ms (kernel test); `just chaos-pg-restart` stops Postgres for 6 s under a running node: one kept-alive socket answered all 150 requests, the breaker opened once and closed within 0.5 s, no task restarted |
| ✅ Done | 2.2 | Protocol with version handshake | Diagnostics: negotiated protocol version; a client below the server's minimum shows "Update to X" with a link to the release | `contracts/envelope` (the envelope; prost + protox, no `protoc`), golden files. `Hello` carries the client version; the server answers with the minimum supported version (ADR 035). v0, breaking changes allowed, until the first tester build. **Built 2026-12-04:** `/ws` answers `Hello` with `Welcome`, `Control.UpdateRequired` (below `[clients] min_version`) or `Control.Reconnect` (draining), then closes (sessions are 2.3); metric `kizuna.gateway.handshakes{outcome}`; the desktop says hello at start and shows "Update Kizuna" (screen `app.update`); Diagnostics' Protocol row; the Protocol workflow (`buf lint`/`format`, libFuzzer; 10 min clean on 2026-12-04) | Golden files; the fuzzer runs 10 min with no panic (Protocol workflow); a too-old client gets the update screen. `buf breaking` joins CI with the first tester build |
| ✅ Done | 2.3 | Gateway, sessions and rate limits | Connection pill: **Connected · 12 ms**; reconnecting banner; "Slow down" notice with a countdown when rate-limited | WebSocket listener, Hello/Welcome/Heartbeat, one session task per connection. Token-bucket rate limits per principal, per command class and per IP: `RATE_LIMITED` with `retry_after_ms`. **Built 2026-12-04:** anonymous sessions until 3.1 (rate limits per session, class and IP; per principal with sign-in); per-IP HTTP 429 and `max_sessions` before the upgrade; heartbeats both ways; `gateway.ping`; operators list and close sessions (`kizuna ops sessions` / `close-session`); gateway panels on the Runtime dashboard. The desktop connects for real when a server is configured (`KIZUNA_SERVER_URL` or a dev/prod build), with the mock answering commands the server lacks (`HybridBackend`); status bar "Slow down · N s"; Developer → Hit the rate limit. **Deployed 2026-12-04:** the server runs on dev at https://kizuna-dev.bitbound.app (image `ghcr.io/sshahriazz/kizuna-server`, built on arm64; compose kizuna-server on Dokploy) and the first dev desktop release connects to it | 10k local connections stable; killing a session task makes the client reconnect automatically; a client over its limit is throttled and the others are unaffected |
| ⬜ To do | 2.4 | Resume and one-round-trip resync | Pill shows "Resumed" or "Resynced" after a blip | Session replay buffer, resume tokens. **Resync in one round trip:** the client sends all its channel cursors, the server compares them with `channel_heads` and returns deltas only for channels that changed; off-screen channels load lazily. The heartbeat carries the head seqs of subscribed channels (ADR 035) | Toxiproxy 5 s cut → resume with 0 lost events; a redeploy makes each client resync in one request; a dropped *last* event is noticed from the next heartbeat |
| ⬜ To do | 2.5 | Event bus (`EventBus` port) | OpenObserve **Events** dashboard (`deploy/openobserve/dashboards/events.json`): consumer lag, DLQ size, lag alert; `kizuna ops events` live tail, `kizuna dlq ls` / `kizuna dlq replay` | `EventBus` port. First implementation: the Postgres outbox (one outbox, one relay, ADR 033), read by consumers with a cursor each; it lands with its first consumer. **The JetStream part lands before 12.2:** relay → JetStream streams, durable consumers. Core NATS fan-out and KV membership come with clustering (15.5) (ADR 032) | Kill the relay mid-batch → no lost or duplicated events. With JetStream: restart NATS → everything resumes |
| ⬜ To do | 2.8 | Caching | OpenObserve **Cache** dashboard (`deploy/openobserve/dashboards/cache.json`): hit ratio, evictions and memory per cache kind | `cache` crate: **L1 moka now, where a slice needs it**: cache-aside, versioned keys, short TTLs, stampede protection, fail-open to Postgres. **Valkey L2 and NATS `cache.inval.*` invalidation come at 15.5** (ADR 032) | Change a profile → the new name shows in < 100 ms (L1 invalidated in process); the multi-node checks move to 15.5 |
| ⬜ To do | 2.6 | Chaos tooling (once there is something to break: after Milestone A) | none (CLI and tests only): `tools/chaos` CLI kills a task, adds latency (Toxiproxy), restarts a dependency; results in the nightly CI report | `ops` context (dev/staging only, audited) | Nightly chaos suite green |
| ⬜ To do | 2.7 | Durable jobs (lands before 7.5 or 11.2, whichever comes first) | OpenObserve **Jobs** dashboard (`deploy/openobserve/dashboards/jobs.json`): queues, counts by state, failure alert; `kizuna jobs ls` / `kizuna jobs show` (a job's attempts and errors) and `kizuna jobs retry` / `cancel` / `discard` (our open replacement for "Oban Web") | `jobs` crate over Apalis + apalis-postgres: transactional enqueue, retries with backoff, cron, priorities, unique jobs, per-queue concurrency and rate limits, pruning; workers run as supervised long-lived tasks | Enqueue in a rolled-back transaction → no job. Kill the node mid-job → the job is retried (after the restart, or on another node once clustered). A cron "heartbeat" job is visible ticking in `kizuna jobs ls` and the Jobs dashboard |
| ⬜ To do | 2.9 | Authorization foundation: SpiceDB schema, authz outbox, decision cache | `kizuna authz check <principal> <permission> <resource>` explains a decision (cached or from SpiceDB); `kizuna authz reconcile` / `rebuild`; OpenObserve **Authz** dashboard (`deploy/openobserve/dashboards/authz.json`): outbox lag, decision-cache hit ratio, SpiceDB latency, drift found by reconcile | Permission model in `contracts/authz/schema.zed` (`@everyone` → roles → member, deny before allow). Postgres is the authority: memberships, roles, overwrites, bans and timeouts write `access.authz_outbox` in the same transaction; one relay applies it in order (`TOUCH` / `DELETE`) and stores the ZedToken on the workspace or channel. Decision cache per (principal, channel), invalidated by Watch and local denies; revocations apply locally at commit; uncached checks fail closed while SpiceDB is unreachable. `Authorizer` and `RelationshipSink` ports with an in-memory implementation; client generated from `authzed/api` with tonic. Reconcile runs nightly once 2.7 lands (ADR 028) | Schema validated against `spicedb serve-testing` in CI; kill the relay mid-batch → SpiceDB converges with nothing lost or doubled; a revoke is denied before SpiceDB has it; SpiceDB stopped → cached decisions serve, uncached are denied; reconcile repairs a deleted relationship |
| ✅ Done | 2.10 | Infrastructure rebuild: ZITADEL, SpiceDB, shared dev Postgres, NATS lock-down | Splash dependency checklist and `kizuna doctor` gain ZITADEL and SpiceDB | The one Dokploy server (12 GB / 2 vCPU, no resize needed) runs everything. **ZITADEL** (API and Login V2) at `idm-dev.bitbound.app` (`idm.bitbound.app` fixed for prod), its data in its own database in `kizuna-db`, open sign-up, phone-home off; an OAuth2 public client for the desktop app (PKCE, loopback redirect) and kizuna's service user. **SpiceDB** with its own small Postgres (`track_commit_timestamp = on`, `GOMEMLIMIT` pinned). **Postgres** `kizuna-db` (shared in dev at `db-dev.bitbound.app:443`, TLS through Traefik; roles `kizuna_migrator` and `kizuna_app`). **Dev public, prod internal** (ADR 032 as amended): every dev service has a `-dev` hostname behind its own credentials; in prod only ZITADEL has one and operators use `just tunnel`. **NATS** one user per role with subject permissions, monitoring port closed; **Valkey** internal everywhere. `/readyz` depends on Postgres only (ADRs 016, 027, 028, 032, 034). *Done 2026-12-04:* all six compose services rebuilt on the one Dokploy server, DNS, Let's Encrypt everywhere, OpenBao, ZITADEL with open sign-up (ADR 027), `verify.sh` all green; `/readyz` on Postgres only landed with 2.1. *Done 2026-12-05:* Mailpit catches dev mail; `zitadel-configure.sh` makes, as code, the project "Kizuna" (role `kizuna_admin`), the desktop's public client (PKCE, loopback redirect on any port, refresh tokens) and the read-only service user `kizuna-server` (its key in OpenBao only); `[zitadel]` and `[spicedb]` config; the ZITADEL probe (issuer and PKCE) and the SpiceDB probe (reads the schema with the preshared key) in `kizuna doctor`, `/readyz` and the splash checklist; SpiceDB's pools trimmed to 6 connections (its Postgres capped at 128 MB); `verify.sh` checks each NATS user is refused what it doesn't own. Deployed to dev the same day: `/readyz` on kizuna-dev shows all nine checks ok. The prod exposure check (`verify.sh` in tunnel mode) runs with the first prod deploy | `kizuna doctor` green for ZITADEL and SpiceDB; in prod no service but ZITADEL can be reached from the internet, and a role's user is refused a subject it doesn't own; stopping NATS, OpenBao or the Dokploy server leaves `/readyz` green |
| ⬜ To do | 2.11 | Backups off-site + restore drill | OpenObserve **Backups** dashboard (`deploy/openobserve/dashboards/backups.json`): last backup, WAL archive and off-site copy age, `pg_stat_archiver` failures, with alerts; `kizuna doctor` shows the backup age | pgBackRest: 35 days of PITR, no monthly full backups, `expire` run on the backup side. **Mandatory off-site copy** at a second provider (to be chosen). OpenBao seal key, root token and recovery keys kept offline. "Dokploy server lost" added to the recovery runbook (ADR 034) | **Restore drill:** restore Postgres from the off-site copy alone to a point in time, rebuild SpiceDB from it, and read back encrypted messages; time and result recorded. Repeated quarterly |

### Phase 3: Identity (ZITADEL)

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 3.1 | Sign in with ZITADEL | Sign-in screen: "Sign in" opens the identity server in the system browser; waiting, cancelled and failed states; back in the app when done | OAuth2 authorization code with PKCE and a loopback redirect (RFC 8252); no client secret. `TokenVerifier` port (fake implementation for tests and `--dev`). First login creates the principal and its `identity.external_identities (issuer, subject)` row in one transaction (`ON CONFLICT`). kizuna issues its own opaque session (`SHA-256` stored); token in the OS keychain (ADR 027) | Sign in against dev ZITADEL; two devices signing in at once create one principal; the session survives an app restart |
| ⬜ To do | 3.2 | Create an account | Sign-in screen: "Create an account" opens the identity server's sign-up in the system browser (same waiting, cancelled and failed states); the join screen offers it to someone without an account | The same PKCE flow with `prompt=create`; ZITADEL's open sign-up (email, then a passkey or password); email verification (dev mail goes to Mailpit; the prod SMTP relay is chosen later); sign-up rate limits and lockout policy configured as code in `deploy/` | Against dev ZITADEL: a new person creates an account from the app and lands back signed in, as one new principal; the verification email arrives in Mailpit |
| ⬜ To do | 3.3 | Sessions and devices | Settings → Sessions: list, revoke | `session.revoke` → push `SessionRevoked` → socket closed. kizuna re-checks each user against ZITADEL every 10 min | Revoked device is disconnected in < 1 s and its local cache is wiped; a user deactivated in ZITADEL is signed out within 10 min |
| ⬜ To do | 3.4 | Profile | Profile editor and popover: display name, pronouns, title, time zone, picture colour; the username is shown but fixed | `profile.update` (`title` and `picture_colour` in `identity.profiles`); the username never changes once chosen, the display name changes freely | Change on A shows on B in real time; a username change is refused |
| ⬜ To do | 3.5 | Audit foundation | Settings → Security activity (own events: sign-ins, failed sign-ins, passkey and password changes, new devices, revoked sessions) | Audit writer, hash chain, `tools/audit-verify`. What happens at ZITADEL (sign-ins, failed sign-ins, passkey and password changes) is read from **ZITADEL's event API** by kizuna's service user, behind the identity context's port, and written into the audit log with `source = 'idp'` (owner decision 2026-12-04) | Tampering with a row → verifier fails; a failed sign-in at dev ZITADEL shows in Security activity |
| ⬜ To do | 3.6 | Preferences sync | Settings → Appearance (theme, density, text size), Accessibility, Keybindings; pane sizes, collapsed sidebar and collapsed categories kept between runs | `identity.user_preferences` (one appearance row, one layout row per person): `prefs.update` and `layout.update` as partial patches, field-level last writer wins, pushed on `user:{me}` to the person's other sessions (owner decision 2026-12-04: these follow the person) | A theme change, a resized sidebar or a collapsed category on A shows on B; the app opens with them after a restart, offline too |
| ⬜ To do | 3.7 | Session places | Settings → Sessions and Security activity show a coarse place (city, country) | An open-licence IP-location database (e.g. DB-IP Lite, CC BY 4.0, attribution in About; to be chosen), refreshed monthly; looked up at sign-in and when a session's IP changes; the IP itself is not stored on the session | A session from a known test address shows its city; a private or unknown address shows "Unknown place" |

### Phase 4: Workspaces and membership

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 4.1 | Create workspace | Create flow (name, icon placeholder, kind), rail icon; "Only admins can create workspaces on this server" for everyone else | `workspace.create`, `WorkspaceActor`, default roles and channel; owner and default-role relationships through the authz outbox. Who may create workspaces is a **server setting** (`[directory] workspace_creation`: `admins`, the default, or `everyone`; server admins hold the `kizuna_admin` role in ZITADEL; owner decision 2026-12-04) | Workspace appears on all of the user's devices; with the default setting a non-admin is refused |
| ⬜ To do | 4.2 | Invites and join | Invite modal (copy link, expiry, max uses), join screen; someone without an account creates one first (3.2); Workspace settings → Invites: list (uses, expiry), revoke | `invite.create`, `invite.accept`, `invite.revoke`; joining writes a system message ("joined #general"). **The entry point to a workspace:** accepting needs a signed-in person (sign in, or create an account, 3.2); the membership is written with its authz outbox rows | Expired or exhausted invites are rejected; a person with no account goes from the invite link to the workspace in one flow |
| ⬜ To do | 4.3 | Member list | Right-panel member list, lazy loaded | Member projection, paged queries | 10k members scroll smoothly |
| ⬜ To do | 4.4 | Switcher | Rail drag-reorder, unread dot placeholder | Per-user rail order (`directory.members.rail_position`, the one owner; the mock's local file goes) | Order syncs across devices |
| ⬜ To do | 4.5 | Leave / kick | Leave confirmation; kick from the member menu (owner) | `member.leave`, `member.kick` | Kicked user's session drops the workspace live |
| ⬜ To do | 4.6 | Workspace overview | Workspace settings → Overview: Members, Channels and Messages this week cards; rename, description, icon colour, default channel | `workspace.update` (settings); daily message counts per workspace (`messaging.workspace_activity_daily`, counted from the outbox in batches, never in the send path) | A rename shows on every member's rail and sidebar live; Messages this week matches the messages posted in the last 7 days |
| ⬜ To do | 4.7 | Invite by username | Invite modal: search people on the server, pick several, Send invites; the invitee finds the invite in their Inbox and joins in one click | `people.search` (username prefix and display name; rate limited; profiles only, no email or memberships), `invite.members` (personal invites, `invitee_id`), each invitee notified through the Inbox (13.1) | An invitee found by username joins from their Inbox; a personal invite can't be used by anyone else |

### Phase 5: Channels

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 5.1 | Text channels and categories | Sidebar sections, create modal | `channel.create`, `category.create` | Created channel appears for all members live |
| ⬜ To do | 5.2 | Browse and private channels | Channel browser, private lock icon, add members | Private membership, visibility filtering | A non-member cannot see a private channel (test) |
| ⬜ To do | 5.3 | Channel settings | Rename, topic, archive, drag reorder | `channel.update`, `channel.archive`, positions | Concurrent reorders converge |
| ⬜ To do | 5.4 | Channel details panel | Right panel: about, members, created by | Query endpoint | Matches the server state |

### Phase 6: Messaging core

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 6.1 | Send and receive | Composer plus live list | `message.send`. **Postgres sequences the channel** in the send transaction (`UPDATE channel_heads … RETURNING last_seq`, ADR 031); in-process fan-out. **Envelope encryption from the first stored message:** per-(workspace, author) DEKs stored wrapped in Postgres, KEK in OpenBao Transit (ADR 034). `loadgen` with a CI budget gate | Two clients: p99 < 100 ms locally; ordering identical on both; bodies are ciphertext in the database. `loadgen` gate in CI on a `--cpus=1 --memory=2g` container: 5k connections first, 10k the target |
| ⬜ To do | 6.2 | History | Infinite scroll up, day dividers, "New messages" divider, jump to latest | `history.fetch` (before/after/around), paged on `(channel_id, seq)`; a page's keys load in one query and unwrap in one Transit batch call | 100k-message channel: scroll bench green |
| ⬜ To do | 6.3 | Reliability | Sending / failed states, Retry, Delete draft | **Idempotency-first insert:** the idempotency row first (`ON CONFLICT DO NOTHING RETURNING`), the message only for a new key, a repeated key returns the stored result; ack after commit | Kill the server between commit and ack, then retry → exactly one message, no loss |
| ⬜ To do | 6.4 | **Composer in the channel** | The 1.4 / 1.5 editor as the channel composer: Enter sends and Shift-Enter adds a line (Enter continues lists; in a code block Enter adds a line and ⌘Enter sends); per-channel drafts **synced across your devices** (a draft typed on the laptop continues on the desktop, edits merge); messages render the same formatting, with author grouping | Markdown AST v1: server-side parse and validation (node allowlist, nesting ≤ 3, length limits); never HTML. Draft sync: each draft's Loro updates stored per user and channel and relayed to the user's other sessions | Malicious markdown/XSS corpus renders inert; round-trip property test (editor → AST → editor); two sessions edit the same draft offline, reconnect, and converge; keyboard-only and screen-reader walkthrough of every format |
| ⬜ To do | 6.5 | **Composer, expanded** | **Aa** / ⌘⇧E expands the composer to the full pane for long messages (Enter = newline, ⌘Enter = send), with the formatting toolbar always shown (roving focus); remembered per user | Same AST, no new server surface | Expanding and collapsing never changes content (property test); toolbar fully operable by keyboard with announced state |
| ⬜ To do | 6.6 | **Code blocks** | Syntax highlighting in composer and messages (`syntect`, about 200 languages, token-mapped colours), language picker, Copy button (hover + keyboard, "Copied" announced), *Copy code* / *Copy as markdown* actions, collapse after 15 lines, *Paste as code block* | Code-block size limit | Highlight runs off the UI thread (no frame > 16 ms with a 1,000-line block); copied text is byte-identical to the source; AA contrast for highlight colours in all three themes |
| ⬜ To do | 6.7 | Offline | Offline banner, queued messages, cached history | LocalStore (SQLCipher), offline outbox, resync | Airplane mode → queue → reconnect → delivered once |

### Phase 7: Message interactions

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 7.1 | Edit and delete | ↑ to edit, "(edited)" plus history popover, delete tombstone | `message.edit`, `message.delete`, edit history | Edits keep the order; history retained according to policy |
| ⬜ To do | 7.2 | Reply | Quote-reply chip, jump to original | `reply_to_id` | Reply to a deleted message shows a tombstone |
| ⬜ To do | 7.3 | Reactions | Emoji picker, reaction bar, who-reacted tooltip | `reaction.add` / `reaction.remove`, summary aggregation | 100 concurrent reactors → correct counts |
| ⬜ To do | 7.4 | Mentions | @autocomplete (users, roles, @here, @channel), highlight | Mention parsing and permission (`MENTION_EVERYONE`) | Mentions feed mention counts (Phase 8) |
| ⬜ To do | 7.5 | Pins, saved, reminders, scheduled | Pins panel, Saved view with "Save for later" in the message menu, "remind me", schedule send | `pin.*`, `saved.*`, scheduler actor; pinning writes a system message ("pinned a message") | Scheduled message is sent at its time after a server restart |

### Phase 8: Presence and awareness

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 8.1 | Presence | Dots everywhere, presence picker, auto-idle | Sharded `PresenceShard` actors, multi-device merge | Last device closes → offline within 30 s |
| ⬜ To do | 8.2 | Typing | "Alex and 2 others are typing…" | Ephemeral, throttled, never persisted | Throttled to ≤ 1 event / 3 s per user per channel |
| ⬜ To do | 8.3 | Read state and unread | Bold channels, mention badges, rail dots, "mark all read" | `UserActor` coalesces read markers, workspace activity stream. **Unread = new messages:** `channel_heads.last_message_seq > read_states.last_read_seq` (not edits or reactions); no read state = read up to the join; mention counts increment only `WHERE last_read_seq < $message_seq`; `@everyone` / `@role` mentions computed on read (ADR 036) | Read on A clears the badge on B in < 1 s; a reaction or edit on an old message doesn't make the channel unread; a new member sees no old unread; `@everyone` writes no row per member |
| ⬜ To do | 8.4 | Custom status | Emoji and text with expiry | Expiry timer | Status clears at its expiry |

### Phase 9: Threads and DMs

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 9.1 | DMs | DM list, new DM picker | `dm.open` (dedupes the pair) | Opening twice returns the same channel |
| ⬜ To do | 9.2 | Group DMs | Multi-picker, rename, add/leave | `group_dm` channels (≤ 10 members) | A leaver loses access immediately |
| ⬜ To do | 9.3 | Threads | Thread panel, reply count, participants, "also send to channel" | Thread = child channel with its own `seq` | Thread replies do not bump parent unread unless also sent to the channel |
| ⬜ To do | 9.4 | Threads inbox | All followed threads with unread | Thread follow state | Following and unfollowing work |
| ⬜ To do | 9.5 | Forum channels | Post grid, tags, sort | `forum` kind, each post a thread | Tag filter works |

### Phase 10: Roles, permissions, moderation

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 10.1 | Roles | Role editor, colour, hierarchy drag, permission matrix | `role.*`; role relationships written to SpiceDB through the authz outbox. The role-position rule stays in application code | Hierarchy rule: you cannot edit a role at or above your own |
| ⬜ To do | 10.2 | Overwrites | Channel permissions tab | `overwrite.set`, **evaluated by SpiceDB** (schema from 2.9) | Property test against the SpiceDB schema (`spicedb serve-testing`): decisions match the spec (Database doc §5.3) |
| ⬜ To do | 10.3 | Enforcement everywhere | Controls hidden or disabled with a tooltip explaining why | `Authorizer` port (SpiceDB, decision cache) in every handler | Permission fuzz: no forbidden command ever succeeds |
| ⬜ To do | 10.4 | Moderation (comes forward before community testers) | Kick, ban, timeout, slow mode, delete others' messages, announcement channels, reports to moderators; Workspace settings → Members (search, role chips, time out / kick / ban / unban); automod: block links from new members, word filter (held messages reviewed by moderators) | `member.ban` / `member.timeout`, slow-mode enforcement. Bans are permanent until lifted; a timeout is the temporary sanction (owner decision 2026-12-04) | Banned user is disconnected and cannot rejoin by invite |
| ⬜ To do | 10.5 | Audit viewer | Workspace audit log with filters and export | `audit.query` | Hash chain shown as verified in the UI |

### Phase 11: Files and media

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 11.1 | Upload | Into the composer: **+** button, drag-drop onto composer or pane, paste files/images; chips with thumbnail, progress, cancel, remove; message sends when uploads finish | Presigned multipart upload to a quarantine bucket. Built-in checks run: magic-byte sniffing, a type allowlist, executables blocked, size limits. A `Scanner` port allows a malware scanner to be plugged in later. ClamAV needs about 1 GB+ of RAM, so it is **off at the 2 GB design point** | A disguised executable is rejected; with a scanner plugged in, the EICAR test file is quarantined and never served |
| ⬜ To do | 11.2 | Previews | Image and video thumbnails, lightbox | Sandboxed thumbnailer worker | Malformed image → worker crash is isolated and the user sees "preview unavailable" |
| ⬜ To do | 11.3 | Unfurls | Link cards | Isolated unfurl fetcher (SSRF guard) | Link to 169.254.169.254 is refused |
| ⬜ To do | 11.4 | File browser | Channel files tab | Attachment queries | Permission-filtered |
| ⬜ To do | 11.5 | Avatars and icons | Upload avatar and workspace icon | Same pipeline, image-only policy | Size and dimension limits enforced |

### Phase 12: Search

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 12.1 | Quick switcher | ⌘K over channels, people, recent | Client-side index plus server fallback | Under 50 ms to first result |
| ⬜ To do | 12.2 | Message search | Search overlay with `from:` `in:` `has:` `before:` `after:`, highlighted snippets, typo tolerance | **OpenSearch** indexer consuming JetStream events; analyzers per language; permission filter at query time from SpiceDB `LookupResources`, cached per user (Database doc §5.8) | Results never include channels the user cannot view (property test) |
| ⬜ To do | 12.3 | Jump to context | Click a result → message centred and highlighted | `history.fetch(around)` | Works for messages that are years old |

### Phase 13: Notifications

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 13.1 | Inbox | Mentions, replies, reactions to me | Notify actor, inbox table | Survives restart; dedupes |
| ⬜ To do | 13.2 | OS notifications | Native notifications, click → deep link | Push via the `user:` subscription | Respects focus (no notification if the channel is open and focused) |
| ⬜ To do | 13.3 | Preferences | Per workspace/channel: all / mentions / none, mute, DND schedule | Prefs evaluation at fan-out | Matrix tests over all preference combinations |
| ⬜ To do | 13.4 | Email digest | Settings → Notifications: email digest never / daily / weekly | A durable digest job per person (2.7) summarises unread mentions and DMs; sent over SMTP (Mailpit in dev; the prod relay is chosen later), with an unsubscribe link | A daily digest with the unread mentions arrives in Mailpit; "never" sends nothing |

### Phase 14: Compliance features

14.1–14.2 stay in place. **14.3–14.7 come after the production identity policy (Phase 16).**

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 14.1 | My data export | Privacy → "Export my data" with progress, download link | DSR export job → encrypted ZIP in object storage, expiring link | Export contains every table in the Database doc §12 DSR map |
| ⬜ To do | 14.2 | Account erasure | Delete account (grace period, confirmation) | Crypto-shred, tombstone "Deleted user", search purge, erasure ledger | After erasure, content is unreadable even from a DB snapshot (test with a pre-erasure snapshot) |
| ⬜ To do | 14.3 | Retention (after Phase 16) | Workspace/channel retention editor with impact preview | Retention actor, partition drops and targeted deletes | Messages older than the policy are gone; evidence row written |
| ⬜ To do | 14.4 | Legal hold (after Phase 16) | Create hold (custodians/channels), release | Hold check blocks retention and erasure for held data | Held data survives the retention run |
| ⬜ To do | 14.5 | eDiscovery (after Phase 16) | Admin export by date range, users, channels | Export job with an audit record | Export is verifiable (manifest with hashes) |
| ⬜ To do | 14.6 | Security dashboard (after Phase 16) | Failed logins, privilege changes, active sessions, mass-export alerts | Detection rules over the audit stream | Synthetic brute force triggers an alert |
| ⬜ To do | 14.7 | Consents and policies (after Phase 16) | ToS/privacy acceptance, consent toggles | Consent records with versions | Consent history exportable |

### Phase 15: Scale and resilience hardening

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 15.1 | Small-box proof | OpenObserve **Capacity** dashboard (`deploy/openobserve/dashboards/capacity.json`): live connections, msgs/s, CPU, RSS, memory budget | `tools/loadgen` against the **1 vCPU / 2 GB** box, with the measured workload model | Published report meets every §1.4 target |
| ⬜ To do | 15.2 | Graceful restart | Restart or redeploy from Dokploy; clients show nothing, or a short "Reconnecting" | `Control.Reconnect{jittered}` before shutdown; fast boot (< 2 s to ready) | Redeploy under load: 0 lost messages, 0 errors visible to users |
| ⬜ To do | 15.3 | Game days | `tools/chaos` scenarios (staging), watched on the OpenObserve dashboards | Kill the process, restart Postgres, fill the disk, exhaust memory, partition two cluster nodes | Runbooks written; recovery measured |
| ⬜ To do | 15.4 | SLOs and alerts | OpenObserve **SLO** dashboard (`deploy/openobserve/dashboards/slo.json`): burn-rate panels | Built-in SLO evaluator plus an alert webhook (to email/Slack/ntfy) | Burn-rate alert fires in a drill |
| ⬜ To do | 15.5 | Cluster (same binary) | `kizuna ops nodes` / `kizuna ops placement`: nodes and placement; OpenObserve **Cluster** dashboard (`deploy/openobserve/dashboards/cluster.json`) | `kizuna serve` × N: membership in NATS KV, fan-out on core NATS subjects. Absorbs the deferred runtime parts (registry, location-transparent router, leases, partitioned supervisors, hibernation; ADR 030) and the **Valkey L2** cache with NATS invalidation (2.8). Postgres keeps sequencing every channel, so any node can take any send (ADR 031) | `just cluster 3` locally; kill one of 3 nodes → clients resumed < 5 s; change a profile → every node shows the new name in < 100 ms; stop Valkey → app keeps working (L1 + Postgres) |

### Phase 16: Production identity policy (unlocks real data, with 2.11)

Sign-up, sign-in, passkeys, password and TOTP exist from Phase 3 (ZITADEL). This phase sets the policy. **Phase done when** an external pen test is passed. Later, not yet sliced: SCIM provisioning, device trust.

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 16.1 | MFA enforcement | Sign-in requires a passkey or password + TOTP; people without one are sent to ZITADEL to add it | ZITADEL's login policy requires MFA; policy kept as code in `deploy/` | A password-only account can't sign in. With 2.11 done, real data may enter (software design §8) |
| ⬜ To do | 16.2 | Corporate SSO through ZITADEL | Admin settings for a company's OIDC or SAML provider; "Sign in with <company>" on the identity server's login page | ZITADEL delegates login to the company's identity provider; identities still map through `external_identities` to one principal | A user of a test upstream OIDC provider signs in through ZITADEL and gets the same principal on every login |
| ⬜ To do | 16.3 | Session policies | Workspace settings: idle and absolute session timeouts | Timeouts enforced on kizuna sessions per workspace | A session past its idle or absolute timeout is signed out on every device |

### Phase 17: Voice and video (optional)

Voice channels and huddles over WebRTC with a Rust SFU (`str0m`). Supervision: one `CallActor` per call, so a crashed call never affects text chat. **UI:** voice channel occupancy, call bar, mute/deafen, screen share picker.

### Phase 18: Integrations

| Status | ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|---|
| ⬜ To do | 18.1 | Webhooks | Workspace settings → Integrations: add a webhook (name, channel; its secret URL shown once), enable switch, Remove | Incoming webhooks: a post to the secret URL lands in its channel as the webhook (`integration.webhooks`, secret hashed) | A post to the URL appears in the channel; a disabled or removed webhook posts nothing |
| ⬜ To do | 18.2 | Bots | Integrations: "Add a bot" (name, scopes; its token shown once), enable switch, Remove; bot badge on its messages | Bot principals (`kind = 'bot'`) with scoped tokens (`integration.api_tokens`, hashed); a bot cannot sign in through ZITADEL | A bot posts with its token only within its scopes; removing it revokes the token at once |

Later, not yet sliced: outgoing webhooks (signed HMAC), slash commands and the slash-command palette, public API tokens.

### Phase 19: AI agents (see the software design, §10)

| Status | ID | Slice | UI | Test / Done when |
|---|---|---|---|---|
| ⬜ To do | 19.1 | Agent principals | "Connect an agent" and the agent profile with an AGENT badge | Agent cannot sign in through ZITADEL; it acts only through a grant |
| ⬜ To do | 19.2 | Delegated grants (SpiceDB intersection of the user's permissions and the grant's scopes, expiring relationships; no Cedar, ADR 029) | Consent screen: scopes, workspaces, expiry; active grants list; revoke | Revoke stops the agent in < 1 s; an agent is never allowed what its user isn't (property test against the schema) |
| ⬜ To do | 19.3 | MCP server | Agents settings show the MCP endpoint and tool list | Every Command in the catalogue is reachable as an MCP tool, generated from proto |
| ⬜ To do | 19.4 | Approvals | Pending approvals tray (for example "Agent wants to delete 40 messages") | Sensitive scopes block until a human approves |
| ⬜ To do | 19.5 | Activity and kill switch | Agent activity feed; global kill switch per user and per workspace | Every action shows `agent X on behalf of user Y` in audit |
| ⬜ To do | 19.6 | Agents in conversation | Agent replies in DMs and threads, streaming tokens | Streaming edits throttled; rate limits honoured |

---
