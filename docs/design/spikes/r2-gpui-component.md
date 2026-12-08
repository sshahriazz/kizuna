# R2 / G1 spike: gpui-component 0.13 against Kizuna v2 (Washi)

Run 2026-12-08/09 on the owner's Apple M1 (8 cores), macOS, Rust 1.100.1.
Standalone Cargo workspace, outside the Kizuna repo; nothing in the repo
changed. **M** = measured here, **E** = estimated or read from source.

Versions: `gpui-component =0.13.0` (published 2026-12-07, Apache-2.0, the
latest), which pins `gpui-pre =0.3.16` (the same as Kizuna) through
`gpui-base =0.13.0` and `gpui-kit-assets =0.13.0`. 0.13 is a three-crate
stack: `gpui-base` (unstyled behaviour, state, accessibility, motion),
`gpui-component` (the shadcn-styled skin), `gpui-kit-assets` (Lucide icons).

## Layout

| Path | What |
|---|---|
| `size-base/` | Minimal GPUI app (one window, one label): the size baseline |
| `size-gc/` | Same app + `gpui_component::init`, `Root`, a 100,000-row `DataTable` and a `DatePicker`, kit assets registered |
| `spike/` | Headless harness: `spike bench [cols]`, `spike shots <dir>`, `spike keys`, `spike a11y <dir>`, `spike bridge` |
| `spike/src/bridge.rs` | The theme bridge: Washi tokens (from a copy of `docs/design/palette.json`) into gpui-component's `Theme` |
| `shots/<theme>/*.png` | `table.png`, `date-picker-open.png` for `stock-light` and the four Washi themes; `shots/keys-after-*.png` |
| `a11y/*.json` | GPUI's AccessKit tree (`debug_a11y_tree_json`) with a simulated screen reader attached |
| `logs/` | Build logs, bench output |
| `deps-*.txt`, `lic-gc-allfeat.tsv` | Dependency diffs and the licence table |
| `deny.toml` | Copy of Kizuna's |

Fonts: Figtree 400–700 and DM Mono 400 static TTFs from Fontsource (OFL),
loaded at run time. Their family name is "Figtree Light" (an artefact of
those instanced files); the real D-task fonts will be named "Figtree".

## Numbers

| Measure | Without | With gpui-component | Delta | How |
|---|---|---|---|---|
| Release binary, `release-small` (opt `s`, fat LTO, cu 1, strip) | 5.24 MiB (5,498,480 B) | 10.97 MiB (11,501,920 B) | **+5.73 MiB (+109 %)** | M |
| Release binary, opt `z` (otherwise the same) | 4.11 MiB (4,305,472 B) | 8.28 MiB (8,687,328 B) | **+4.17 MiB (+102 %)** | M |
| Clean build, `release-small`, `CARGO_BUILD_JOBS=2`, sccache off | 279 s (297 crates) | 617 s (402 crates) | **+338 s (+121 %)** | M |
| Crates compiled on macOS (normal deps) | 275 | 384 | +110 | M (`cargo tree`) |
| Crates in the graph, all targets | 492 | 642 | +151 | M |

Kizuna's desktop budget is 40 MB (`justfile`); the absolute size of v2 is
unknown, so whether +5.7 MiB fits is for A3 to check against `just size`.
The clean-build delta is on top of a cold GPUI build; with Kizuna's
workspace (server crates etc.) the relative share is smaller (E).

### DataTable frame times (M)

100,000 rows, 48 px rows (`size-row-table`), 900 × 800 headless window,
Washi light, Figtree. Same method as `bench-list`: per frame dispatch the
input, `window.draw`, time it ("work", judged), then `render_to_image`
("GPU and copy back", reported). Release profile (opt 3, fat LTO). The
visible row range was checked after each phase (the flick reaches row
1,500; the jumps end at row 96,447).

