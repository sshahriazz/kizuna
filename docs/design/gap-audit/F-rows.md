# Audit of the open F-rows (docs/CLIENT-WORK.md, "Follow-ups found while building")

Repo: /Users/macbookpro/Desktop/projects/projects, main at 8307e535. Read-only audit, 2026-12-18.

There are **39 open F-rows** (all ⬜; none are 🚧). Rows without their own numbers are split here, in reading order, into items numbered (1), (2) and so on, marked "implicit".
Area: **A** is messages, composer, threads, DMs, reactions and attachments. **B** is settings, admin, workspaces, onboarding and Discover. **C** is the shell, right panel, channels, search, forum, inbox and people. **X** is everything else.
All "Words not in docs/04 yet" items are tagged **X (docs)**. They share one fix: a docs/04 copy pass that the owner signs off.

**The row text is out of date in several places. The code shows these items are done, but the rows don't mark them closed:**
- F-C1 (1), (2), (4), (5) and (6). The only file left over size is `client/core/src/mock.rs`, at 1,030 lines.
- F-C2: arboard, gpui_platform, kizuna-session, log, winresource, objc2 and objc2-app-kit are all used now. Only `objc2-foundation` is unused.
- F-S3 (4): `Outgoing.body` is a `Body`, at `client/store/src/message_store/outbox.rs:51`.
- F-S18 (3): `directory.transfer_ownership` (`workspaces.proto:209`, core `command/directory.rs:24`) and the workspace icon colour (`workspaces.proto:167`) already have contracts. They are client-only work, not server work.
- F-T2 (4): `aria-haspopup` can be set now. The kit already calls `parent_node().set_has_popup(...)` through `a11y_children` (`ui-kit/src/text_editor/menus/toolbar.rs:114`, `menus/popup.rs:397`). The comment at `press/mod.rs:85` is out of date.
- F-S19 (1): the first-run Discover card is still "coming soon" (`client/view/src/onboarding/first_run.rs:8`). But Discover went live in S18 (the rail tile and `apps/kizuna/src/workspaces/discover.rs`), so the card can probably be turned on.

---

## Table 1: every open item

