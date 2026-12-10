# Client work list: Kizuna desktop v2

The tasks of [CLIENT-WORK.md](CLIENT-WORK.md), cut small and ordered by what each one needs. **Status lives here;** the plan explains each step (the *Plan* column). When a task's status changes, update it in the same commit as the work.

**Status:** ✅ Done · 🚧 In progress · ⬜ To do · ⏸ Blocked (reason in the row)  
**Size:** S ≈ half a day of one agent · M ≈ one to two days  
**🔍** = risky: an independent reviewer agent checks it before it merges

**Owner decisions behind this list (2026-12-08):**
- rebuild the UI layer only;
- tag and archive v1, with desktop releases paused until V4.6;
- design in code (HTML reference and Gallery), no Figma;
- a fully new identity;
- animated emoji in the first usable v2;
- macOS first;
- 3 compiling agents plus 2 non-compiling;
- an independent reviewer for risky tasks.

## Work in progress at the device switch (2026-12-10)

The owner moved to another machine on 2026-12-10 (setup and first steps: [HANDOFF.md](HANDOFF.md)). Every 🚧 task below was checkpointed and pushed as a `wip/*` branch, with a handoff note in its commit message (`git log -1 --format=%B origin/wip/<name>`). Main was pushed at the same time. To pick one up: fetch, branch from the `wip/*` head, rebase onto main, carry on from the note, then squash to the task's final commit message. Delete each `wip/*` branch once it has landed.

| Branch | Task | State |
|---|---|---|
| `wip/k17-list-items` | K17 list item, nav item, section header, unread dot, pill | Written, not compiled. Kit tests (`tests/list_item.rs`) not written yet. It builds `CountBadge`, which K18 should reuse. |
| `wip/k16-overlays` | K16 popover, tooltip, dialog, sheet, toast | Partly written: placement (`Place::Edge`, `Place::Corner`), no flip mid-entrance, tooltips that let the pointer through, layout tokens, toast pairs, `press/live.rs`. The components themselves are still to write. Conflicts with K15 in `overlay/layer.rs`: keep both. |
| `wip/k18-avatars-badges-chips` | K18 avatars, presence, badges, chips, tile | Avatar half written (person, hue, size, presence, avatar, stack, button), not compiled. Tile, badges, chips, Gallery, registry and tests are still to do. |
| `wip/c18-c19-engine` | C18 delete `HybridBackend`, C19 identity and directory catalog | C18 landed on main 2026-12-10 (d4c07ee). C19 has just started (core types for layout and people); its plan is in the commit body. |

**Decided at the switch.** These follow the rules already in force (contrast decides, one owner per value, nothing dropped):
- **Contrast decides.** Two places where the spec's fill fails contrast:
  - K18: monogram and picture rail tiles take no hover or pressed fill; pressing only flattens the sticker shadow. DM, Discover and Add tiles take the layer with `text-primary`.
  - K16: a soft button on a status fill keeps its hover fill when pressed (`Button::on_tone`), as K15's destructive row does. Add a line to docs/04 §10.3.
- **Key cap (§9.7):** owned by K16, since tooltips need it first. K14's field trigger and K18 reuse it.
- **Disabled reason in a tooltip:** a second line in `small` `text-secondary`.
- **K18 deferred items:**
  - Badge and reaction-chip motion waits for K20 (the emoji renderer).
  - A stack's "+N" counts only the people not shown.
  - The avatar button gets `popup` and `expanded` once K15 lands.
- **C18:** removing `wire::on_server` along with `HybridBackend` is fine.
- **C19 scope:**
  - In: `presence_indicator`, plus tagging `invite_link`.
  - Moved: `display_name`, `status_line` and `local_time` go to S11 (they need time zones); `member_list_groups` goes to C20.
  - Media ids go to C24.
  - Done means engine-harness and protocol round-trip tests. The conformance run is added when C32 lands.

**Build batches** (owner, 2026-12-10). Writers keep one task each. Same-area tasks compile and gate together: K15+K17 first, then K16+K18 (+K19). Engine batches compile separately. Kit builds use `target/agents/k7`, engine builds `target/agents/t2`. Each is created fresh on a new machine.

## How agents work this list

1. **Pick only ready tasks:** every task in *Needs* is ✅. Among ready tasks, take the one with the longest *Chain* first: it is on or nearest the critical path.
2. **One task, one worktree, one branch,** cut from the latest `main`. The agent's brief is the task row, the plan step it cites, and the gate. An agent touches only the paths in *Owns*.
3. **Never two tasks on the same paths at once.** Shared files are changed in small hunks and merged by the lead, one at a time:
   - the workspace `Cargo.toml` and `Cargo.lock`;
   - `justfile`;
   - `xtask/src/boundaries.rs`;
   - CI workflows;
   - the kit's `lib.rs` and registry;
   - this file.
4. **Capacity:** two compiling agents at a time (owner, 2026-12-09: use the CPU so it is not the bottleneck; the machine has 8 cores and 8 GB of memory, so memory caps it at two). Each builder has its own target directory under `target/agents/<task>/` (git-ignored; no lock waits), shares compiled dependencies through `RUSTC_WRAPPER=sccache`, and uses `CARGO_BUILD_JOBS=3` and `--test-threads 3` on all cores; a builder stops and reports if free disk falls under 15 GB. **Big builds run alone (owner, 2026-12-10, on the new machine: Apple M3 Pro, 11 cores, 18 GB):** a big compilation (a cold target directory, anything workspace-wide, the kit with the Gallery, the desktop app, `just check`) runs one at a time, which finishes sooner than two at once; small, scoped builds on a warm folder (a few named crates) may run beside it or beside each other. At most 5 agents in all; slots builders don't use take agents that don't compile (design, records, audits, reviews). Owner checkpoints take no agent. When memory is full, a ready task may start as a *writer*: it reads, designs and writes code without compiling, then waits for the lead's go before its first build (2026-12-09).
5. **Before merging:**
   - the agent runs the scoped gate: check, clippy `-D warnings`, nextest and fmt for the crates it owns, plus the task's *Done when*;
   - the lead reads the whole diff;
   - **🔍 tasks** also get a fresh reviewer agent, given only the brief and the diff, never the lead's conclusions.
6. **Merge one at a time** onto `main` (rebase), then run the scoped gate again. At the end of each wave, run the full client gate once (`just shots`, accessibility, bench, `check-boundaries`, `just portable`, ledger). If a merge breaks the gate, revert that merge; never fix forward across tasks.
7. **Commit locally only;** no push until the owner says. Every commit updates this file's status.

## The shape of the work

```mermaid
flowchart LR
  P1[P1 free room] --> P2[P2 v1 floor] --> P3[P3 GPUI 0.3.16] --> P4[P4 tag ui-v1] --> P5[P5 archive v1]
  D0[D0 identity directions] --> Q1{{Q1 owner picks}} --> DL[D1-D8 design language v2] --> Q2{{Q2 owner signs off}}
  P3 --> R[R1 emoji, R2 gpui-component spikes]
  P5 --> CORE[C1-C18 core: host-native, stores, protocol, engine, binding]
  CORE --> CAT[C19-C25 whole catalog, one context per agent]
  P5 --> KIT[K1-K9 kit foundation, motion, ported internals]
  DL --> KIT
  R --> KIT
  KIT --> COMP[K10-K21 components, emoji, copied widgets]
  CORE --> APP[S1-S2 app and shell, live]
  COMP --> APP
  APP --> REF[S3-S6 the channel at full polish]
  CAT --> REF
  Q2 --> REF
  REF --> Q3{{S7 reference review}} --> AREAS[S8-S12 DMs, threads, inbox, people, workspaces]
  CORE --> OFF[O1-O6 offline]
  OFF --> DAILY{{S13 usable every day}}
  AREAS --> DAILY --> LATE[S14-S19 remaining areas]
```

**Critical path** (38 size units; S = 1, M = 2): P1 → P2 → P3 → P4 → P5 → C1 → C3 → C4 → C6 → C7 → C8 → C12 → C14 → C15 → C16 → S1 → S2 → S4 → S5 → S6 → S7 → S8 → S13 → S14

Within the capacity above, the schedule below takes about **49 units**. Everything off the critical path fills the free slots.

## Run order (waves)

A task's wave is one more than the deepest wave among the tasks it needs. Everything in a wave can run at the same time, as capacity allows.

| Wave | Tasks |
|---|---|
| 1 | P1, D0, K0, A1, A2 |
| 2 | P2, Q1 |
| 3 | P3, D1, D2, D3, D4 |
| 4 | P4, D7, D5, R2, R1 |
| 5 | P5, D8, D6, A3 |
| 6 | C1, C2, K1, Q2 |
| 7 | C3, K2, K4, D9 |
| 8 | C4, C5, K3, K5, T1, K7, K9 |
| 9 | C6, T2, K6, K8, T3 |
| 10 | C7, K11, K10 |
| 11 | C8, K12, K18, K19 |
| 12 | C12, C13, K16, K13, K14, K15, K17 |
| 13 | C14, T4, C30, K20, C9 |
| 14 | C15, C19, T6, C10, C17, O3 |
| 15 | C16, C21, C22, C23, C24, C20, C11, C25, O4, O6 |
| 16 | S1, S3, O1, C18, O2 |
| 17 | S2 |
| 18 | S4, T5, O5 |
| 19 | S5 |
| 20 | S6 |
| 21 | S7 |
| 22 | S10, S11, S12, S8, S9 |
| 23 | S13 |
| 24 | S14, S15, S16, S17, S18, S19 |