| Script (frames) | 5 columns: median / p99 / max ms | 8 columns (horizontally virtualised) |
|---|---|---|
| Flick down 120 px (600) | 0.74 / 1.14 / 1.47 | 0.89 / 1.17 / 5.88 |
| Trackpad 8 px up (150) | 0.60 / 0.73 / 0.75 | 0.75 / 0.89 / 0.95 |
| Trackpad 8 px down (150) | 0.62 / 0.83 / 1.07 | 0.74 / 0.87 / 0.87 |
| Down arrow, selection follows (200) | 0.67 / 1.74 / 1.91 | 0.81 / 0.97 / 2.07 |
| Page down (50) | 1.08 / 1.30 / 1.39 | 1.28 / 1.33 / 1.33 |
| `scroll_to_row` jumps across 100k (40) | 1.07 / 1.21 / 1.23 | 1.30 / 1.41 / 1.42 |
| Horizontal 40 px (60) | 0.64 / 0.82 / 0.90 | 0.76 / 1.13 / 1.19 |
| **All (1,250)** | **0.71 / 1.22 / 1.91** | **0.85 / 1.33 / 5.88** |

Three 5-column runs, "All": 0.70 / 1.24 / 10.20 (one keyboard-frame
outlier), 0.71 / 1.22 / 1.91, 0.69 / 1.12 / 1.77. **No frame over 16 ms
in any run; one frame in 3,750 over §7.4's 8 ms whole-frame budget.**
GPU + copy back: median 5.6–5.7, p99 6.1–6.9 ms (reported, not judged).
For comparison, v1 `bench-list` on 0.3.16: 0.71 / 1.13 / 1.49.

## Theme bridge (M: `spike/src/bridge.rs`; E: gaps read from source)

`Theme::change(mode)` then `Theme::update(|t| …)` (the documented order:
`change` reloads the registered shadcn theme). 100 of the 141 `ThemeColor`
fields filled from Washi tokens in all four themes; shots in all four
render with Washi's warm paper, teal accent, Figtree and our radii.
Following theme changes = call `apply` whenever our theme global changes.

Expressible: every colour token we need for the table and calendar;
`font_family`, `mono_font_family`, `font_size`; `radius` (10, controls) and
`radius_lg` (18); our springs **exactly** (gpui-base's `Spring` is
response + damping ratio: settle 260/30/1 = 0.390 s, ζ 0.93; snug 500/42/1
= 0.281 s, ζ 0.94; lift 380/22/1 = 0.322 s, ζ 0.56; epsilon per spring);
our three bezier curves; durations small/medium/large on `MotionTokens`.

Gaps (what the theme cannot carry):
1. **Elevation.** `Theme::shadow` is a bool. Popovers (`popover_shadow`),
   dialogs, toasts, tooltips and tabs build their own shadows in code:
   neutral black ink, a 1-px ring instead of a hairline border, no warm
   `shadow-ink`, no dark-theme rim light, no levels 1–4. `popover_style`
   ignores `theme.shadow`, so even turning shadows off doesn't remove it.
2. **High contrast.** `ThemeMode` is Light/Dark only; nothing in either
   crate knows high contrast. We can push HC colours, but not "raised edge
   turns border-strong, overlays get a 2-px outline, no soft shadows" (see
   `shots/high-contrast-*/date-picker-open.png`: the popup edge is barely
   visible).
3. **Focus ring.** Theirs is drawn outside the control (a halo that clips);
   ours is 2 px inside over a 2-px `bg-app` halo. `focus_ring = false`
   gives only a tinted border.
4. **One shadcn `accent` for two roles.** Menus and lists use it as hover;
   the calendar uses it for today and the range. Washi splits these
   (`bg-hover`, a translucent state layer, vs `accent-subtle`).
5. **Status triplets.** One solid + foreground per status; no `-bg`,
   `-border`, `-text`.
6. **Type ramp.** One sans, one mono, one rem size. No title family
   (Fraunces), no ramp roles or line heights per role, tabular figures only
   where a component chose them.
7. **Sizes and density.** Controls are sized in rems (rem = `font_size`,
   set by their `Root`) and come in four `Size`s; `size-control` 38 can't
   be hit without changing the body text size. Density would mean picking a
   different `Size` per wrapper. The table takes `Size::Size(px(48))`, so it
   can match `size-row-table`.