| Row | # | Item (short) | Area | Still open? (evidence) |
|---|---|---|---|---|
| F-D6 | 1 | Text emoji use OS art; move to bundled Noto COLRv1 | X | Yes: GPUI pinned `gpui-pre =0.3.16` (Cargo.toml:88), no bump since |
| F-C1 | 3 (impl.) | `client/core/src/mock.rs` oversized | X | Yes: 1,030 lines. Items 1,2,4,5,6 done in code (live_backend.rs 434; backend/ dir; message_store/ dir; session lib.rs 437 + tests/ dir; hybrid gone) |
| F-C2 | 1 | Drop unused `[workspace.dependencies]` | X | Partly: only `objc2-foundation` (Cargo.toml:154) has no member using it; the rest are used now |
| F-K5 | 1 | Windows/Linux: read reduce motion + increase contrast from OS | X | Yes: `client/ui-kit/src/a11y/os.rs:59-65` gives defaults off macOS |
| F-K16 | 1 | Reaction chip "who reacted" tooltip | A | Yes: no `FetchReactors` use in features/ or client/view |
| F-C21 | 1 (impl.) | Conversation mutations unkeyed, never retried | X | Yes: `client/engine/src/kinds/mod.rs:93-104` → `NotRetried` |
| F-C21 | 2 (impl.) | Messaging mutations (pin, react, save, delete, review…) unkeyed | X | Yes: kinds/mod.rs:123-136 |
| F-C21 | 3 (impl.) | Read-state mutations unkeyed | X | Yes: header comment kinds/mod.rs:9-12; gateway keys only 7 commands (`apps/kizuna/src/gateway/session.rs:39-43`) |
| F-C21 | 4 (impl.) | Media begins/cancel unkeyed (upload fails until Retry) | X | Yes: same table |
| F-C21 | 5 (impl.) | Access's 18 unkeyed (create_role duplicates) | X | Yes: `kinds/access.rs` table |
| F-C21 | 6 (impl.) | Compliance's 3 unkeyed | X | Yes: same table |
| F-K22 | 1 | Animated GIF/WebP play in messages | A | Yes: `client/ui-kit/src/media/decode.rs:5` "give their first frame" |
| F-K22 | 2 | Picture cache counts frames app-wide (multi-window eviction) | X | Yes: by design, unchanged |
| F-K21 | 1 | Data table horizontal scrollbar (kit, admin tables) | B | Yes: no horizontal bar in `ui-kit/src/scroll` or `table/` |
| F-C32 | 1 (impl.) | Base mock≠server list (strangers, rate limits, revoke, members, Discover…) | X | Yes: `Gap::StrangersShow` still in `client/conformance/src/world.rs:60` |
| F-C32 | 2 (impl.) | From C22: no scheduled/reminder sends, nobody types, search ignores filters | X | Yes: no change to mock_backend messaging since |
| F-C32 | 3 (impl.) | From C23: DND schedule/time zones not modelled | X | Yes |
| F-C32 | 4 (impl.) | From C24: media rate limits, JPEG/WebP size, concurrency | X | Yes |
| F-C32 | 5 (impl.) | From C20: sending ignores access/mutes/timeouts; no events to others; no audit | X | Yes |
| F-C32 | 6 (impl.) | From C25: log records 2 actions, exports/erasure never progress | X | Yes |
| F-C31 | 2 (impl.) | Scheduled/held/revision text plain `Option<String>`, not `Body` | A | Yes: `backend/messaging/keeping.rs:114`, `moderation.rs:32`, `changes.rs:36` |
| F-C31 | 4 (impl.) | Link split across two marked runs not linked | A | Yes (row; builder still finds links per run) |
| F-C11 | 1 (impl.) | Resync doesn't refetch known profiles left out on overflow | X | Yes: `client/engine/src/events.rs:268` only `people.forget_unknown()` |
| F-C11 | 2 (impl.) | Resync can send some page/subscribe fetches twice | X | Yes (no dedupe added in `catch_up`, events.rs:237-280) |
| F-C11 | 3 (impl.) | `HANDOVER_LIMIT` 3,072 → ~190 MB worst case | X | Yes: `client/host-native/src/live_backend.rs:82` |
| F-O2 | 1 (impl.) | Push-based network watcher (needs unsafe or a dep) | X | Yes: probe every 5 s, `client/host-native/src/network.rs:29` |
| F-O2 | 2 (impl.) | Probe misses same-source-address change | X | Yes: network.rs:21-23 |
| F-O2 | 3 (impl.) | Windows/Linux untried | X | Yes |
| F-O2 | 4 (impl.) | Check no macOS Local Network prompt on a real build | X | Yes: still unchecked (network.rs:68 UDP connect) |
| F-C20 | 1 | Capability/channel-permission names kept twice | X | Yes: `client/core/src/backend/access/permissions.rs:13,32`; `contracts/authz` still depends on tonic |
| F-O1 | 1 (impl.) | Status bar has no "Resumed"/"Resynced" | C | Yes: no such words in client/view/src/shell or the app's shell |
| F-O1 | 2 (impl.) | Conformance can't force a resync (server test hook for REPLAY_AGE) | X | Yes: `apps/kizuna/src/gateway/replay.rs:30` constant |
| F-O1 | 3 (impl.) | Conformance can't cut a socket abruptly | X | Yes: no abort hook in client/conformance |
| F-O1 | 4 (impl.) | Replay limits belong in envelope contract | X | Yes: copied in `client/core/src/mock_backend/sessions.rs:26,30` and `gateway/replay.rs:27,30`; not in envelope.proto |
| F-O1 | 5 (impl.) | `GAP_GRACE` 2 s is a guess, tune with real traffic | X | Yes: `client/engine/src/resume.rs:55` |
| F-O1 | 6 (impl.) | Held alerts released before resync's read states → stale alert | X | Yes: `resume.rs:240-256` checks the read states it has at release |
| F-T2 | 1 (impl.) | Pane preview exposes nothing inside its group | X | Yes: `client/ui-gallery/tests/a11y/pane.txt` is just `Group "Pane"` |
| F-T2 | 2 (impl.) | Splitter value/position missing from tree | X | Yes: set at `ui-kit/src/shell/splitter.rs:216-219`, but baseline `apps/kizuna-desktop/tests/a11y/shell-wide.txt:21` shows no value |
| F-T2 | 3 (impl.) | Empty field has empty `TextRun ""` child | X | Yes: `client/ui-gallery/tests/a11y/text-field.txt:3` |
| F-T2 | 4 (impl.) | `aria-haspopup` on menu buttons | X | Yes, but **now unblocked** (see header) |
| F-T2 | 5 (impl.) | GPUI refreshes whole window on mouse up | X | Yes (framework, GPUI 0.3.16) |
| F-S3 | 1 | "Jump to first unread" pages instead of loading around seq | A | Yes: no `AroundSeq` anchor sent in client/engine/src |
| F-S3 | 2 | No saved mark on a message row | A | Yes: no "saved" in `client/view/src/channel/rows.rs` |
| F-S1 | 2 | Main window size not in spec (GPUI default) | C | Yes: `apps/kizuna-desktop/src/lib.rs:32` uses `DEFAULT_WINDOW_SIZE` |
| F-S1 | 3 | Account-state wipe has two owners (app + engine) | X | Yes: app wipes `lib.rs:150`, `app_view/mod.rs:194,268`; engine `ForgetAccountState` → `session/src/effects.rs:125` |
| F-S1 | 4 | Licences window waits for a design | B | Yes: `features/settings/src/screen.rs:33` opens the plain licences window |
| F-S1 | 5 | Desktop release target + size budget | X | Yes: `just size` checks only the server (justfile:282); `desktop_budget_mb` unused (justfile:6-8) |
| F-S1 | 6 | Local Network prompt check (same as F-O2 4) | X | Yes |
| F-S1 | 8 | No Quit on Windows/Linux (no menus there) | X | Yes: Quit only in `apps/kizuna-desktop/src/menus.rs:62` (macOS menu); none in the shell |
| F-S1 | 9 | Release builds need `windows_subsystem = "windows"` | X | Yes: `apps/kizuna-desktop/src/main.rs:1-3` has no attribute |
| F-S1 | 10 | Wipe-order test doesn't prove the order | X | Yes: `apps/kizuna-desktop/tests/account_state.rs:107` |
| F-S1 | 11 | Sign-in loopback serves one connection at a time | X | Yes: `client/host-native/src/sign_in/loopback.rs:40-45` |
| F-S1 | 12 | `Startup::from_env` untested | X | Yes: `apps/kizuna-desktop/src/lib.rs:59` |
| F-O4 | 3 | No status that the outbox is in memory only | C | Yes (status bar has no such state) |
| F-O4 | 4 | In-run resend after >1 day reuses an expired key | X | Yes: window only applied to kept sends, `client/engine/src/kept_outbox/mod.rs:350` |
| F-O4 | 5 | Held-for-review send not kept across restart | X | Yes: `kept_outbox/mod.rs:13-14,168-169` |
| F-K20 | 1 | `Limits::hold` not clamped; doc wrong | X | Yes: `client/ui-kit/src/media/limits.rs:63-70` clamps no `hold`; doc at :28-33 |
| F-K20 | 2 | Hover test bypasses GPUI pointer; no rebuild-while-hovered test | X | Yes: `ui-kit/src/emoji/picker/tests.rs:325` calls `hover()` directly |
| F-K20 | 3 | `stills_check` only at 136 px | X | Yes: `ui-kit/src/emoji/raster/stills_check.rs` |
| F-O6 | 1 | After repeated panics shows "Offline", needs "Can't connect" | X | Yes: no such status in core/session |
| F-O6 | 2 | Restart after panic doesn't resume | X | Yes: `live_backend.rs:27-30,152` |
| F-O6 | 3 | Default panic hook prints to stderr | X | Yes: no `set_hook` anywhere in apps/ or client/ |
| F-S2 | 1 | No unread pills, mention badges, bold rows on rail/sidebar | C | Yes: `client/view/src/channel_list/mod.rs:20-21` "Not yet: unread and mention badges" |
| F-S2 | 3 | Sidebar first 200 rows, not virtualised | C | Yes: `client/view/src/channel_list/tests.rs:194` asserts MAX_ROWS |
| F-S2 | 4 | Remaining coming-soon places (Call, etc.) | C | Yes: `apps/kizuna-desktop/src/shell/header.rs:158` "Call is coming soon" |
| F-S2 | 5 | No custom title bar / centred search trigger | C | Yes: `shell/main_column.rs:1` banner under OS title bar |
| F-S2 | 6 | `Session::announcement()` drawn by no view | C | Yes: only tests read it (`tests/onboarding.rs:75`, `tests/dms.rs:360`); nothing in apps/kizuna-desktop/src |
| F-S2 | 9 | Layout sync on pointer-up; drag can lose remote change | C | Yes (row; unchanged) |
| F-S2 | 11 | Rail Tab stop / not a list | C | Yes: `shell/rail.rs:3` |
| F-S2 | 12 | Rail loader shows at once, wordless | C | Yes: `shell/rail.rs:263-266` |
| F-S2 | 13 | Channel header: no member count/faces, glyph, forum lock | C | Yes (row) |
| F-S2 | 14 | Coming-soon places activatable (owner) | C | Yes: owner hasn't answered |
| F-S2 | 15 | Heading order; "Inbox" heard twice | C | Yes (row) |
| F-S2 | 16 | Test gaps (overlay focus, live property, "Synced" fixture) | C | Yes (row) |
| F-T5 | 1 | Bench lacks typing and history phases | X | Yes: `apps/kizuna-desktop/benches/app_frames/floor.rs:12`, `main.rs:17` |
| F-T5 | 2 | GPUI's per-view timing floor hides views | X | Yes: `VIEW_TIMING_FLOOR` 500 µs in gpui-pre-0.3.16 `profiler.rs:854` |
| F-T5 | 3 | Draw counts include `render_to_image` draws | X | Yes (note) |
| F-T5 | 4 | CI clippy skips the `profiler` feature | X | Yes: `.github/workflows/ci.yml:148,201` (owner: no CI edits) |
| F-O7 | 1 | `MockBackend` keeps the default `send_keyed` | X | Yes: `client/core/src/mock_backend/serve.rs:259` has `key`, no `send_keyed` |
| F-O7 | 2 | Landed send's late answer skips slow-mode start | X | Yes: `client/engine/src/events.rs:98-100` returns before `messages.slow_mode` (:131) |
| F-O5 | 1 | Not kept: names, presence, read states, policy, thread/forum windows, scrolled windows | X | Yes: `client/engine/src/snapshots/mod.rs:6-11` |
| F-O5 | 2 | Person in no workspace not opened from store | X | Yes (row) |
| F-O5 | 3 | No "showing saved state" indicator | C | Yes |
| F-O5 | 4 | Crash loses ≤5 s of snapshots | X | Yes: `snapshots/mod.rs:51` (accepted) |
| F-O5 | 5 | Outbox + snapshots share one `FORMAT` | X | Yes: `kept_outbox/record.rs:30` |
| F-O5 | 6 | No-keychain runs and Sample open no DB | X | Yes |
| F-O5 | 7 | Channels outside kept lists not restored | X | Yes: `snapshots/mod.rs:22-23` |
| F-O5 | 7b | Gone workspace's stray windows linger | X | Yes |
| F-O5 | 8 | Keychain `NoEntry` → `KeyLost` → DB wiped, unsent sends lost silently | X | Yes: `host-native/src/local_db/keys.rs:163` → `mod.rs:179` → wipe `mod.rs:164-165` |
| F-O5 | 9 | Failed `open_local` not retried in-run | X | Yes: `client/session/src/local.rs:88` called at start/sign-in only |
| F-O5 | 10 | Snapshot encode + SQLCipher write on main thread (~2 MB) | X | Yes: no spawn in `session/src/local.rs` (apply :291) |
| F-O5 | 11 | Quit hook untested | X | Yes |
| F-S4 | 1 | No hover toolbar / message keys (Reply, Edit, React…) | A | Yes: `features/messaging/src/lib.rs:43-44` "Not built here yet: the hover toolbar…" |
| F-S4 | 2 | Attachments not drawn in messages | A | Yes: same note, "and attachments" |
| F-S4 | 3 | Avatars are initials; names not coloured | A | Yes: no `picture_colour` use in messaging rows |
| F-S4 | 4 | Spoilers have no reveal | A | Yes: `rows/body.rs:60` passes `spoiler` only |
| F-S4 | 5 | First-unread pill pages (rest closed in S15) | A | Yes: `features/messaging/src/frame.rs:10-11` |
| F-S4 | 6 | Hovering a mention doesn't fill it | A | Yes (row) |
| F-S4 | 7 | Code blocks: no highlighter, no h-scroll | A | Yes |
| F-S4 | 8 | Continuations: no edited/pin mark | A | Yes: edited only on first line (`rows/message.rs:140`) |
| F-S4 | 9 | Times use device zone, not profile zone | A | Yes ("Sending…" delay closed by S6) |
| F-S4 | 10 | List label on rename; add-reaction expanded; continuation author | A | Yes (thread/profile parts closed) |
| F-S4 | 12 | Bench script has no replies/reactions/code | X | Yes: `client/ui-gallery/benches/virtual_list/main.rs:30-33` plain history |
| F-S4 | 13 | A11y: divider heard twice, set position counts dividers | A | Yes |
| F-S4 | 14 | New-message announcements timing | A | Yes |
| F-S4 | 15 | Per-frame rebuilds; estimate 0 px before first measure | X | Yes: `features/messaging/src/frame.rs:52-54` sets estimate only once measured |
| F-K25 | 1 | Rail tile edge drawn over mention badge | C | Yes (declared decoration `RAIL_TILE`) |
| F-K25 | 2 | Accept shot baselines (owner-run) | X | Yes |
| F-S5 | 1 | `plus` disabled; no `:` autocomplete; picker anchor | A | Yes: `client/view/src/composer/words.rs:62` ADD_LATER; `features/composer/src/lib.rs:28-31` |
| F-S5 | 2 | @ lists known people only; no roles/@here/@channel | A | Yes: composer lib.rs:29 |
| F-S5 | 3 | Files: no drop/paste, no previews | A | Yes: no drop/`ExternalPaths` handling in features/composer |
| F-S5 | 4 | Drafts: reply target not kept; quit loses unsynced | A | Yes: `client/view/src/composer/draft.rs:12` |
| F-S5 | 5 | List Reply/Edit not wired to composer | A | Yes (depends on F-S4 1) |
| F-S5 | 6 | DM/thread @ list of their own people | A | Yes |
| F-S5 | 7 | Mock held/scheduled plain (F-C31) | A | Yes |
| F-S5 | 8 | Focus lost when composer hides | A | Yes |
| F-S5 | 9 | ↑ skips own sends in outbox | A | Yes: `client/view/src/composer/build.rs:142-151` reads `messages()` only |
| F-S5 | 10 | Slow mode not in field's description | A | Yes: only a live-region line `features/composer/src/view.rs:78` |
| F-S5 | 11 | Height cap vs window not pane | A | Yes |
| F-S5 | 12 | Missing composer tests | A | Yes |
| F-S6 | 1 | Rows not reused while one animates (cached views above list) | X | Yes: `apps/kizuna-desktop/tests/channel_motion.rs:7,77,148` |
| F-S6 | 2 | Hover toolbar | A | Yes (F-S4 1) |
| F-S6 | 4 | Animate emoji switch (no contract field) | X | Yes: no `animate` in `contracts/identity/proto/.../preferences.proto` |
| F-S6 | 5 | docs/04 lacks S6 motion rules | X (docs) | Yes |
| F-S6 | 7 | Motion test gaps on drawn rows | A | Yes: only unit tests in `features/messaging/src/rows/tests.rs` |
| F-S8 | 1 | Muted DMs count and draw as normal | A | Yes: `features/dms/src/lib.rs:22` |
| F-S8 | 2 | No last-message time on DM rows | A | Yes: same note |
| F-S8 | 3 | Empty DM shows channel empty state | A | Yes: same note |
| F-S8 | 4 | Sidebar 200 rows, DMs not paged | A | Yes: same note |
| F-S8 | 5 | DM search no debounce | A | Yes: no search debounce anywhere (kit has only `badge_debounce`) |
| F-S8 | 6 | Picker Enter: primary not busy | A | Yes |
| F-S8 | 7 | DM left elsewhere keeps window open | A | Yes |
| F-S8 | 8 | Keep DM half of presence watch | A | Yes |
| F-S8 | 9 | DND/status expiry not redrawn (no clock tick) | A | Yes |
| F-S8 | 10 | All-DMs selection follows engine, not Nav | A | Yes |
| F-S8 | 11 | DM copy needs owner sign-off | X (docs) | Yes: `features/dms/src/words.rs:3` |
| F-S8 | 12 | Found DMs not live-updated | A | Yes |
| F-S10 | 1 | Notification sounds (GPUI posts no sound) | X | Yes: `features/inbox/src/settings.rs:148` SOUNDS_SOON |
| F-S10 | 2 | In-app preview toast | C | Yes: `features/inbox/src/lib.rs:25` |
| F-S10 | 3 | Reply doesn't focus composer; no jump to message | C | Yes: inbox lib.rs:26 |
| F-S10 | 4 | Inbox stops at 200 rows | C | Yes: inbox lib.rs:27 |
| F-S10 | 5 | Inbox icon dip, ⌘⇧I | C | Yes: inbox lib.rs:27 |
| F-S10 | 6 | Level menus: workspace menu + channel row | C | Yes: `client/view/src/workspaces/menu.rs:46` NOTIFICATIONS_SOON |
| F-S10 | 7 | Schedule days are presets only; failed Save silent | C | Yes: `features/inbox/src/schedule.rs:3-4` |
| F-S10 | 8 | Timed mute bell not redrawn at end | C | Yes |
| F-S10 | 9 | Unmute leaves timed mute | C | Yes |
| F-S10 | 10 | Privacy: leave message text out of OS notifications | X | Yes: no such field in contracts (readstate/identity) |
| F-S10 | 11 | Alert from unknown person titled "Someone" | C | Yes |
| F-S10 | 12 | Inbox words not in docs/04 | X (docs) | Yes |
| F-S10 | 13 | Notification in unfollowed thread lands on default channel | X | Yes: `client/store/src/thread_lookup.rs:5-8` "The contract has no lookup of one thread" |
| F-S10 | 14 | Desktop notification tests missing | C | Yes |
| F-S12 | 1 | Workspace menu Notification settings disabled | B | Yes: `client/view/src/workspaces/menu.rs:46` |
| F-S12 | 2 | Invite by email | X | Yes: `InviteMembers` takes principal ids only (`contracts/directory/.../invites.proto:93-97`) |
| F-S12 | 3 | No invite preview before joining (rail) | B | Yes: no preview in features/workspaces new_workspace |
| F-S12 | 4 | Head's quick-switcher key cap | B | Yes |
| F-S12 | 5 | People search no debounce; ↓ doesn't enter results | B | Yes (no search debounce in kit) |
| F-S12 | 6 | Rail can't be reordered; rename redraws sidebar | B | Yes |
| F-S12 | 7 | Invite link age via `SystemTime` | B | Yes: `features/workspaces/src/invite.rs:13,47` |
| F-S12 | 8 | Workspace words not in docs/04 | X (docs) | Yes |
| F-S12 | 9 | Workspace tests not written | B | Yes |
| F-S12 | 10 | Invite search says nothing while slow (owner) | B | Yes |
| F-S12 | 11 | Focus after create/join via app-wide `Arrived` | B | Yes: `features/workspaces/src/new_workspace.rs:24,230` |
| F-S12 | 12 | `InviteLink.asking` holds one request | B | Yes: `client/view/src/workspaces/invite_link.rs:117` |
| F-S18 | 1 | Channel details → admin Channel access link | B | Yes: no `ChannelAccess` in client/view/src/channels or features/channels |
| F-S18 | 2 | Notification settings (same as F-S12 1) | B | Yes |
| F-S18 | 3a | Client-only coming-soon: Transfer ownership, icon colour, role colour (owner), agree-to-rules | B | Yes: `features/admin/src/pages/overview.rs:229-232` TRANSFER_SOON, though the contract exists |
| F-S18 | 3b | Server-needed: activity over time, audit export, retention, legal holds, eDiscovery, integrations, agents | X | Yes: `client/view/src/admin/words.rs:36,39`; no contracts for them |
| F-S18 | 4 | Discover admin: hidden list, exact-tag language, preview in place | B | Yes |
| F-S18 | 5 | Members search no debounce; refetch after kick/ban | B | Yes |
| F-S18 | 6 | Held messages: no reason field | B | Yes |
| F-S18 | 7 | Admin words not in docs/04 | X (docs) | Yes: `client/view/src/admin/words.rs` |
| F-S18 | 9 | Disabled control keeps focus; snapshot has no disabled state | X | Yes (kit press core) |
| F-S14 | 1 | Coming soon: pin/save from message, schedule, add people to private, announcement kind, files, notifications, DM details | C | Yes: `client/view/src/channels/words.rs:62,79`; Announcement not offered (`create.rs:106-112`) |
| F-S14 | 2 | Personal sections can't collapse; no reorder | C | Yes: `client/view/src/channel_list/groups.rs:2,21` |
| F-S14 | 3 | Sidebar 200 rows; no Saved/Browse shortcuts | C | Yes |
| F-S14 | 4 | Browser search: no debounce, no length cap | C | Yes: no debounce or `max_len` in the kit |
| F-S14 | 5 | Pins/saved/scheduled/browser not kept (F-O5) | X | Yes |
| F-S14 | 6 | Channel words not in docs/04 | X (docs) | Yes: `client/view/src/channels/words.rs:6` |
| F-S14 | 7 | Owner Qs: shared people picker; A–Z sort | C | Yes, waiting on the owner |
| F-S14 | 8 | Re-check lows: Shift+F10 placement; stale `SetSaved` | C | Yes |
| F-S11 | 2 | Profile `dots` menu: mute/block/report | X | Yes: no block/report/mute-person in contracts |
| F-S11 | 3 | Presence choice not re-sent on reconnect | X | Yes: `client/store/src/presences.rs:168-171` resends the watch set only; `features/people/src/lib.rs:26` |
| F-S11 | 4 | Author name no Tab stop; no rail avatar when sidebar collapsed | C | Yes: `features/people/src/lib.rs:27` |
| F-S11 | 5 | Member list: workspace not channel; no store; no type-ahead | C | Yes |
| F-S11 | 6 | DND "Until tomorrow" 09:00 not in docs/04 | X (docs) | Yes: `features/people/src/strip.rs:204` |
| F-S11 | 7 | Profile time zone via device DB | C | Yes: `features/people/src/clock.rs:78` |
| F-S11 | 8 | People words not in docs/04 | X (docs) | Yes: `client/view/src/people/words.rs` |
| F-S11 | 9 | Owner: keep macOS menu "Sign Out" | C | Yes |
| F-S11 | 10 | Find a member restarts list each key (no debounce) | C | Yes |
| F-S11 | 11 | Role-less group heading naming | X (docs) | Yes |
| F-S11 | 12 | State changed while drawing; re-sort all; third clock | C | Yes: `features/people/src/clock.rs` (3rd clock) |
| F-S17 | 1a | Profile editing coming soon | B | Yes: `client/view/src/settings/words.rs:42` PROFILE_SOON |
| F-S17 | 1b | Consents, Animate emoji: no contract fields | X | Yes: preferences.proto has `focus_rings`/`underline_links` (:58-59) but no animate or consents |
| F-S17 | 2 | Sample mode keeps no synced preference | X | Yes (engine stores only when live) |
| F-S17 | 3 | Compact window: no stacked navigation | B | Yes |
| F-S17 | 4 | Recorder takes one keystroke, no sequence | B | Yes |
| F-S17 | 5 | Export download shows no progress | B | Yes: `client/view/src/settings/privacy.rs:55` only `Downloading` |
| F-S17 | 6 | Settings words not in docs/04 | X (docs) | Yes |
| F-S17 | 7 | Owner Qs (emoji shown, toggles, icons, menu) | B | Yes |
| F-S17 | 8 | ⌘0 device-only (no "system's" in prefs) | B | Yes |
| F-S17 | 9 | Settings tests not written | B | Yes |
| F-S17 | 10 | Re-check lows: refused pair dup keys; log spam; set_args in draw | B | Yes |
| F-S9 | 2 | Start thread / T on message (message actions) | A | Yes: `features/threads/src/lib.rs:19-20` |
| F-S9 | 3 | No follow/unfollow control | A | Yes: threads lib.rs:19; no `SetThreadFollowing` in features or view |
| F-S9 | 4 | Root fixed; no fetch-one-message intent | A | Yes |
| F-S9 | 5 | Inbox summary bar placement | A | Yes |
| F-S9 | 6 | Mark all read loaded pages; 200 cards | A | Yes |
| F-S9 | 7 | Reply counts "0 replies" until one arrives | A | Yes |
| F-S9 | 8 | Sidebar Threads row no unread | A | Yes (F-S2 1) |
| F-S9 | 9 | No shot/test presses thread summary | A | Yes |
| F-S9 | 10 | Threads words not in docs/04 | X (docs) | Yes: "Also send to the channel" absent from docs/04 |
| F-S9 | 11 | `thread_of` reads `threads().get` → no root from lookup | A | Yes: `apps/kizuna-desktop/src/shell/main_pane.rs:468-480` |
| F-S15 | 1 | Filter pickers; "Mentions me" no server filter | C | Yes: `client/view/src/search/query.rs:17`; `features/search/src/lib.rs:28-31` |
| F-S15 | 2 | Recents not kept across runs | C | Yes: search lib.rs:30 |
| F-S15 | 3 | Jump: not centred; inside-thread reply | C | Yes: search lib.rs:31 |
| F-S15 | 4 | ↑/↓ row not scrolled into view | C | Yes: no nested-row scroll helper on `QuickSwitcher` |
| F-S15 | 5 | Highlight `radius-xs` impossible on text runs | C | Yes (GPUI) |
| F-S15 | 6 | No title-bar trigger | C | Yes (F-S2 5) |
| F-S15 | 7 | Search words not in docs/04 | X (docs) | Yes: "Press Enter to search" absent from docs/04 |
| F-S15 | 8 | NotFound on channel details read as DM | C | Yes: `features/search/src/host.rs:333` |
| F-S16 | 2 | Edit/pin a post (no control) | C | Yes: `features/forum/src/lib.rs:18-20`; no `UpdateForumPost` in features |
| F-S16 | 3 | Manage forum tags | C | Yes: no `SetForumTags` in features |
| F-S16 | 4 | Card votes not live (no votes push) | X | Yes: forums.proto events list has no vote event (:14-18) |
| F-S16 | 5 | New post title/tags lost on close; in-flight post invisible | C | Yes |
| F-S16 | 6 | Grid 200 cards; arrows ignore columns | C | Yes: `features/forum/src/grid.rs:194` `Axis::Both` |
| F-S16 | 7 | No shot of forum layout | C | Yes |
| F-S16 | 8 | Owner confirm New post in right panel | C | Yes |
| F-S16 | 9 | Forum words not in docs/04 | X (docs) | Yes: "Filter by tag" absent from docs/04 |
| F-S16 | 10 | Push-created channel later listed as forum keeps old kind | C | Yes (unchecked) |
| F-S16 | 11 | Re-check a–f (failed post stuck, Discard loses words, focus, reply count, emit in render, "Thread") | C | Yes: `features/forum/src/new_post.rs:15,59` |
| F-S19 | 1 | First-run Discover card coming soon | B | Yes: `client/view/src/onboarding/first_run.rs:8` (probably can go live, see header) |
| F-S19 | 2 | Announcements not heard (no live region) | C | Yes (same as F-S2 6) |
| F-S19 | 3 | Rail "Join with an invite" has no preview | B | Yes |
| F-S19 | 4 | Deep links (`kizuna://`, https invites) | X | Yes: no `on_open_urls` / `CFBundleURLSchemes` in apps/kizuna-desktop or xtask |
| F-S19 | 5 | Onboarding words not in docs/04 | X (docs) | Yes |
| F-S19 | 6 | No way past first run | B | Yes |
| F-S19 | 7 | Email verification in browser only | B | Yes (by design unless owner) |
| F-S19 | 8 | Rebase joins check (flow.rs, onboarding/mod.rs) | B | Yes |
| F-S19 | 9 | Shots not taken | B | Yes |
| F-S19 | 10 | Main view gives way to first run, loses typing | B | Yes |
| F-S19 | 11 | Invite tile hue from name | B | Yes |
| F-S19 | 12 | Re-check lows: duplicate Not now/Sign in; two presses | B | Yes |