## A schedule within capacity

At each time unit: the tasks that start, with critical-path tasks first. Rerun this thinking whenever a task finishes early or late; the table is a guide, not a contract.

| Time | Starts |
|---|---|
| 0 | P1, D0 |
| 1 | P2, K0 |
| 2 | Q1, A1, A2 |
| 3 | P3, D1, D3 |
| 4 | P4, R2, R1 |
| 5 | P5, D4, D2 |
| 6 | D7, D5 |
| 7 | C1, C2, D6 |
| 8 | K1, D8, A3 |
| 9 | C3 |
| 10 | C5, C4, K2, Q2 |
| 11 | C6, T1, D9 |
| 12 | C7, K3, K5 |
| 13 | C8, K4 |
| 14 | T2 |
| 15 | C12, C13, K11 |
| 17 | C14, K6, K7 |
| 19 | K10, K8, C15 |
| 20 | T4, K12 |
| 21 | C19, K16, C16 |
| 23 | T3, K18, K19 |
| 24 | K17, T6, K13 |
| 25 | K15, K14, C21 |
| 26 | S1, C22 |
| 27 | K9 |
| 28 | C30, C24, S2 |
| 29 | S3 |
| 30 | C23, K20 |
| 31 | C9 |
| 32 | S4, C20 |
| 33 | C10 |
| 34 | S5, T5 |
| 35 | C11, C18 |
| 36 | S6, O1, C17 |
| 37 | S7, O2, C25 |
| 38 | S12, S8 |
| 39 | S11 |
| 40 | S10, S9 |
| 41 | O3 |
| 42 | S13, K21 |
| 43 | O4, O5 |
| 44 | S15, S18, S16 |
| 46 | S19, S14, S17 |
| 48 | O6 |