8. **Radii.** `sm` is derived as `radius / 2` (5, ours `radius-xs` 6);
   `2xl…4xl` are multiples. No per-token control.
9. **Motion.** Many durations are constants, not tokens: dialog 250 ms,
   notification 400/200, tooltip 150/200, popover 150, sidebar 200, tab
   200, sheet 150, chart appear ~1 s. Only some components read
   `MotionTokens`.
10. **Input fill in dark themes** is computed (`input` mixed with
   transparent), not `bg-sunken`.
11. **Locale.** Month and weekday names come from `rust-i18n`'s global
   locale (`locales/ui.yml`), a second i18n system to keep in step with ours.

## Date picker and calendar (M: `spike keys`, shots, a11y dump)

- Renders with the bridged theme in all four themes (shots).
- **Standalone `Calendar`: keyboard works** (WAI-ARIA keys in gpui-base):
  8 Dec + right, right, down, Enter → 17 Dec; then PageDown, Home, Enter →
  17 Jan 2027 (a Sunday, so Home stays). **But the keyboard cursor is
  invisible**: `focused_day` is private and not passed to the item
  renderer, so nothing marks it (WCAG 2.4.7 fails), and it is not exposed
  to assistive technology either.
- **`DatePicker`: not keyboard-operable for choosing a date.** Tab focuses
  the field; Enter opens the popup; focus stays on the field (Tab does not
  enter the popup); arrows do nothing; Enter closes it. Date stays `nil`.
  Escape closes. Only the pointer can pick a date.