---

## Table 2: X items in detail

Size: S is under a day, M is 1–3 days, L is more. Priority: P0 means broken or harmful for daily use, P1 means do soon, P2 means later or polish.

| Row | # | Item | Fix | Needs server/owner? | Size | Priority |
|---|---|---|---|---|---|---|
| F-D6 | 1 | Text emoji to Noto | At each GPUI bump, try a bundled COLRv1 Noto in text runs; switch when it draws on macOS and Windows | Blocked on GPUI upstream; owner already decided "Noto later" | M | P2 |
| F-C1 | 3 | Split `core/src/mock.rs` (1,030) | Split by area (people, workspaces, channels, messages) into `mock/` modules. The row can then close, since items 1, 2, 4, 5 and 6 are done. Note `client/rich-text/src/editor.rs` is 1,420 lines but isn't on the row | No | S | P2 |
| F-C2 | 1 | Unused workspace dependency | Delete `objc2-foundation` (Cargo.toml:154) and close the row | No | S | P2 |
| F-K5 | 1 | Win/Linux reduce motion and contrast | Windows: `SystemParametersInfo(SPI_GETCLIENTAREAANIMATION / SPI_GETHIGHCONTRAST)`. Linux: xdg-desktop-portal Settings (`org.freedesktop.appearance.contrast`, gtk animations). Fill `os.rs:59-65` | Owner: Windows needs `unsafe` or a `windows`/`ashpd`/`zbus` dependency | M | P2 |
| F-C21 | 1–6 | Unkeyed mutations never retried | (a) Client only: a new `Kind::SetState` for commands that only set a state (react/unreact, pin/unpin, set_saved, mark_read, set prefs, grant/revoke, mutes…), which can safely go again. (b) Server: key the rest through `workspaces::key` (create_role, create_thread, open_dm, begin_upload, compliance requests). Then mark them `Keyed` in `kinds/mod.rs` | Server for (b); owner to approve the set-state rule | M | P2 |
| F-K22 | 2 | Cache eviction is app-wide | Count frames per window in `ui-kit/src/media` cache when multi-window ships | No | S | P2 |
| F-C32 | 1 | Base mock≠server | Fix the mock per item when its owner next changes it; each fix closes a `Gap` and gets a conformance scenario | No | M | P2 |
| F-C32 | 2 | From C22 | Same (scheduled sends and reminders by clock, `from:/in:/has:` search, cursor) | No | M | P2 |
| F-C32 | 3 | From C23 | Same (DND schedule windows, time zone checks) | No | M | P2 |
| F-C32 | 4 | From C24 | Same (media rate limit, JPEG/WebP size, concurrency busy) | No | S | P2 |
| F-C32 | 5 | From C20 | Same (enforce access/mutes/timeouts on send, events to others, audit) | No | M | P2 |
| F-C32 | 6 | From C25 | Same (30 audit actions, export/erasure lifecycle) | No | M | P2 |
| F-C11 | 1 | Resync skips known profiles | In `catch_up` (events.rs:268) also refetch the profiles of the people on screen after an overflow-resync, or fetch people deltas | No | S | P2 |
| F-C11 | 2 | Duplicate fetches on resync | Dedupe page and subscribe requests in flight in `catch_up`/`messages.reconnected` | No | S | P2 |
| F-C11 | 3 | 190 MB worst-case handover | Measure; maybe cap by bytes, not count (live_backend.rs:82) | No | S | P2 |
| F-O2 | 1 | Push network watcher | macOS `nw_path_monitor` / SCDynamicStore | Owner: exception to the no-`unsafe` rule or a new dependency | M | P2 |
| F-O2 | 2 | Same-address change missed | Accepted. The heartbeat silence check covers it. Document it and close | No | S | P2 |
| F-O2 | 3 | Win/Linux untried | Run on Windows/Linux builds at V4.6 | No | S | P2 |
| F-O2 | 4 | Local Network prompt check | The owner runs a release build on this Mac (macOS 15+) and checks that no "find devices on local networks" prompt appears for the `192.0.2.1` UDP connect (network.rs:68) | Owner (one manual check) | S | **P1** |
| F-C20 | 1 | Duplicate capability lists | Move the name lists into a dependency-free `contracts/authz-names` crate that core and server share; drop `permissions.rs:13,32` | No (next authz contract change) | S | P2 |
| F-O1 | 2 | Conformance can't force a resync | A test-node setting that shortens `REPLAY_AGE` (server test hook), plus a scenario | Server (test only) | S | P2 |
| F-O1 | 3 | No broken-socket test | Let `Conn`/`LiveBackend` drop its TCP connection abruptly in tests, or use a test proxy | Server test node | M | P2 |
| F-O1 | 4 | Replay limits not in the contract | Put `REPLAY_MAX`/`REPLAY_AGE` in envelope contract constants; mock and `HANDOVER_LIMIT` derive from them | Server (contract) | S | P2 |
| F-O1 | 5 | `GAP_GRACE` tuning | Measure late events under load, then retune `resume.rs:55` | Needs real traffic | S | P2 |
| F-O1 | 6 | Stale alert after a replay that falls behind | Keep the held alerts until the resync's `fetch_read_states` answer (resume.rs:240) | No | S | P2 |
| F-T2 | 1 | Pane preview not exposed | Give the gallery's Pane preview named children | No | S | P2 |
| F-T2 | 2 | Splitter value not in tree | Check whether GPUI drops the AccessKit numeric value. If it does, set it in `a11y_children` the way the toolbar sets `has_popup` | No | S | P2 |
| F-T2 | 3 | Empty `TextRun ""` | Skip the empty run in the text field's a11y children | No | S | P2 |
| F-T2 | 4 | `aria-haspopup` | Now possible: `Press::popup` sets `parent_node().set_has_popup(...)` through `a11y_children`, as `text_editor/menus/toolbar.rs:114` already does. Update the `press/mod.rs:85` comment and the baselines | No | S | **P1** |
| F-T2 | 5 | GPUI redraws the window on mouse up | Framework behaviour. Nothing to fix; close it as a note | No | S | P2 |
| F-S1 | 3 | Two owners of the wipe | Delete the app's wipes (`lib.rs:150`, `app_view/mod.rs:194,268`) and rely on engine `ForgetAccountState` (`session/effects.rs:125`) | No | S | P2 |
| F-S1 | 5 | Desktop release target and size budget | Add the desktop binary to `just size` (justfile:282) with `desktop_budget_mb`; add a release profile | No | S | P2 |
| F-S1 | 6 | Same as F-O2 (4) | See F-O2 (4) | Owner | S | **P1** |
| F-S1 | 8 | No Quit on Windows/Linux | Add a Quit row to the presence picker or the shell's menu when not on macOS | No | S | P2 |
| F-S1 | 9 | Console window on Windows | `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]` in `apps/kizuna-desktop/src/main.rs` | No | S | **P1** (every Windows release build opens a console) |
| F-S1 | 10 | Weak wipe-order test | Record the call order in the test's prefs/sign-in fakes and assert the wipe comes before `sign_in_as` | No | S | P2 |
| F-S1 | 11 | Loopback one connection at a time | Handle each accepted stream on its own short-lived thread, or poll several non-blocking (`loopback.rs:40`) | No | S | P2 |
| F-S1 | 12 | `from_env` untested | Take settings through a parameter or test hook instead of `std::env` | No | S | P2 |
| F-O4 | 4 | Resend after the key window ends | In-memory outbox: stop resending once `written_at` is past the idempotency window, and mark it failed | No | S | P2 |
| F-O4 | 5 | Held send not kept | Keep held sends as display-only records (no resend) in the kept outbox | No | M | P2 |
| F-K20 | 1 | `hold` not clamped | Clamp `hold` to ≤1 s in `clamped()` (limits.rs:63) and fix the doc | No | S | P2 |
| F-K20 | 2 | Hover test bypasses GPUI | Drive the hover with simulated mouse moves; add a rebuild-while-hovered test | No | S | P2 |
| F-K20 | 3 | `stills_check` only at 136 px | Add other sizes (reaction, jumbo) | No | S | P2 |
| F-O6 | 1 | "Offline" after repeated panics | New `Status::Failed`/"Can't connect" with Retry, through core → engine → session labels → banner | Design of the status words (owner/docs04) | M | P2 |
| F-O6 | 2 | Panic restart doesn't resume | Hand the resume token from the panicked `Connection` to the supervisor | No | M | P2 |
| F-O6 | 3 | Panic hook writes to stderr | Install an app panic hook that logs through `log` | No | S | P2 |
| F-T5 | 1 | No typing/history bench | Add composer typing and 100k-message history phases to `apps/kizuna-desktop/benches/app_frames/` against v1's floors | No | M | **P1** (the main screen has no perf guard; the owner reports glitches) |
| F-T5 | 2 | Per-view timing floor | Revisit at the next GPUI bump | GPUI upstream | S | P2 |
| F-T5 | 3 | Draw counts include copy-back | Document it in the bench report, or subtract | No | S | P2 |
| F-T5 | 4 | CI clippy skips `profiler` | Keep this owner-run (`cargo clippy -p kizuna-desktop --all-targets --features profiler`). The owner said not to edit CI | Owner (CI) | S | P2 |
| F-O7 | 1 | Mock `send_keyed` default | Override `send_keyed` in `mock_backend/serve.rs` to reuse the given key | No | S | P2 |
| F-O7 | 2 | Landed late answer skips slow mode | Run `messages.slow_mode(id, &result, now)` and the `slowed` check before the early return (events.rs:98) | No | S | P2 |
| F-O5 | 1 | Names, read states and more not cached | Add snapshots for profiles, read heads, policy, thread/forum windows | No | L | P2 |
| F-O5 | 2 | Person with no workspaces waits for the network | Keep "empty rail" as a snapshot | No | S | P2 |
| F-O5 | 4 | Crash loses ≤5 s | Accepted (the resync restores it). Close as a note | No | S | P2 |
| F-O5 | 5 | Shared `FORMAT` | Version the outbox and snapshots separately | No | S | P2 |
| F-O5 | 6 | No DB without a keychain or in Sample | Accepted. Close as a note | No | S | P2 |
| F-O5 | 7 | Channels outside the lists not restored | Restore windows for any kept channel whose details are kept (S14 has landed) | No | M | P2 |
| F-O5 | 7b | Gone workspace's windows linger | Drop windows whose workspace isn't on the rail | No | S | P2 |
| F-O5 | 8 | `NoEntry` wipes unsent sends | In `LocalDbs::open_or_start_over` (`local_db/mod.rs:164`): if the DB file exists but the key is `NoEntry`, retry or probe first; if it is still wiped, tell the person how many sends were dropped | No | S | **P1** (silent data loss) |
| F-O5 | 9 | `open_local` not retried | Retry on next connect or wake | No | S | P2 |
| F-O5 | 10 | Encode and SQLCipher write on the main thread | Move batch encode and `apply` (`session/src/local.rs:291`) to a background executor or a writer thread | No | M | **P1** (up to ~2 MB on the UI thread every 5 s, and on quit or sleep) |
| F-O5 | 11 | Quit hook untested | Add once GPUI has a quit test harness | GPUI | S | P2 |
| F-S4 | 12 | Bench lacks rich rows | Add replies, reactions and code to the list bench script | No | S | P2 |
| F-S4 | 15 | Per-frame rebuilds | Cache marked-line runs, spoken labels and tooltip; seed `frame.estimate` with a token row height | No | M | P2 |
| F-K25 | 2 | Shot baselines | Owner runs `just shots-accept` | Owner (run) | S | P2 |
| F-S6 | 1 | Rows redrawn while one animates | Make the views above the list thin and uncached (docs/04 §7.3/§8.7), then update the render-count tests that forbid it | **Owner decision** | M | **P1** (about 11 rows redrawn a frame during motion; relates to the reported animation glitches) |
| F-S6 | 4 | Animate emoji switch | Add `animate_emoji` to `preferences.proto` and the server, then the Settings switch | Server (contract) | S | P2 |
| F-S6 | 5 | docs/04 lacks S6 rules | Write them in docs/04 | Owner sign-off | S | P2 |
| F-S8 | 11 | DM copy | docs/04 copy pass | Owner | S | P2 |
| F-S10 | 1 | Notification sounds | Play a sound from the app when posting (NSSound through objc2-app-kit, already a dependency; or a small audio crate), then turn the switch on | Owner if a new dependency | M | P2 |
| F-S10 | 10 | Notification text privacy | Add a preference field ("show message text in notifications") to the contract and server, plus a setting; the client strips the body | Server (contract) | M | P2 |
| F-S10 | 12 | Inbox copy | docs/04 copy pass | Owner | S | P2 |
| F-S10 | 13 | Unfollowed thread notification lands on the wrong place | Add `conversation.fetch_thread` (one thread by its channel id) to the contract and server; `thread_lookup.rs` uses it | **Server + owner** (contract) | M | **P1** (thread mentions open the wrong place) |
| F-S12 | 2 | Invite by email | Add an email-invite command to the server (SMTP/Mailpit is already decided) and the contract, then the button | Server (contract) | M | P2 |
| F-S12 | 8 | Workspace copy | docs/04 copy pass | Owner | S | P2 |
| F-S18 | 3b | Admin pages that need the server | Contracts and slices for a daily activity series, audit export, retention, legal holds, eDiscovery, integrations, agents | Server + owner (ROADMAP slices) | L | P2 |
| F-S18 | 7 | Admin copy | docs/04 copy pass | Owner | S | P2 |
| F-S18 | 9 | Disabled control keeps focus; no disabled state in snapshot | Kit press core: give up focus when disabled; add a disabled state to `a11y::Snapshot` | No | S | P2 |
| F-S14 | 5 | Channel lists not cached | Part of F-O5 (1) | No | M | P2 |
| F-S14 | 6 | Channels copy | docs/04 copy pass | Owner | S | P2 |
| F-S11 | 2 | Profile menu mute/block/report | Moderation contracts (block/mute person, report) and server | Server + owner | L | P2 |
| F-S11 | 3 | Presence choice lost after a gap over 24 h | In `catch_up` (events.rs:256) or `Presences::reconnected` (presences.rs:168): resend the person's own non-automatic choice (`set_presence`) | No | S | **P1** (shows DND or Away while the server has dropped it) |
| F-S11 | 6 | DND 09:00 copy | docs/04 copy pass | Owner | S | P2 |
| F-S11 | 8 | People copy | docs/04 copy pass | Owner | S | P2 |
| F-S11 | 11 | Group heading copy | docs/04 copy pass | Owner | S | P2 |
| F-S17 | 1b | Consents, Animate emoji | Contract fields and server (14.7 consents) | Server + owner | M | P2 |
| F-S17 | 2 | Sample mode keeps no prefs | Let the mock backend store preference changes | No | S | P2 |
| F-S17 | 6 | Settings copy | docs/04 copy pass | Owner | S | P2 |
| F-S9 | 10 | Threads copy | docs/04 copy pass | Owner | S | P2 |
| F-S15 | 7 | Search copy | docs/04 copy pass | Owner | S | P2 |
| F-S16 | 4 | Votes not live | Client: when a 👍 reaction push arrives on a post's root message, bump the card count. Or server: a `forum_post_updated` carrying votes | Client-only is possible; the server is optional | S | P2 |
| F-S16 | 9 | Forum copy | docs/04 copy pass | Owner | S | P2 |
| F-S19 | 4 | Deep links | Register `kizuna://` in the bundle's Info.plist (xtask bundling) plus `cx.on_open_urls` → S19's `JoinScreen` with the code; https universal links later | Owner (scheme/domain) | M | **P1** (invite links from mail or a browser don't open the app) |
| F-S19 | 5 | Onboarding copy | docs/04 copy pass | Owner | S | P2 |

---

## Totals

**Open items per row (closed items counted inside rows, in brackets):**
F-D6 1 · F-C1 1 [5 closed in code] · F-C2 1 [image closed, 7 deps used now] · F-K5 1 · F-K16 1 [1] · F-C21 6 · F-K22 2 · F-K21 1 · F-C32 6 · F-C31 2 [2] · F-C11 3 · F-O2 4 · F-C20 1 · F-O1 6 · F-T2 5 [3: scrollbar, press double name, owner decisions] · F-S3 2 [3: (3), (5), plus (4) closed in code] · F-S1 10 [2: (1), (7)] · F-O4 3 [2] · F-K20 3 · F-O6 3 · F-S2 12 [4] · F-T5 4 · F-O7 2 · F-O5 12 · F-S4 14 [1] · F-K25 2 · F-S5 12 · F-S6 5 [2] · F-S8 12 · F-S10 14 · F-S12 12 · F-S18 9 [1] · F-S14 8 [forum kind] · F-S11 11 [1] · F-S17 11 · F-S9 10 [1] · F-S15 8 · F-S16 10 [1] · F-S19 12

**Total open items: 242** across 39 rows.

**By area:** A 52 · B 35 · C 55 · X 100. Of the X items, 15 are docs/04 copy items that share one copy pass.

**X by priority:** P0 0 · P1 11 (10 distinct; F-S1 (6) is the same check as F-O2 (4)) · P2 89.

**X items that need the server or a contract (9):** F-C21 (b), F-O1 (2)(3)(4), F-S6 (4), F-S10 (10)(13), F-S12 (2), F-S18 (3b), F-S11 (2), F-S17 (1b). Several more need only an owner decision.

**X P1 list:** F-O2 (4) / F-S1 (6) Local Network prompt check · F-T2 (4) aria-haspopup, now unblocked · F-S1 (9) Windows console window · F-T5 (1) typing/history bench · F-O5 (8) keychain NoEntry wipes unsent sends · F-O5 (10) DB writes on the main thread · F-S6 (1) rows redrawn while animating (owner decision) · F-S10 (13) fetch-one-thread contract · F-S11 (3) presence choice not re-sent · F-S19 (4) deep links.