## P. Prepare and freeze v1

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | P1 | Free build room: delete the build caches of worktrees no session uses, and `target/debug/incremental` when no build runs | S (no build) | — | (build caches only) | Room for 3 builders; free space recorded here. **2026-12-08:** 23 → 42 GB free (two idle worktree caches, 46 + 43 GB, and `target/debug/incremental`, 14 GB). Builders compile only the crates they own (`-p …`), so each worktree's target stays small | — | 38 |
| ✅ | P2 | Record v1's floor on 0.3.15: add a full-redraw case to `app_frames`; run `just bench-app` and `just bench-list`; accept `just shots`. v1's accessibility snapshots are already committed; `just a11y` opens real windows, so agents never run it (owner only) | M | P1 | `apps/kizuna-desktop/benches`, Baselines table | Numbers in CLIENT-WORK.md's Baselines | V0.1 | 37 |
| ✅ | P3 🔍 | GPUI 0.3.16: bump every `gpui-pre*` pin; check, clippy and nextest the client crates; compare shots and bench with P2 (headless only; the owner may run `just a11y` when convenient) | S | P2 | workspace `Cargo.toml`, `Cargo.lock` | On 0.3.16; shots unchanged or reviewed; bench no worse | V1.0 | 35 |
| ✅ | P4 | Tag `ui-v1`, and write in CLIENT-WORK.md how to build and run it from the tag | S (no build) | P3 | git tag | Tag pushed locally; the run note in the plan | V0.1 | 34 |
| ✅ | P5 🔍 | Archive v1: move its UI crates to `archive/ui-v1/` outside the workspace. Remove their recipes and CI jobs, pause the desktop dev release, and keep `check-boundaries` and the licence checks green. Also cut `client/session` loose from the kit (K0 found it imports `kizuna_ui_kit::screen::ScreenState` at `lib.rs:86`, and its tests initialise the kit): `ScreenState` moves into `client/session`, the app-wide screen state that redraws every window goes, the tests stop initialising the kit. Also move v1's design outputs (`docs/design/{tokens.py,tokens.json,design-tokens.json,contrast-report.txt,design-language.html,build_reference.py}`) into the archive and D7's `docs/design/v2/` up into `docs/design/` | M | P4, D7 | `features/*`, `client/ui-kit`, `client/ui-gallery`, `apps/kizuna-desktop`, `justfile`, `.github/workflows/{ci,release}.yml`, `client/session` (`Cargo.toml`, `lib.rs`, `tests.rs`), `docs/design/` (v1 outputs out, v2 in) | Workspace builds and tests green without v1; the release job skips the desktop | V0.2 | 33 |
| ⬜ | P6 | Delete v1 once nothing needs it (owner, 2026-12-09): remove `archive/ui-v1/` (the `ui-v1` tag keeps it), the `exclude` entry, the comments and docs that point into it, and the local v1 shots in `target/` | S | K2, K5, K6, K7, K8a, K8b, K9, S1, C33 | `archive/`, workspace `Cargo.toml`, `deny.toml` and `Cargo.toml` comments, docs that link the archive | No `archive/` folder; `git grep archive/ui-v1` finds only history (ADRs, the plan's record); gate green | V0.2 | 15 |

## D. Design language v2

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | D0 | Identity directions: three candidate identities (personality, accent and palette, typeface, density, depth, motion character, icon style), each a local HTML page with a sample chat screen in light and dark, contrast-checked | M (no build) | — | `docs/design/identity/` | Three pages; owner picks one (Q1) | V0.4 | 34 |
| ✅ | D1 | Colour v2: OKLCH scales with a role per step, semantic tokens, status triplets, per-person hues (your own reserved), light, dark and high contrast; one palette, no saturation setting | M (no build) | Q1 | `docs/design/palette.*`, docs/04 §2 | Contrast checks green | V0.4 | 31 |
| ✅ | D2 | Typography v2: typeface (licence checked, static files: GPUI uses no variable axes), ramp, numerals, per-OS fallback | S (no build) | Q1 | docs/04 §3, font files list | Ramp table; fonts' licences listed | V0.4 | 30 |
| ✅ | D3 | Space, size, shape, density and depth: the grid, radii, elevation and light, pane and dialog widths, label columns | S (no build) | Q1 | docs/04 §4–§6 | Size tokens listed | V0.4 | 30 |
| ✅ | D4 | Motion v2: durations by distance, easings, springs, movement apart from fades, each one's reduce-motion rule, the choreography catalogue | S (no build) | Q1 | docs/04 §7 | Catalogue table | V0.4 | 30 |
| ✅ | D5 | Icons: set and licence, sizes, stroke; the micro-animation catalogue (which icons move, how, when), all SVG transforms | S (no build) | D4 | docs/04 §8 | Catalogue table | V0.4 | 24 |
| ✅ | D6 | Emoji: set and licence, sizes, static and animated (per R1), picker behaviour, reactions | S (no build) | D4, R1 | docs/04 emoji section | Section written. **2026-12-09:** §8.8 written, critiqued from three lenses (41 issues, 40 fixed); 11 new tokens (`size-emoji-*`, `emoji-fps`, `emoji-max-playing`, `emoji-hover-max`); owner questions carried to Q2 | V0.4 | 13 |
| ✅ | D7 | Tokens v2: `design-tokens.json` v2 with its generators, the contrast report and the HTML reference rebuilt. Written to `docs/design/v2/` while v1 still builds (v1's `tokens_match_design` test pins `docs/design/design-tokens.json`); P5 moves it into place | M (no build) | D1, D2, D3, D4 | `docs/design/v2/` (`design-tokens.json`, `tokens.py`, `contrast-report.txt`, `design-language.html` and its builder), `docs/design/palette.*` (shadow and other tokens §4–§7 need), docs/04 cross-references (not §8) | Generated; contrast report clean | V0.4 | 29 |
| ✅ | D8 | Components and states: anatomy of every v2 component, the state matrix, voice and tone | M (no build) | D5, D7 | docs/04 §9–§12 | Every component in docs/04 v2 | V0.4 | 23 |
| ✅ | D9 | The look-and-feel review checklist, applied to each identity | S (no build) | Q2 | CLIENT-WORK.md (K7 checklist) | Checklist in the plan. **2026-12-09:** [the checklist](CLIENT-WORK.md#look-and-feel-checklist-k7) under V1.K: 22 checks for every identity, a table of what must be visibly true per identity, three cross-identity checks; the plan's K7 (the review) uses it from V2 on | K7 | 8 |
| ✅ | D10 | D8's follow-ups outside §9–§12: soft-button wording in §2.2; pending and failed message tints in the contrast checks; the drop tint named in §7; tooltips at once on keyboard focus; tokens for toast timings, the status bar and attachment size; a §7 row for the launch mark; a forum glyph in §8; §13 rewritten for v2 | S (no build) | D8 | `docs/design/palette.py`, the token generator modules, docs/04 §2, §5, §7, §8, §13 | `palette.py` and `tokens.py --check` green; no raw values left in §9 | V0.4 | 9 |
| ✅ | D11 | The identity layer (owner, 2026-12-09: Matsuri, Washi and Sumi built in, Matsuri the default): docs/04 split into what every identity shares (structure, components, states, accessibility, voice) and one part per identity (personality, colour, type, shape, depth, density values, motion values, icon set); the generators write tokens per identity and `tokens.py --check` checks each; the reference page gets an identity switch; §8 moves from Tabler to Phosphor (one library, a weight per identity: Matsuri duotone, Washi regular, Sumi light, fill for active states), every icon in §8.4 remapped and verified, micro-animations kept. Washi moves in as the first identity; nothing in it changes | M (no build) | D6, D10 | docs/04 structure, `docs/design/*.py`, generated outputs | Washi passes every check as an identity; the shared sections name no identity's values. **2026-12-09:** docs/04 is the shared language (§0 identities; `doc_lint` refuses identity values in §1–§13); parts `docs/04-identity-{washi,matsuri,sumi}.md` (Washi filled, unchanged in value; Matsuri and Sumi slots with their D0 conflicts listed); inputs `docs/design/identities/`; `design-tokens.json` v2 (shared block plus one per identity, `--strict` fails while a slot is empty); §8 on Phosphor with the icon-weight page `docs/design/identity/icon-weights.html`; 1,987 values compared, 38 drift cases all caught | V0.4 | 10 |
| ✅ | D12 | Matsuri as an identity, from [its D0 page](design/identity/matsuri.html): colour in four themes (roles per step, people hues, message surfaces, every check), type ramp and fonts (Plus Jakarta Sans, Bricolage Grotesque, Space Mono; static files verified, cuts if needed), shape, borders (2 px outlines), depth (hard zero-blur shadows as `BoxShadow`, high contrast), comfortable and compact values, motion values (springier, same catalogue), and how its duotone weight sits with its colours (second-tone opacity, active fill) | M (no build) | D11 | `docs/04-identity-matsuri.md`, `docs/design/identities/matsuri*.py` | Every check green for Matsuri. **2026-12-09:** part filled and reviewed; Matsuri is now the effective default; the owner approved its four shared-rule changes the same day (dark code card with light inline code, sticker avatars and tiles, sticker shadows, sticker edges) after seeing them; merged | V0.4 | 9 |
| ✅ | D13 | Sumi as an identity, from [its D0 page](design/identity/sumi.html): the same parts as D12; IBM Plex Sans and Mono; flat hairlines; near-instant motion values; its light icon weight at each size (legibility at 12–14 px) | M (no build) | D11 | `docs/04-identity-sumi.md`, `docs/design/identities/sumi*.py` | Every check green for Sumi. **2026-12-09:** part filled and reviewed; the owner approved its five shared-rule changes after seeing them (S1 mono captions, S2 ink count badges, S3 sharp shapes, S4 tabular running text, S5 IBM Plex shipped unmodified); avatars, tiles and pills now share one corner model with Matsuri's (fraction of the size, with a px cap); `tokens.py --strict` green with all three identities | V0.4 | 9 |

## Q. Owner checkpoints

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | Q1 | **Owner:** choose the identity direction (or mix) | S (no build) | D0 | owner | Choice written in the plan's decisions | — | 32 |
| ✅ | Q2 | **Owner:** sign off design language v2.0 (the HTML reference, every identity) | S (no build) | D6, D8, D10, D11, D12, D13 | owner | docs/04 marked v2.0. **2026-12-09:** signed off by the owner after the second page-fidelity sweep (every identity follows its D0 page; 1,132 of 1,132 contrast pairs per identity), with three last calls: Washi drops its unused Figtree Medium file; Sumi's sent-message edge stays; Sumi's edges use the strong border, as its page | V0.4 | 9 |
| ✅ | Q3 | **Owner:** all three identities built in, Matsuri the default; switching changes the whole identity including icons; one emoji set (Noto); compact density, per-person names and the reaction burst shared by every identity (2026-12-09) | S (no build) | D0 | owner | Recorded in the plan's decisions | — | — |
| ⬜ | S7 | **Owner + review:** the reference slice against the checklist, on macOS; bench under the floor; VoiceOver | S (no build) | S6, D9, T5 | owner | Passed | V3 | 7 |

## A. Architecture records

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | A1 | ADR 038 portable client core; docs/02 §15 and docs/01 §6.1 brought in line with the code | S (no build) | — | docs/02 §15 and §17, docs/01 §6.1 | ADR merged | V0.6 | 1 |
| ✅ | A2 | ADR 039 desktop v2: live first, kit v2, the rendering model, the archive, the review rules | S (no build) | — | docs/02 §17 | ADR merged | V0.6 | 1 |
| ✅ | A3 | Amend ADR 024 with R2's numbers: our kit for the design language and, by the owner's choice (2026-12-09), no gpui-component dependency: parts copied into the kit under Apache-2.0; `deny.toml` bans both crates | S (no build) | R2 | docs/02 §17 (ADR 024) and its table row, docs/01 §11, docs/04 (copied widgets), `deny.toml`, CLIENT-WORK.md V1.G | ADR amended | G0 | 4 |
| ✅ | A4 | Bring the rest of docs/01 and docs/02 in line with ADR 039: docs/01 §3 principle 3, §9.1 (the slice loop), §11 (risk rows); docs/02's technology table (client-core, gpui-component rows) and §15.3's release channels (added 2026-12-08, found by A1) | S (no build) | A2 | docs/01 §3, §9.1, §11; docs/02 §1–§3 tables, §15.3 | No statement contradicts ADR 038 or 039 | V0.6 | 1 |

## R. Spikes

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | R1 | Animated emoji spike: the set's licence; sprite sheets against GIFs playing only when visible against a small Lottie player; frame time with 50 on screen; reduce motion | M | P3 | scratch | Verdict and numbers in the plan | V0.7a | 15 |
| ✅ | R2 | gpui-component spike (G1): theme bridge, a 100,000-row table, the date picker; release size, build time, accessibility, shots; gpui-base motion compared; the "look at" modules triaged | M | P3 | scratch; write-up in `docs/design/spikes/r2-gpui-component.md` | Verdict per widget in the plan. **2026-12-09:** every claim verified by two independent checks (corrections in the write-up); owner chose copy, no dependency (A3) | G1 | 24 |

## C. Core (portable)

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | C1 🔍 | Split `client-core`: I/O moves to `client/host-native`; `MockBackend` takes the time from its caller | M | P5 | `client/core`, `client/host-native` (new) | `client-core` has no I/O dependency; tests green. **2026-12-09:** `kizuna-client-host-native` holds the live backend, gateway, health, keychain, prefs, the sign-in loopback and invite preview (and `HybridBackend` until C18); core keeps types, the `Backend` trait, `MockBackend` (no clock reads: time from its caller), the sign-in URL and query codec; 219 tests (82 moved, 12 new); reviewed by three lenses, six issues fixed | C0.3 | 31 |
| ✅ | C2 | Move the stores to `client/store`, unchanged, with their tests | S | P5 | `client/store` (new), the stores in `client/session/src` | Tests green. **2026-12-09:** `kizuna-client-store` at `client/store`; `kizuna-session` re-exports its 12 names; 207 tests before and after, same names; session drops its unused tokio | C1.1 | 30 |
| ✅ | C33 | Session guards lost with v1 (P5 review): a session test that `Event::UpdateRequired` reaches `SessionEvent::UpdateRequired`; on `SignedOut` the session also calls `prefs.forget_account()` (v1 did it in the app; `client/host-native/src/prefs.rs:60`), with a test; `ScreenState`'s distinct-ids test sorts before dedup and checks labels | S | C1, C2 | `client/session` (`lib.rs` sign-out and events, `tests.rs`, `screen_state.rs`) | The three tests fail on a broken mapping and pass now. **2026-12-09:** `init_live` takes `prefs: Option<Prefs>`; the session wipes `Prefs::account` and the keychain entry on `sign_out` and `SignedOut` (live wiring through `Session::attach_live`, which the tests use); every test proved by breaking its mapping | C0.3 | 20 |
| ✅ | C34 | Preferences contract for identities (found by D11): `mode` (system, light, dark), `contrast` (system, standard, high), `identity` (unset until chosen, then the default identity) and `density`; migrate `THEME_HIGH_CONTRAST` to contrast high and `increase_contrast` to contrast system; contract first, then the server slice and the catalog | S | — | `contracts/identity/proto/kizuna/identity/v1/preferences.proto`, the identity module's preferences, `docs/catalog` | Old values read back migrated; catalog check green; server tests green. **2026-12-09:** `Mode`, `Contrast` and `Identity` enums (fields 12–14; `theme` 1 and `increase_contrast` 7 reserved by number and name), named as the kit's; the identity is never stored until chosen (`shown_identity()` gives Matsuri); migration `0007_preferences_identities.sql` moves old rows once (tested on real Postgres, 8 cases, idempotent); catalog and docs/02 §9.18 updated; 65 contract/module and 335 server tests. `buf lint` runs only in CI (not installed here) | — | 3 |
| ✅ | C3 | Mark portable crates; `check-boundaries` refuses them GPUI, sockets, threads, clock reads and the keychain | S | C1, C2 | `xtask/src/boundaries.rs`, crate metadata | A probe dependency fails the check. **2026-12-09:** core, store and rich-text marked `portable = true`; the check walks the resolved graph's normal edges (Tokio an allow-list: `default`, `sync`, features followed through feature tables) and parses (syn) every shipped file of the 8 workspace crates they pull in, following imports and aliases; `boundaries.rs` split into `xtask/src/boundaries/`. New portable crates (protocol, engine, view) must set the mark and join `ADR_038_PORTABLE` | C0.4 | 29 |
| ✅ | C4 | `just portable`: wasm32 check of every portable crate, in CI; core declares tokio (sync only) and fastrand (no default features) itself so a check of core alone sees no runtime or global RNG; also update the justfile `boundaries` comment to mention the portable rules (C3) | S | C3 | `justfile`, `rust-toolchain.toml`, `ci.yml` | CI job green. **2026-12-09:** `just portable` runs `cargo clippy --target wasm32-unknown-unknown -D warnings` on core, store and rich-text (`xtask check-portable-targets`); core declares tokio (sync) and fastrand (no default features) itself; the CI job is written; it goes green on the first push | C0.5 | 28 |
| ✅ | C5 | Strict lints in portable crates (no unwrap, expect, unchecked indexing or panic outside tests) | S | C3 | portable crates' `Cargo.toml` lints | Clippy green. **2026-12-09:** the four lints are `forbid` (a source `allow` is a hard error) in core, store and rich-text; `check-boundaries` requires forbid and refuses lowering them (`restriction` below deny, a local allow or warn at their priority or above); rich-text's bad positions now change nothing instead of falling back to 0; 189 client and 83 xtask tests | C0.6 | 28 |
| ✅ | C6 | A monotonic millisecond time type instead of `Instant` in the `Backend` trait; includes `MockBackend`'s private wall clock (`client/core/src/mock_backend/clock.rs`: an `Option<Instant>` origin plus the host wall-clock source `init_mock` supplies) | S | C1, C4, C5 | `client/core` types | Portable crates name no `Instant`. **2026-12-09:** `kizuna_client_core::time::Moment` (whole ms on the host's monotonic clock, `Copy`, ordered, saturating operators, no clock read) in the `Backend` trait and `MockBackend`; `HostClock` in host-native converts at the edge; `backend.rs` split into `backend/`; `check-boundaries` refuses `Instant` even as a type; 281 tests (272 before). The engine (C13) takes `Moment` | C3.1 | 27 |
| ✅ | C7 | `ApiError { code, message, retry_after, error_id }` and `Refusal` | S | C6 | `client/core` types | Server error codes survive to the client; tests. **2026-12-09:** `BackendError` = `Api(ApiError)` | `Refused(Refusal)` | `NotUnderstood`; `ApiError { code: ServerCode, message, retry_after, error_id }` with the envelope contract's own `ErrorCode` (no copy) and `ServerCode::Unknown(raw)` keeping any code the contract doesn't name; one mapping function (`host-native/src/wire_error.rs`, moves to `client/protocol` in C12); the mock answers with the server's codes and an error id; 287 tests (281 before). Screens still show `message()`: words by code and the retry policy are C17 | C3.7a | 26 |
| ✅ | C8 🔍 | Typed IDs (`Id<T>`, 16 bytes), parsed once at the edge; also split `client/store/src/message_store.rs` (851 lines) and its tests (653) to about 500 lines or fewer | M | C7, C2 | `client/core`, `client/store` | No `unwrap_or_default` on IDs; tests. **2026-12-09:** `Id<T>` (16 bytes, typed by marker: `WorkspaceId`, `ChannelId`, `CategoryId`, `MessageId`, `PersonId`, `DeviceSessionId`; no `Default`) parsed only at the edge (`from_wire`, `from_wire_optional`, `parse`); a bad id fails the reply as `NotUnderstood`, skips a push, ends a Welcome as Lost, and is logged; `ChannelHead.workspace_id` optional (DMs); the Sample sends as the mock's person; `message_store.rs` split into `window`, `outbox` and tests by topic; 315 tests; reviewed, 3 should-fix fixed. `live_backend.rs` (1,280 lines) is split in C10 | C3.6 | 25 |
| ✅ | C9 🔍 | The connection as a sans-IO state machine, with fake-clock tests for backoff, heartbeats, outbox and resend (session resume belongs to O1/C5.1). *Done 2026-12-10 (reviewed; 45 protocol tests, 30 fake-clock; mutation-checked; wasm32 clean). Seven questionable old behaviours kept for same behaviour, logged as F-C9.* | M | C12, C6 | `client/protocol/src/connection*` | Pure; wasm32 green; new tests green | C3.2 | 11 |
| ✅ | C10 🔍 | The socket thread drives `Connection`; `LiveBackend` becomes driver + `Connection`. *Done 2026-12-10 (37d29a2, reviewed): `conn.rs` deleted, thin `driver.rs` + `socket.rs`; writes and close now time-limited (`Connection::write_limit`, `GOODBYE_TIMEOUT`); both `Hello`s via `wire::hello`; 215 tests, real-socket tests 3× green; timing notes in F-C9.* | M | C9 | `client/host-native` socket driver | All real-socket tests green, unchanged **From C9 review (2026-12-10):** switch both `Hello` callers to protocol's `wire::hello(&ClientInfo, token)` and delete host-native's `gateway::hello` (callers: `live_backend/conn.rs:343` and the handshake probe `gateway.rs:119`); log `Output::Warn`. | C3.3 | 9 |
| ⬜ | C11 | A bounded queue from the socket thread to the engine; overflow resyncs | S | C10 | `client/host-native` | Burst test ends in a resync, nothing lost **From C9 review:** the `Connection` outbox and `in_flight` are unbounded (as before), and `waiting()` scans the whole outbox per send (quadratic); bound them here. | C3.4 | 7 |
| ✅ | C12 🔍 | Commands and wire mapping in one file per context, in the new `client/protocol` (the ~600 lines of `wire()` and the reply decoder are already plain functions); `Command` and `Reply` split by context | M | C1, C7, C8 | `client/protocol` (new): `src/wire/*`; `live_backend` calls into it | Adding a command touches one context file, the engine and the mock. **2026-12-09:** `client/protocol` (portable): `wire/{identity,directory,conversation,messaging,gateway}.rs`, C7's `api_error` and C8's id helpers moved in; core's `Command`/`Reply` split per context (`backend/command/*.rs`); host-native `live_backend.rs` 1,280 → 326 lines. Review: behaviour identical line by line; fixes made the matches exhaustive again. In practice a command touches core's `command/<ctx>.rs`, protocol's `wire/<ctx>.rs` and its test, the mock's `serve_<ctx>` and engine `requests.rs` (core can't depend on protocol: the mock lives in core); see "How to add a command" in protocol's crate docs. 348 tests | C3.5 | 23 |
| ✅ | C13 | Engine skeleton: intents in, `poll(now)`, effects and changed topics out, a revision per topic | M | C2, C6, C7, C8 | `client/engine` (new) | Unit tests: each intent marks exactly its topics. **2026-12-09:** `client/engine` (`kizuna-client-engine`, portable): `Engine::new(backend, Mode)`, `handle(Intent, now)`, `poll(now) -> Update { topics, effects, notices, next_wake }`; topics `Connection`, `SlowDown`, `Outbox`, `Account`, `People`, `Workspaces`, `Channels(ws)`, `Subscriptions`, `Messages(ch)`, `Head(ch)`, each marked only on a visible change, with an only-growing `Revision`; effects as plain data; commands named only in `requests.rs`; 30 tests (each intent and event asserts its exact topics). Session still drives the app and duplicates some logic until C14 | C1.2a, C2.1 | 23 |
| ✅ | C14 🔍 | The engine takes Session's logic: apply, settle, subscribe, optimistic send, retry, sign-in and sign-out; moves `nonce_matches` (`client/host-native/src/sign_in/mod.rs`) into the engine and settles PKCE (C0.3: today `ring` + `getrandom` in host-native's loopback flow; `authorization_url` and the query codec are in core) | M | C12, C13 | `client/engine`, `client/session` | Engine compiles for wasm32; no GPUI type. **From C13 (2026-12-09):** delete `Session`'s copies of what the engine now holds (status announcements, `settle_stores`, `forget_workspaces`, `sync_me`, `seconds()`, "Slow down"); add a preferences topic and a sessions-list topic; the host supplies `base_url`, the vault and the identity host when it runs effects **2026-12-10:** the engine owns the Backend, stores and account: events, settle, subscribe, announcements, "Slow down", optimistic send and retry, sign-in/out, `Topic::Sessions` and `Topic::Preferences`, an intent for every command (no `Intent::Send`), `is_waiting(id)`. PKCE: the host passes 96 bytes of entropy (`[[u8; 32]; 3]`), `SignInSecrets` derives verifier/state/nonce, S256 via `sha2`; `ring` gone from host-native. Session (lib.rs 1,239 → 347 lines) drives the engine from GPUI and runs its effects through `Host`. One `SessionEvent` per changed topic per poll. Review: behaviour and security identical; fixes in. 344 tests | C1.2b | 21 |
| ✅ | C15 | Session's tests become plain-Rust engine tests with a fake clock | S | C14 | `client/engine/tests` | Run with no window; coverage not lower. **2026-12-10:** one integration binary `client/engine/tests/engine/` with `support/{host,wire,commands}` (`Host` is the fake clock); Session's behaviour tests moved to `simulated/`; Session keeps 9 GPUI wiring tests and 5 plain ones; every old test mapped, none dropped. Engine 51 → 68 tests | C1.4 | 19 |
| ✅ | C16 🔍 | The GPUI binding: thin `session`, one small entity per topic, and a render-count test harness; also fix the rustdoc link to `screen_state` in `client/session/src/lib.rs` (both a function and a module, so `cargo doc` fails); `lib.rs` is 1,279 lines after C33, and `attach_live` is a natural cut for the live wiring. *Done 2026-12-10 (9cd98dd, reviewed): `Watch` per topic, `observe_topic`, `Feed` (+`new_timed` for countdowns), `RenderCounts`; `lib.rs` 330 lines; exact render maps (message → pane+root; profile → author+root; RTT → status+root; countdown once per shown second); 107 tests; rustdoc clean. Comparison numbers against filtered events come with T5.* | M | C14, C15 | `client/session` | `session` ≤ 400 lines; binding tests green | C1.3, C2.2, C2.4 | 18 |
| ✅ | C17 | One retry policy in the engine, by error code. *Done 2026-12-10 (reviewed 3 rounds): one retry policy by error code and a retry kind per command (`kinds.rs`: keyed, read-only, latest-wins, not retried); INTERNAL only for keyed/read-only; named waits believed (floored for UNAVAILABLE/INTERNAL), `HOLD_MAX` 30 s; one queue per class (sends / the rest), oldest first, one at a time; "Slow down" once per episode and only for sends; per-channel send order; superseded preference changes carried and answered with their carrier's outcome; stale `SignedOut` dropped in host-native; revoked sessions stay hidden. 240 tests. In-flight commands under a new token → F-C17.* | S | C14 | `client/engine` | Conformance tests per code **From C14 review (2026-12-10):** a late `SignedOut` from the previous connection landing in the same poll as `SignedIn` would forget the new account (the guard only checks `account.is_none()`; old behaviour, now in the engine); a revoke made while a sessions fetch is in flight can briefly bring the revoked row back until the push removes it; retry still rebuilds `SendMessage` in the store (the one exception to "commands only in `requests.rs`") | C3.7b | 5 |
| ✅ | C18 | Delete `HybridBackend`. *Done 2026-12-10: `hybrid_backend.rs` and its tests are gone; with a server configured `init_live` runs `LiveBackend` alone, and without one the app runs on `MockBackend` (Sample). Protocol's `wire::on_server` went with it (owner, at the device switch). Two edges no engine path reaches now differ: Developer → "Hit the rate limit" on a live app answers Unchanged, and a resend of an id that never failed goes to the connection. docs/01 §6.1, §9.1, §11 and docs/02 §3.3, §9.3, §15.1 updated. 166 tests on core, protocol, host-native and session (host-native and session run 3 times, no failures)* | S | C16 | `client/host-native` (`src/hybrid_backend.rs`) | Deleted | C3.8 | 5 |
| 🚧 | C19 | The whole catalog for identity and directory, by hand; then decide whether a generator pays off for the rest | M | C12, C14, T4, C32 | `wire/identity.rs`, `wire/directory.rs`, their engine modules | Every entry has a path and a test; generator decision in the plan | C3.9, V0.7c | 18 |
| ⬜ | C20 | The whole catalog for access: requests, replies, events into the stores, conformance tests | M | C19 | `wire/access*.rs`, its engine module | Every entry has a path and a test | C3.9 (10.1–10.2) | 8 |
| ⬜ | C21 | The whole catalog for conversation: requests, replies, events into the stores, conformance tests | M | C19 | `wire/conversation*.rs`, its engine module | Every entry has a path and a test | C3.9 (5.x, 9.x) | 16 |
| ⬜ | C22 | The whole catalog for messaging: requests, replies, events into the stores, conformance tests | M | C19 | `wire/messaging*.rs`, its engine module | Every entry has a path and a test | C3.9 (6.x, 7.x, 8.2) | 16 |
| ⬜ | C23 | The whole catalog for readstate: requests, replies, events into the stores, conformance tests | M | C19 | `wire/readstate*.rs`, its engine module | Every entry has a path and a test | C3.9 (8.3, 13.x) | 14 |
| ⬜ | C24 | The whole catalog for media: requests, replies, events into the stores, conformance tests | M | C19 | `wire/media*.rs`, its engine module | Every entry has a path and a test | C3.9 (11.x) | 14 |
| ⬜ | C25 | The whole catalog for audit and compliance: requests, replies, events into the stores, conformance tests | M | C19 | `wire/audit*.rs`, its engine module | Every entry has a path and a test | C3.9 (3.5, 10.5, 14.x) | 4 |
| ✅ | C30 | `client/view` skeleton and the view-model conventions (plain data, `Send`, a visible window, never a whole store) | S | C3, C13 | `client/view` (new) | Portable; wasm32 green. **2026-12-09:** `kizuna-client-view` (6th portable crate, wasm32 clean); conventions and a first channel-list view model with rule tests; 17 tests | — | 15 |
| ⬜ | C31 | Rich message bodies (`Body.rich`) parsed off the main thread into the view model's render form (added 2026-12-08, found by A1) | S | C22, C30 | `client/engine` (messaging), `client/view` | Parse happens off the main thread; tests | — | 12 |
| ⬜ | C32 | A conformance harness: the same scenarios run against `MockBackend` and against a real local server (as the server's own integration tests run it, in CI too); where they disagree, the server is the spec and the mock is fixed (added 2026-12-08, found by A4: no such suite exists yet) | M | C12 | `client/conformance` (new) | One scenario per existing command passes on both | — | 20 |

## K. Kit v2

The port audit is [docs/design/kit-v2-port-audit.md](design/kit-v2-port-audit.md) (K0). Every port carries its behaviour tests into `client/ui-kit/tests` with small fixture views, so no port waits on the Gallery.

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | K0 | Port audit: each v1 kit module marked port (proven internals) or rebuild, and what changes to fit the kit rules | S (no build) | — | CLIENT-WORK.md (audit table) | Audit table in the plan | K0 | 26 |
| ✅ | K1 | Kit v2 crate: theme generated from tokens v2 for all three identities (Matsuri the default) × four themes × two densities, switchable at run time, motion tokens on `Theme`, shadows once per theme; also the fonts of all three identities, typography, responsive size classes, the `Icon` enum and `Tone` (per K0) | M | P5, P3, D7, D11, D12, D13 | `client/ui-kit` (new crate), `ui-kit/src/{fonts,typography,responsive,tokens}` | Theme snapshot test; contrast green; switching identity redraws once and changes no layout code. **2026-12-09:** `client/ui-kit` (`kizuna-ui-kit`): 24 themes (3 identities × 4 themes × 2 densities) generated from `design-tokens.json` by a test-run generator that fails on any drift or any JSON section it neither reads nor skips with a reason; `Arc<Theme>` behind `cx.theme()`, one redraw per real change; fonts per identity registered lazily (every requested weight is bundled); motion groups zeroable for tests; identity data crate-private (public names listed for T1); 43 tests; reviewed, 2 must-fix and 5 should-fix fixed. Needs `log` (F-C2) | K1 | 27 |
| ✅ | K2 🔍 | Foundation: the press core ported, shared traits, prelude, builders that read the theme, the state order pinned by tests | M | K1, K0 | `ui-kit/src/{press,traits,prelude}` | Tests green. **2026-12-09:** `traits.rs` (Disableable, Clickable, Selectable, Toggleable with three-state `ToggleState`, Sizable with one `Size`); `press/` ported from v1 (the one holder of focus, disabled, busy, selected and toggle; `wire` reads `cx.theme()`); the §10.1 state order as data, pinned in all 12 identity×theme pairs; pressed while Space/Enter is held; a focused control keeps its Tab place when disabled; the press core owns the one a11y slot; busy keeps hover, never shows pressed, arrow cursor (docs/04 §10.2, lead's decision); the prelude carries no state types; 76 tests; reviewed, 1 must-fix and 6 should-fix fixed | K2 | 25 |
| ✅ | K3 | Gallery v2 and the component registry (a missing component fails a test), with an identity, theme and density switch | S | K2 | `client/ui-gallery` (new), `ui-kit/src/registry.rs` | Gallery runs; registry test. **2026-12-09:** `client/ui-gallery` (`just gallery`): pages Foundation (the state order and the press specimen), Theme (83 colour roles, tones, the type ramp, space, radii, corners, elevations), Registry and one page per component; switches for identity, theme (system/light/dark/both high contrast), density and text size 90–130 %; `registry.rs` (`Component` trait, `COMPONENTS`, a source scan test fails on an unregistered component); 91 tests (kit 80, Gallery 11), every page drawn headlessly in all 24 combinations. The press specimen (status Fixture) stands in for buttons and segmented controls until K12/K13 | K8 | 23 |
| ✅ | K4 🔍 | Motion: retargetable springs, `Presence`, caller-owned transition state, reduce-motion rules, loops as SVG transforms or `with_max_fps`; start from a copy of gpui-base 0.13's motion module (A3), adapted to docs/04 §7 (caller-owned state for springs and `Presence` too, the reduced fade, `duration-reduced`, cost classes); this first copy sets up `ui-kit/src/vendored/` with the Apache-2.0 licence and NOTICE | M | K1, D4, R2 | `ui-kit/src/motion/`, `ui-kit/src/vendored/` | Double toggle doesn't jump; loop render-count test. **From K1's review (2026-12-09):** with motion zeroed, loop, pulse and spin periods and `delay-toast` are 0: treat a zero period as static (like reduce motion), never divide by it or schedule endless frames. **2026-12-09:** `motion/` (caller-owned springs, `Presence` and transitions, loops, `MomentPlayer`, an owner-keyed cost budget with `Cost::Rides`) and `vendored/motion/` (gpui-base 0.13, Apache-2.0, NOTICE); a zero period is static; review fixes in (Sumi's bell tick is linear, the send nudge, `icon-send-alpha` token, the burst's `max_fps` cap reads the spin cap for now); 175 kit tests | K3 | 22 |
| ✅ | K5 | Port focus and F6 regions, accessibility preferences, the shortcut registry | M | K2 | `ui-kit/src/{focus,a11y,shortcuts}` | Ported tests green; its behaviour tests moved from the v1 Gallery into `client/ui-kit/tests` with small fixture views. **2026-12-09:** `focus/` (roving lists and type-ahead on the `delay-type-ahead` token, F6 regions that reach a collapsed pane, modal trap and focus return, focus names), `a11y/` (one owner of where each setting comes from: OS or yours; reduce motion, increase contrast, text size ⌘+ ⌘− ⌘0; macOS settings read through AppKit only when the app opts in; the tree snapshot), `shortcuts/` (registry, rebinding, conflicts, labels per OS); v1's Gallery behaviour tests moved to `client/ui-kit/tests` on a headless fixture; kit 112 tests. Windows and Linux read only text size from the OS so far (F-K5) | K4 | 22 |
| ✅ | K6 🔍 | Port the overlay stack (layers, placement, focus in and out) onto `Presence` | M | K4, K5 | `ui-kit/src/overlay/` | Ported tests green; its behaviour tests moved from the v1 Gallery into `client/ui-kit/tests` with small fixture views **2026-12-10:** `overlay/{mod,stack,place,shown,layer,slot,fixture}.rs`: `Exit` became `Shown` on `Presence` (entering phase; reduce motion keeps the fade); `Layer` owns the panel wrapper (Esc, the modal trap, Tab past a non-modal's end closes it, the scroll lock); `Slot::new(fallback)`. Review fixes in: focus returns to the trigger only if it was inside the overlay or nowhere, and never to a trigger not drawn; dialogs are marked modal through `press::modal` (the one `a11y_slot`); F6 in a non-modal closes it and goes on to the next region; the wheel reaches the window during the exit fade; `choreography::modal_scrim`. `FocusReturn::restore` skips a handle not drawn last frame. 349 tests in kit, gallery and xtask | K4 | 20 |
| ✅ | K7 🔍 | Port the virtual list onto `list()` with `splice`, `remeasure_items` and height estimates; the scrollbar comes with it | M | K2, K4, K5 | `ui-kit/src/virtual_list/`, `ui-kit/src/scroll/` | Ported tests green; its behaviour tests moved from the v1 Gallery into `client/ui-kit/tests` with small fixture views **2026-12-10:** `virtual_list/` (on GPUI `list()` with splice and remeasure) and `scroll/` (one bar for scroll panes and lists, `ContainScroll`). Unmeasured rows count at the mean height of the rows drawn, hinted in the same frame (`hints.rs` says what costs what); fades keyed by loaded index; newer rows loaded below the reader pin the view; your own sends and arrivals fade in at the bottom (§7.3 rows 25, 30); glide to newest within two screens, else jump; `jump()`, `JumpChanged`, `jump_to_latest()` for K17's pill. New token `list_overdraw` (800 px). 293 kit tests | K4 | 20 |
| ✅ | K8a 🔍 | Port the text editor's core (editing, selection, IME, commands) and the clipboard | M | K5 | `ui-kit/src/text_editor/` (core), `clipboard` | Ported tests green; IME checked on macOS. **2026-12-09:** `text_editor/` (13 modules) and `clipboard.rs`; field states through `press/field.rs` (`wire_field`, sharing `wire_disabled`/`a11y_slot`); review fixes in (Tab propagates to `FocusNext` so modals trap it; a field disabled mid-composition drops it and takes no input; secret fields hand their text to no one; code faces never bold). Inline code stays body size (GPUI 0.3.16 `TextRun` has no size). Seams for K8b: `apply`, `enter`/`indent`/`vertical`, `run_command`, `commands::available`, `caret_bounds`. 207 kit tests. **Owner check pending:** the macOS IME list (Kotoeri, Pinyin, Korean, press-and-hold, emoji picker, dictation, secret field, VoiceOver) when a build runs | K4 | 19 |
| ⬜ | K8b 🔍 | Port the editor's menus, selection toolbar and link dialog onto the v2 overlays and menus (K0: they are tangled with the overlay stack) | M | K8a, K6, K15 | `ui-kit/src/text_editor/{menus,link}` | Ported tests green; its behaviour tests in `client/ui-kit/tests` | K4 | 8 |
| ✅ | K9 | Port the pane arrangement and splitters, and the pane header | S | K2, K4, K5 | `ui-kit/src/shell/` | Ported tests green; its behaviour tests moved from the v1 Gallery into `client/ui-kit/tests` with small fixture views. **2026-12-10:** `shell/{arrange,motion,pane,splitter,header}.rs`: `arrange` per window class on layout tokens; `PaneMotion` on K4 springs, frames only in the `Pane` view; the splitter by pointer, arrows, Home/End and Enter, with a Splitter role and value; `pane_header`; shell shortcuts (⌘⇧D, ⌘.) registered in the kit's `init`; `Pane::new` takes a fallback focus, a closing pane gives focus to it, and a pane over the main pane leaves through `focus::leave_keys`. New token `splitter_collapse_fraction` (0.5). 19 tests | K4 | 15 |
| ✅ | K10 | Icons and their micro-animations (SVG transforms): one icon library (Phosphor) behind the `Icon` enum, its weight chosen by the identity (Matsuri duotone, Washi regular, Sumi light; fill for active states). *Done 2026-12-10 (a98c4fd): 260 icon files, `kit_icons.py --check`; 439 tests. Rule found: a cached view that re-renders re-renders every cached view inside it (GPUI 0.3.16), so views above a moving icon stay thin and uncached and heavy content sits in cached views beside it (docs/04 §8.7) — applies to K14 sidebar, K16 header and K17 composer regions.* | S | K3, K4, D5, T1, T2, D12, D13 | `ui-kit/src/icon/` | Gallery page; render-count test | K5 | 20 |
| ✅ | K11 | Text, headings, dividers, cards, panels, page body, scroll area. *Done 2026-12-10 (98a9aa4): 8 Gallery pages with a11y baselines; 453 tests; scrollbar now lists its lines (part of F-T2). Left for later tasks: icons on toned text and panels, callout (K19), tooltips on truncated text (K16), "Coming soon" tag on choice cards (K18), a horizontal scrollbar.* | M | K3, D8, T1, T2 | `ui-kit/src/{text,heading,layout,card,scroll}` | Gallery pages, accessibility, shots | K5 | 21 |
| ✅ | K12 | Buttons, icon buttons, links, toolbar. *Done 2026-12-10: five button styles, icon buttons (sizes, send, loading with delayed spinner), joined groups, inline/standalone/external links, toolbar (one Tab stop, roving arrows; disabled tools reachable but inert) and action bar; 477 tests; a11y baselines. Contrast decided the soft-button and toggled-hover fills (docs/04 §10.3). The Gallery's focus walk now counts a composite widget (toolbar, tabs, menu, radio group, list box, grid, tree) as one Tab stop — K13 and K15 rely on it. Fixes F-T2's double name on the press specimen.* | S | K10, K11 | `ui-kit/src/{button,link,toolbar}` | Gallery pages, accessibility, shots | K5 | 19 |
| ✅ | K13 | Checkbox, switch, radio, tabs, segmented control (springs that can be interrupted). *Done 2026-12-10 (a9216ec): checkbox (with mixed), switch (spring knob that reverses mid-way), radio group, segmented control (gliding plate), tabs (gliding bar); all sets one Tab stop with roving arrows, unavailable options reachable but not chosen; off-switch hover replaces the track fill (contrast); 527 tests; six a11y baselines.* | S | K12, K4 | `ui-kit/src/choice/` | Gallery pages, accessibility, shots | K5 | 17 |
| ✅ | K14 | Text field, form field, hints, rules, setting row. *Done 2026-12-10 (7ae808c): text field (single line, search with clear, secret with show), copy field, form field (label/hint/error from the editor; error is a `Role::Alert`), rules checklist, field trigger, setting row (locked rows disable their own control); 509 tests; six a11y baselines. Gallery colour pairs split into `pairs/<area>.rs` + `pairs::declared()`.* | S | K8a, K12 | `ui-kit/src/form/` | Gallery pages, accessibility, shots **From K8a review (2026-12-09):** the editor shows an error by its red edge and `aria_description` only; K14 draws the error line (v1 used `Role::Alert`), and inline code still lacks its `radius-xs` chip and `space-1` padding (GPUI 0.3.16 `TextRun` has no size or padding; split shaping is later work) | K5 | 17 |
| ✅ | K15 | Menus, list box, select. *Done 2026-12-10 (83b45a4): menu (dropdown, context menu, submenus; one Tab stop with roving focus, wrap, Home/End, type-ahead, disabled items readable; choosing closes every menu then runs; Tab or Shift-Tab closes every menu and moves on from the trigger), list box (focus stays on the list, current row is the active descendant), select ("Label: value", its list takes focus while open, since GPUI 0.3.16 announces an active descendant only under the focused node). Press core gets `popup()`/`expanded()` (heard collapsed or expanded; `aria-haspopup` not expressible, F-T2); `Layer::within_overlay` for submenus. A destructive row stays `bg-hover` when pressed (contrast). Fixed on the way: leaving a menu by Tab stepped onto a row that was going away. 539 tests (12 new); a11y baselines for Menu, List box, Select. Submenu safe triangle deferred to K16.* | S | K6, K12 | `ui-kit/src/menu/` | Gallery pages, accessibility, shots | K5 | 17 |
| 🚧 | K16 | Popover, tooltip, dialog, sheet, toast | M | K6, K12 | `ui-kit/src/overlay/{popover,tooltip,dialog,sheet,toast}` | Gallery pages, accessibility, shots **From K6 review (2026-12-09):** add `Place` variants for sheets (from the bottom in compact windows) and toasts (bottom corner, `space-4` window margin); `Place` defaults to `Centred`, which would put a toast mid-window. Check tooltips over their trigger don't flicker (the layer's wrapper blocks the mouse). A popover overflowing by ≤ its travel may flip mid-entrance (GPUI re-decides each frame). **From K9:** a truncated pane-header subtitle shows the full topic in a tooltip. **From K12:** icon buttons and disabled buttons show name, shortcut and the reason something is off. **From K15:** submenu safe triangle (the pointer crossing other rows on its way into an open submenu keeps it open) | K5 | 18 |
| 🚧 | K17 | List item, nav item, section header, unread dot and pill | S | K7, K12 | `ui-kit/src/list_item/` | Gallery pages, accessibility, shots **From K7 (2026-12-09):** the list draws its own hover and keyboard-place fill on the row plate; row fills (mention, pending) layer over it. The jump pill uses the list's `jump()`, `JumpChanged` and `jump_to_latest()` | K5 | 17 |
| 🚧 | K18 | Avatar, avatar stack, presence, badges, chips, reaction chip (status triplets, person hues), tile and avatar button | S | K11, D1 | `ui-kit/src/{avatar,badge,chip}` | Gallery pages, accessibility, shots | K5, K6 | 17 |
| ⬜ | K19 | Banner, callout, empty and error states, skeleton, spinner (SVG), progress, the screen-state frame | S | K11, K4 | `ui-kit/src/status/` | Gallery pages, accessibility, shots. **From K5 (2026-12-09):** live regions (announcements) come here, routed through the press core's one `a11y_synthetic_children` slot or a kit helper beside it (T1 rule 6) | K5 | 17 |
| ⬜ | K20 🔍 | Emoji: the renderer (static and animated, per R1) and the picker | M | R1, D6, K7, K16 | `ui-kit/src/emoji/` | Frame time with 50 visible within budget; Gallery | K5 | 12 |
| ⬜ | K21 | Copied and rebuilt widgets (A3: no gpui-component dependency): the data table on our virtual list (virtualised rows and columns, sort, resize, keyboard, Grid/Row/Cell roles, cell labels required) and the calendar and time field from gpui-base's logic, copied with its notice, with a visible, announced keyboard cursor, a grid role and localised names | M | A3, K4, K7, K15, K16 | `ui-kit/src/{table,calendar}`, `ui-kit/src/vendored/` | Gallery pages; 100,000-row table within §7.4's frame budget; a date picked by keyboard alone; the accessibility tree shows the grid, rows, cells and the calendar's cursor | G2, G3 | 3 |
| ⬜ | K23 | The shortcut sheet (⌘/), on the v2 overlays and the shortcut registry (K0: no task had it) | S | K5, K16 | `ui-kit/src/shortcut_sheet/` | Gallery page, accessibility, shots | K5 | 6 |
| ⬜ | K22 | Images: decoded and scaled down off the main thread, cached by size, freed from the atlas when they leave (GPUI decodes at full size) (added 2026-12-08, found by A1) | S | K3, K4 | `ui-kit/src/media/` | Memory test: scrolling 1,000 images keeps the atlas bounded; Gallery | — | 12 |

## T. Gates

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ✅ | T0 | Keep `contracts/catalog.toml` checked after P5 archived v1's ledger test: `cargo xtask check-catalog` (unique names, references resolve, slice order, no dead entries), in `just check` and CI | S | P5 | `xtask/src/catalog.rs`, `xtask` main, `justfile`, `.github/workflows/ci.yml` | Probe violations fail; the catalog passes | V0.2 | 17 |
| ✅ | T1 | v2 bans: no raw sizes, colours or durations, no `with_animation` outside the kit; v2 files ≤ 500 lines (gpui-component and gpui-base are banned everywhere by `deny.toml`, A3) | S | P5, C3 | `xtask/src/boundaries.rs` | Probe violations fail. **From K1's review (2026-12-09):** also refuse naming `Identity` (and the kit's raw token data) outside Settings → Appearance and the Gallery, so no screen can branch on the active identity; generated token data files (`client/ui-kit/src/tokens/generated/`) are the one named exception to the 500-line rule. **2026-12-09:** `xtask/src/boundaries/v2.rs` (reusing the source scanner): 7 rules on the listed v2 crates (`V2_CRATES`): raw values (colour constructors, raw px/rems/durations, GPUI preset sizes), animation outside the kit, files ≤ 500 lines, naming the active identity (allowed in the token layer, the Gallery and Settings → Appearance), cached theme values in fields, the press core's a11y slot, kit state types outside the kit; one allow-list with a reason per entry (empty; stale entries fail); 21 new tests (106 in xtask). Known gaps documented: numbers through a `const`/variable, `.into()` on a literal, `.opacity(x)` | V1.8 | 22 |
| ✅ | T2 | `just shots` and headless accessibility checks (every tab stop named, roles, contrast) on the v2 Gallery; real-window snapshots stay owner-run | S | K3, K5 | `ui-gallery/tests/shots`, accessibility snapshots | Baselines accepted. **From K3 (2026-12-09):** port v1's accessibility inspector here (the K0 audit gave it to K3; it needs K5's `a11y::Snapshot`) **2026-12-10:** headless checks over every `COMPONENTS` entry × identity × theme: a11y problems, roles (composites such as Splitter and List may be one Tab stop), one tree per identity across its themes, text snapshots in `ui-gallery/tests/a11y/` (`KIZUNA_UPDATE_A11Y`, `just a11y-accept`); a Tab walk with every stop named; contrast: each component declares its pairs (`tests/support/pairs.rs`), checked against the report, and every painted fill and edge read from the frame must be declared (glyph colours are declared: the headless text system paints none). v1's inspector ported onto `a11y::Snapshot` (⌘⌥I). `just shots` (headless Metal, owner-run) with pixel diffs. Two new checked pairs in `palette_model.py` (pressed fill on raised; the field's error edge), all pass. Real-window snapshots wait for the v2 app (docs/04 §11.4). Gaps it found are F-T2 | V1.8 | 22 |
| ✅ | T3 | `just bench-list` on the v2 virtual list. *Done 2026-12-10 (312e64c, 9971be3; fix reviewed): v1's script unchanged; 3 quiet runs median 0.56–0.57 / p99 0.78–0.88 / max 1.23–1.48 ms against v1's 0.71 / 1.13 / 1.49. Fix: unmeasured rows are re-hinted only once the reader has been still for `delay-list-settle` (67 ms, kept under zeroed motion), never mid-flick; the frame after a page load fell from 1.4–1.7 to ~0.5 ms. Run C's flick max was 1.48 ms, inside the floor by 0.01 — watch it.* | S | K7 | `ui-gallery/benches` | Under v1's floor | V1.8 | 18 |
| ✅ | T4 | `just ledger` becomes catalog coverage: every entry has a client path; every inventory item has a v2 screen or a phase. Also from T0: whether derived values, local state, commands, queries and endpoints are used (24 derived and 11 local entries have no reader without the client); a way to mark HTTP-only commands (e.g. `identity.sign_out`) so done slices can require contract consts; and run `check-catalog` in CI when only `ROADMAP.md` changes (ci.yml ignores `**.md`) | S | C12, T0 | `xtask` ledger check, `contracts/catalog.toml` reader | Check runs and lists gaps. **2026-12-10:** `cargo xtask ledger` (`xtask/src/ledger*`): client paths from the shipped code of `client/*`, `features/*` and `apps/kizuna-desktop` (a contract const it names, with its crate, or a contract function built on it; `http` paths likewise; entities, derived values and local state by a doc tag ``the catalog's `X` ``), unread derived values and local state, inventory items without a v2 phase (`docs/design/inventory-v2.toml`, per v1 screen, `[[item]]` overrides). Lists gaps, fails only on broken data (unscannable file, stale tag, bad phase). First run: entity 8/51, derived 0/29, command 11/94, event 9/78, query 7/51, endpoint 8/13, local 0/14; 24 derived and 11 local read by nothing; 146 of 151 items phased. `check-catalog` rule 6: done slices' commands, queries and events are contract consts; `http = "/path"` marks an HTTP-only command (`identity.sign_out`) and gives 12 endpoints their path, each a contract const. The Catalog workflow runs `check-catalog` on ROADMAP-only changes. `identity.oidc_callback` has no `http` path and stays listed: the desktop app serves the callback itself (`CALLBACK_PATH` in client/core), and moving it into the identity contract is a later contract decision. `directory::invites::preview_url` now builds on `PREVIEW_PATH`. Phases are a draft to confirm at V0.3; judgement calls: `onboarding.username` → V4.12 (not V2.1), `settings.profile` → V4.4, `messaging.header` → V2.2, `overlays.emoji` → V3.2, `overlays.confirm` → V4.5. Retention, legal holds, eDiscovery, integrations and the consents part of Privacy have no step and stay listed (nothing is dropped: the plan needs steps for them) | V1.8 | 19 |
| ⬜ | T5 | `just bench-app` on v2: cached frames, a full redraw, render counts, the `profiler` feature. **From C16 review (2026-12-10):** also measure C16's one-entity-per-topic binding against events filtered by topic, and write both numbers into ADR 038 (closes C2.2) | S | S2, C16 | `apps/kizuna-desktop/benches` | Under v1's floor | V1.8 | 8 |
| ⬜ | T6 | CI runs every v2 gate. **From T3 (2026-12-10):** a busy machine pushes the bench's max far over v1's floor (1.7–37 ms) and can even break the 8 ms budget, so CI keeps `KIZUNA_BENCH_FLOOR=off` and judges the floor only on owner runs. **From T4 (2026-12-10):** `just ledger` joins `just check` and CI here (it lists gaps and fails only on broken data) | S | T1, T2, T3, T4, C4 | `.github/workflows/ci.yml` | CI green | V1.8 | 17 |

## S. App and screens (live)

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ⬜ | S1 🔍 | App v2: window; launch and keychain restore, server picker, sign-in through the browser (ported); updates, logging, licences; the identity and light/dark/system switch in the app menu until Settings (S17); pass `Prefs::app()` to `init_live` (`None` silently turns the sign-out wipe off) and decide whether signing out of the mock session wipes `Prefs::account` as v1 did; every screen acts on how a failure shows (`kizuna_client_engine::retry::Shown`, C17): `SignIn` takes the person to sign in, `TryAgain` and `SlowDown` offer Retry (with the error id; the countdown for `SlowDown`), `Invalid` shows the words beside what was typed, and `NotAllowed`, `NotFound` and `Conflict` show the words with no Retry | M | C16, K12, K14, K16, K19, T6, K13, K15, K17, K18 | `apps/kizuna-desktop` (new) | Signs in against kizuna-dev; launch tests green. **From K5 (2026-12-09):** GPUI sends keys only to the root when nothing has focus, so every window focuses its root view (or a first control) when it opens; give the kit one helper for it | V2.1 | 16 |
| ⬜ | S2 🔍 | The shell as cached regions (rail, sidebar, header, main, right panel, status bar), splitters, F6, adaptive layout; live workspaces and channels | M | S1, K9, K17, K18, K11 | `apps/kizuna-desktop/src/shell/` | Render-count: a connection update redraws only the status bar | V2.2 | 14 |
| ⬜ | S3 | Channel view models: rows, grouping, day and new-messages dividers, labels, accessibility text | M | C30, C21, C22, C31 | `client/view/src/channel/` | Plain-Rust tests | V3 | 14 |
| ⬜ | S4 🔍 | The message list, live: history, grouping, dividers, the jump pill, replies, mentions, reactions, edits, tombstones, attachments, code, typing, read state | M | S2, S3, K7, K18, T3, C23, C24, K22 | `features/messaging` (new) | Every row kind in shots; bench-list under the floor | V3.1 | 12 |
| ⬜ | S5 🔍 | The composer: rich text, drafts, reply and edit modes, mentions, emoji, attachments with progress, optimistic send | M | S4, K14, K15, K20, C24, K8b | `features/composer` (new) | Conformance and engine tests per command | V3.2 | 10 |
| ⬜ | S6 | Motion for the channel: send and arrive, reaction pop, unread pill, hover toolbar, icon micro-animations, animated emoji | S | S4, S5, K10, K20 | `features/messaging`, `features/composer` | Reduce motion respected; render-count tests | V3.3 | 8 |
| ⬜ | S8 | DMs and group DMs, live | M | S7, C21 | `features/dms` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.1 | 6 |
| ⬜ | S9 | Threads and the threads inbox, live | M | S7, C21, C22 | `features/threads` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.2 | 6 |
| ⬜ | S10 | Inbox, OS notifications, notification levels, the DND schedule, live | M | S7, C23 | `features/inbox` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.3 | 6 |
| ⬜ | S11 | People: profiles, presence, custom status, member list, live | M | S7, C19, C20 | `features/people` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.4 | 6 |
| ⬜ | S12 | Workspaces: create, invite, join, switch, leave, live | M | S7, C19 | `features/workspaces` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.5 | 6 |
| ⬜ | S13 🔍 | **Usable every day:** the two-person check on v2 (owner); Windows and Linux checked; resume desktop dev releases | M | S8, S9, S10, S11, S12, O1, T6, C17, C18, O2 | `release.yml` | Check passed; a v2 dev release published | V4.6 | 4 |
| ⬜ | S14 | Channels: browse, join, private, settings, details, personal sections, pins, saved, scheduled, live | M | S13, C20, C21, C22, K21 | `features/channels` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.7 | 2 |
| ⬜ | S15 | Search, the quick switcher, jump to a message, live | M | S13, C21, C22 | `features/search` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.8 | 2 |
| ⬜ | S16 | Forum channels, live | M | S13, C21 | `features/forum` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.9 | 2 |
| ⬜ | S17 | Settings: appearance (identity picker with live previews, theme, density), accessibility, keybindings, sessions, security activity, export and erasure, live | M | S13, C19, C25, C34 | `features/settings` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.10 | 2 |
| ⬜ | S18 | Admin: roles, channel access, moderation, rules screening, audit log, Discover, overview charts, live | M | S13, C20, C25, K21 | `features/admin` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.11 | 2 |
| ⬜ | S19 | Onboarding and first run, live | M | S13 | `features/onboarding` (new) | Kit only; view-model tests; shots, accessibility, render counts; checklist | V4.12 | 2 |

## O. Offline and resilience

| Status | ID | Task | Size | Needs | Owns | Done when | Plan | Chain |
|---|---|---|---|---|---|---|---|---|
| ⬜ | O1 🔍 | Resume and one-round-trip resync; "Resumed" / "Resynced"; wait for the head before calling a gap lost | M | C11, C16 | `client/engine`, `client/protocol` | 5 s network cut: nothing lost or doubled | C5.1 | 6 |
| ⬜ | O2 | Lifecycle intents: suspend, resume, network changed; macOS sleep and wake wired | S | C16 | `client/engine`, app wiring | Wake reconnects at once | C5.2 | 5 |
| ⬜ | O3 | `LocalStore` port; SQLite + SQLCipher in host-native, key in the keychain | M | C14 | `client/engine` port, `client/host-native` SQLCipher | Store tests on a real file | C5.3 | 3 |
| ⬜ | O4 | A persisted outbox that survives quitting | S | O3 | `client/engine` | Queued offline, sent after a restart | C5.4 | 1 |
| ⬜ | O5 | Open from cache, then sync | S | O3, S2 | `client/engine`, launch | Opens offline with the last state | C5.5 | 1 |
| ⬜ | O6 | The socket thread reconnects after a panic | S | C10, C5 | `client/host-native` | Panic test reconnects | C5.6 | 1 |

## Blocked outside this list

| Task | Waits for |
|---|---|
| Agents area (V4.13) | The server's phase 19 |