- **Screen reader:** the open picker exposes one node, `ComboBox`
  (expanded, **no name**: the placeholder isn't used as a label). The popup
  calendar and the standalone calendar expose **no nodes at all**: day
  cells have no role (only an ISO `aria_label` such as "2026-12-08", not
  "Tuesday, 8 December 2026"), no grid, no selected state.

## Accessibility (M: a11y dump for table and picker; E: source survey)

Table (M): `Grid` "Audit log" (`row_count` 100,001, `column_count` 5),
`ColumnHeader` with names and indices, `Row` with `row_index`, `selected`
and a name joined from the cells, `Cell` with `cell_label` text and
`column_index`. Only visible rows are in the tree, with correct indices.
Selection uses `aria_active_descendant` (source). Cells are unnamed unless
the delegate implements `cell_label` (our wrapper must require it).

Source survey (`Role::` / `aria_*` per module; gpui-component delegates
most behaviour to gpui-base):

| Widget | Roles, names, states |
|---|---|
| table | Grid/Table, Row, ColumnHeader, Cell/GridCell; row/column count and index; selected; label |
| calendar, date_picker | ComboBox + expanded on the field; days: label only, no role; keyboard cursor not exposed (see above) |
| time_field | TimeInput + value |
| slider | Slider, min/max/value/step, orientation, label |
| tree | Tree, TreeItem, expanded, selected, label |
| color_picker | Button, RadioButton swatches, expanded, selected, toggled, label |
| select | ComboBox, active descendant, expanded, value, label |
| combobox | **none** on the trigger; its popup list is List/ListItem (not ListBox/Option) |
| chart, plot | Image + `accessibility_label`; no data alternative |
| switch, checkbox, radio, button, tabs, dialog, toast, tooltip, input, progress | proper roles and states (we keep ours for these anyway) |
| highlighter, description_list, title_bar, window_border, native_menu | none (native_menu is an OS menu, accessible by the OS) |

## Motion (E: source; M: reduce-motion flag behaviour noted below)

- gpui-base's motion module matches K3 almost point for point: caller-owned
  `TransitionState` (a virtualised row doesn't replay), `spring()` that
  keeps velocity on retarget, `Presence` (entering, present, exiting,
  absent), `ReducedMotion::{Finish, Continue}` per transition, bezier /
  steps / linear-stops easing, keyframes, sequence, stagger. It drives
  frames with `request_animation_frame`, so it runs under reduce motion
  where GPUI's `with_animation` would be skipped: it is the "fade allowed"
  policy §7.5 lists as missing.
- Differences from §7: under reduce motion `Presence` finishes at once
  (ours wants the 100 ms reduced fade); `Continue` keeps the original
  timing rather than switching to `duration-reduced`; nothing knows our
  cost classes or the "≤ 8 leaf animations at once" rule.
- **Reduce motion and the OS:** GPUI 0.3.16 stores `App::reduce_motion`
  but never reads the OS setting (no reader in `gpui-pre-macos`).
  `gpui_base::init` reads it (macOS `accessibilityDisplayShouldReduceMotion`,
  Windows, the Linux portal) and follows changes on Linux. docs/04 §7.2.5
  says "GPUI already honours the OS setting": true only for the flag once
  something sets it. v1 sets it itself (`os_access.rs`).
- Components honour the flag (GPUI animations snap; gpui-base transitions
  follow their policy), but durations are mostly constants (gap 9).

## Dependencies and licences (M)

`cargo deny check licenses` with Kizuna's `deny.toml` (which sets
`all-features = true`, so speech, every tree-sitter grammar, syntect and
gpui-fast were included): **licenses ok**.

Non-optional on macOS, added by gpui-component (110 crates), the notable:
`lsp-types` 0.97 (MIT), `ropey` **=2.0.0-beta.1** (MIT, pinned beta),
`markdown` 1.0 (MIT), `notify` 9 (CC0-1.0; used by the theme registry's
file watcher), `rust-i18n` 4.2 + `toml`, `serde-saphyr`, `globwalk`,
`ignore`, `globset` (MIT / MIT-or-Unlicense), `html5ever` **0.27** +
`markup5ever_rcdom` 0.3 + `xml5ever` (MIT/Apache; Kizuna uses html5ever
0.40, so two copies), `jiff` **1.1** (MIT/Unlicense; GPUI uses 0.2, so two
copies), `similar` 2.7 (Apache-2.0), `rust-embed` 8 (MIT), `smol` + the
`async-*` family (Apache/MIT), `sha2`/`digest` 0.11, `enum-iterator` (0BSD),
`instant` (BSD-3-Clause), `xxhash-rust` (BSL-1.0, Boost), `encoding_rs`
(Apache/MIT/BSD-3), `objc2-*` extra AppKit frameworks (Zlib/Apache/MIT),
`schemars` (already in GPUI). wasm only (not compiled on desktop):
`gpui-pre-reqwest`, `hyper`, `rustls`, `ring` (from gpui-kit-assets' CDN
loader). Full lists: `deps-added-macos.txt`, `deps-added-all-targets.txt`,
`lic-gc-allfeat.tsv`.

**Can features turn them off? No.** gpui-component's features only add
(`speech`, `syntect`, `tree-sitter-*`, `decimal`, `inspector`,
`test-support`, `gpui-fast`); gpui-base's are `decimal`, `inspector`,
`test-support`. lsp-types, ropey, markdown, notify, rust-i18n, html5ever,
jiff 1 are unconditional (verification: notify, rust-i18n and
similar come from gpui-component, html5ever 0.27 from gpui-base, the rest
from both; rust-embed from gpui-kit-assets). LTO strips unused code from the
binary, but every one of them is compiled.

## Verdicts per widget

| Module | Verdict | Why |
|---|---|---|
| `table` (DataTable) | **Adopt behind the kit** | 0.7 / 1.2 / 1.9 ms at 100k rows; rows and columns virtualised; sort, resize, move, fixed columns, keyboard; the best accessibility in the library. Our wrapper requires `cell_label`, sets 48-px rows, owns the colours |
| `time`: calendar, date picker | **Port the ideas; build ours on gpui-base's `CalendarState` logic or copy it** | Renders fine, but the picker can't pick a date by keyboard, the calendar's cursor is invisible, and screen readers see nothing. Fixing that means changing gpui-base's renderer, so copy `calendar.rs` (Apache-2.0, ~1,260 lines) into the kit with a visible, announced cursor, a grid and localised names |
| `time`: time field | Wrap (gpui-base `TimeField`) after a keyboard check | TimeInput role and value; not exercised here |
| `chart`, `plot` | Adopt behind the kit when 4.6 starts, re-checked then | 7k lines we don't have; Image + label only, so our wrapper adds a data table for screen readers; appear motion honours reduce motion |
| `color_picker` | Wrap gpui-base's `ColorPicker` | Good roles and states; colours from our tokens; not rendered here |
| `highlighter` | Decide in 6.6 with its own size measurement | Only behind optional features (tree-sitter + grammars, or syntect); colours map to our `code-*` tokens; not measured |
| `slider` | Wrap gpui-base's `Slider` | Full Slider semantics; small |
| motion (gpui-base) | **Port into K3** (copy with notice) | It is K3's design already; foundational and tied to each GPUI version, so we should own it |

"Look at" modules:

| Module | Verdict | Why |
|---|---|---|
| `tree` | **Borrow** (wrap gpui-base `Tree`) for roles and channel access | Tree/TreeItem with expanded and selected; 911 lines of behaviour |
| `combobox`, `searchable_list` | **Ideas only** | No ComboBox role on the combobox, List/ListItem popup; our pickers sit on our virtual list and mention picker |
| `stepper`, `questionnaire` | **Ideas only** | Onboarding carries the design language; questionnaire's validation and navigation model (with Form/Group/Alert roles) is worth reading for 10.6 |
| `carousel` | **Ideas only** | The attachment viewer is a modal of ours; its spring paging is the idea worth taking |
| `diff` | **Not needed** | Edit history (7.1) is a word diff of one message, not a patch view; use `similar` (Apache-2.0, already in the tree via gpui-component) directly |
| `description_list` | **Not needed** | Our label-column forms cover it |
| `breadcrumb` | **Not needed** | Trivial; ours if settings needs a path |
| `title_bar`, `window_border` | **Ideas only, revisit at V4.6** | macOS first and docs/04 says window corners are the OS's; useful reference for Linux client-side decorations |
| `native_menu` | **Not needed now** | OS menus beyond the window bounds; our menus carry the design language. Compiled in anyway (objc2-app-kit) |
| `speech` | **Skip for now** | Behind a feature (cpal + OS recognisers); dictation is later, and the OS recogniser's privacy needs a decision first |

## What ADR 024's amendment should say (A3)

- ADR 024 stands for everything that carries the design language. Re-checked
  with 0.13: the theme still can't carry elevation (shadows are hard-coded
  per component, a bool on the theme), high contrast (no such mode), our
  inside focus ring, status triplets or the type ramp. Our springs and
  curves *are* expressible.
- gpui-component 0.13 (`gpui-base` + `gpui-component` + `gpui-kit-assets`,
  all `=0.13.0`, pinning `gpui-pre =0.3.16`) is approved as a dependency of
  `client/ui-kit` only, named only in `src/borrowed/`, for the **data
  table** now (and later charts, colour picker, slider, tree, time field,
  each re-checked when its screen is built).
- Costs accepted, measured on 2026-12-08: +5.7 MiB release-small (+109 %
  over a bare GPUI app; +4.2 MiB at opt `z`), +338 s clean build at 2 jobs
  (+121 %), 110 more crates on macOS including unconditional lsp-types,
  ropey (pinned beta), markdown, notify, rust-i18n, a second html5ever
  (0.27) and a second jiff (1.x). All licences pass `deny.toml`.
- Table frame cost: median 0.71, p99 1.22, max 1.91 ms at 100,000 rows
  (no frame over 16 ms; one in 3,750 over 8 ms), on a par with our own
  virtual list.
- Integration rules: call `gpui_component::init` (it installs its `Theme`
  global and reads the OS reduce-motion setting); keep their `Theme` in
  step with ours from one place (the bridge); their `Root` sets the rem
  size and binds Tab/Shift-Tab and Copy in its context, so either host
  borrowed widgets without their `Root` (set the rem size ourselves) or
  check it doesn't fight our F6 regions; register `gpui_kit_assets::Assets`
  (Lucide, 101 icons, about 44 KiB per its README) behind our own asset source; keep
  `rust_i18n`'s locale in step with ours.
- Not adopted: the date picker and calendar (not keyboard-operable or
  visible to screen readers); copy gpui-base's calendar logic into the kit
  under the Apache-2.0 notice and fix it there.
- G4's rule: the weekly GPUI bump waits for a matching gpui-component; if
  it lags by more than two weekly releases, copy what we use and drop it.
  (It has kept pace so far: 0.7 → 0.13 weekly, October to December 2026.)

## Verification and decision (2026-12-09)

Seven claims were each checked by two independent reviewers working from
the crates' own manifests and source, with `cargo tree --offline` on the
spike's lock file (nothing rebuilt). Every claim held; the corrections:

- **Dependencies.** Exactly 110 crates are added counting normal edges
  (109 new plus the root package swapped), 106 counting build edges too.
  rust-i18n's toml, serde-saphyr and globwalk/ignore come through its proc
  macro, so they run at compile time and aren't linked into the app.
- **Licences.** `deny.toml`'s `all-features = true` applies to workspace
  members, not dependencies, so the spike's run covered gpui-component's
  default features only. A separate run with every feature turned on (214
  added crates) also passes; one warning: tree-sitter-graphql 0.1.0 has no
  licence field (its LICENSE is MIT). Also present: ISC and Zlib. notify 9
  is CC0-1.0 only, which `deny.toml` allows but which isn't OSI-approved,
  so under the project's OSI-only rule it would have needed an exception.
- **Date picker.** True for the default picker as measured. With `presets`
  the popup adds named buttons, and with a time precision it holds a
  gpui-base `TimeField` that Tab reaches (role TimeInput). In every mode
  the calendar days are unreachable by keyboard from the picker and
  invisible to screen readers.
- **Theme gaps.** gpui-base defines `ShadowTokens` (sm, md, lg), but
  `Theme` stores only a bool, no component reads the tokens, and only
  Button honours the bool. The outside focus ring is the default;
  `focus_ring = false` gives a tinted border, never a 2-px inside ring.
  `Size` has a fifth `Size(Pixels)` variant, partly honoured (`input_h`
  ignores it). The 250-ms dialog constant applies to the default SlideDown
  entrance only (Fade and FadeSlide use `MotionTokens.duration_normal`);
  the 150-ms one is the dropdown enter shared by Select, Combobox and the
  date picker. About 15 components read `MotionTokens`.
- **Reduce motion.** gpui-base reads the OS setting once at `init` on
  macOS and Windows (call `apply_system_reduce_motion` again to follow a
  change) and asynchronously over the portal on Linux, where it keeps
  following.
- **Motion.** gpui-base has no frame loop of its own: it calls
  `window.request_animation_frame()` each sample, which re-renders the
  calling view like `with_animation` does, but isn't gated on reduce
  motion. Only `TransitionState` is caller-owned; `spring()`, `Presence`
  and keyframes keep element-keyed state (lost in virtualised rows) and
  jump to the end under reduce motion whatever their policy. `Continue`
  keeps the full duration and `Stagger` only computes delays.

**gpui-base on its own** was checked as an option and isn't one: it adds
50 crates (274 to 324 on macOS) and already holds the heavy ones
(lsp-types, ropey =2.0.0-beta.1, markdown, html5ever 0.27 with
markup5ever_rcdom and xml5ever, jiff 1.1, smol), none optional; dropping
gpui-component removes only 59 lighter crates. The virtualised data table
isn't in the base at all (its `table.rs` is a 424-line static semantic
table); it lives in gpui-component's `src/table/` (about 5,350 lines,
44 `cx.theme()` calls, its own menu, icons and `t!`). The slider, tree,
colour picker, time field, calendar logic and motion are in the base.

**Decision (owner, 2026-12-09): copy, no dependency.** ADR 024 is amended
(work-list A3): `deny.toml` bans gpui-component and gpui-base; gpui-base's
motion module (K4) and calendar logic (K21) are copied into
`client/ui-kit/src/vendored/` under Apache-2.0 and fixed where this spike
found them short; the data table is ours on our virtual list (K21); the
slider, tree, time field and colour picker are copied when their screen is
built; charts are checked again at slice 4.6. The "What ADR 024's
amendment should say" section above is superseded by this one.
