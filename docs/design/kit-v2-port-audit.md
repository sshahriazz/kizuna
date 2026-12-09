# Kit v2 port audit (K0)

*2026-12-08. A read-only audit of v1's kit (`client/ui-kit`, `client/ui-gallery`) at `c62f829`, for task K0 of [CLIENT-WORKLIST.md](../CLIENT-WORKLIST.md). The rules it checks against are in [CLIENT-WORK.md](../CLIENT-WORK.md): "What GPUI rewards", "What we take from other kits", "Design rules" and "V1.K The kit, v2" (kit rules 1–6).*

Kit paths are relative to `client/ui-kit/src/` unless a crate is named. Line numbers are at `c62f829`. Anything not confirmed in the code is marked *inferred*.

**Verdicts:**
- **Port:** keep the logic, adapt the API (prelude, `cx.theme()`, traits).
- **Port with changes:** keep the proven core, and change named parts to fit the v2 rules.
- **Rebuild:** a visual component, redone against design language v2. What is worth keeping from it is listed.
- **Drop:** not carried into the kit.

## Summary

**Size:** 46 kit files (45 modules plus `lib.rs`), 19,352 lines, 72 unit tests, plus 6 token snapshot tests in `tests/`. The Gallery is 5,701 lines with 36 tests, plus a 194-line bench. 14 kit files and 3 Gallery files are over 500 lines.

| Verdict | Kit files | Gallery and support |
|---|---|---|
| Port | 5: `clipboard`, `contrast`, `responsive`, `shortcuts`, `text_editor/commands` | 3: `history.rs`, `benches/virtual_list.rs`, `build.rs` |
| Port with changes | 17: `a11y`, `focus`, `fonts`, `icon`, `lib`, `menu`, `motion`, `overlay`, `press`, `scroll`, `shell`, `text_editor`, `text_editor/link`, `text_editor/menus`, `theme`, `typography`, `virtual_list` | 2: `inspector.rs`, `tests/tokens_match_design.rs` |
| Rebuild | 24: every visual component, `tokens` (values regenerated) and `screen` (split) | 3: Gallery `lib.rs`, `components.rs`, `overlays.rs` |
| Drop (whole file) | 0 | 0 |

No whole file is dropped, but these parts are:
- `screen.rs`'s app-wide forced and connection state, which redraws every window;
- `ScreenInfo`/`Place` (app inventory; they move to the app);
- `status::day_label` (view logic; it moves to `client/view`);
- `motion::loop_phase`, `spring_curve`, `hop` and `changes`;
- the second `keycap`.

**Riskiest ports:**
1. **The text editor (high).** 3,127 lines with IME. It is tangled with the menus and the overlay stack, and its `run.glyphs[..]` (`text_editor.rs:813`) is the one item GPUI 0.3.16 changes.
2. **The virtual list (high).** Its own file has no tests: all 7 live in the Gallery. Height estimates are new, and it must stay under v1's bench floor.
3. **The overlay stack (high).** `Exit` is rewritten as `Presence`, and every overlay's focus in and out sits on it.

The medium risks are the press core, focus and F6, the menu logic, the shell, the motion helpers and `screen.rs`. The last one matters because `client/session` depends on it (§5).

**Where this audit disagrees with the K lane** (details in §3):
- K7 also needs K4 and K5, and the scrollbar.
- K8 also needs K6 and the menu logic. Split it into K8a and K8b.
- K9 also needs K5.
- `fonts` belongs in K1, not K8.
- Five things have no task: `responsive`, the ⌘/ sheet, `tile`, the pane header and the `ScreenState` move.
- The behaviour tests of K5–K7 live in the Gallery, so as listed they would wait for K3.
- Outside the K lane, P5 breaks `client/session`, which still depends on the kit (§5).

**Top 5 recommendations:**
1. **Cut `client/session`'s dependency on the kit in P5.** Move `ScreenState` out of the kit, and drop the global screen state that calls `refresh_windows` on every connection change (`screen.rs:145-155`, called from `client/session/src/lib.rs:1208`). Add `client/session` to P5's *Owns*, or add a task before P5.
2. **Move the behaviour tests out of the Gallery** into `client/ui-kit/tests/` with small fixture views. K5, K6 and K7 can then bring their tests with them without waiting for K3, and the Gallery becomes a viewer, not a test host.
3. **Split K8.**
   - K8a, the editor core: model binding, display map, shaping, element, IME, commands and clipboard. It needs K5 and K6.
   - K8b, the editor's menus, selection toolbar and link dialog. It needs K15 and K16.

   Fix the *Needs* listed in §3, and move `fonts`, `typography`, `responsive`, the `Icon` enum and `Tone` into K1.
4. **No frame-request loops in host views.**
   - Spinner, progress and skeleton: SVG timed transforms or small `with_max_fps` views.
   - Hover: instant (drop `press::eased`'s 80 ms frame loop, `press.rs:219-234`).
   - The pane slide: `with_spring` in the pane's own view.
   - Arrivals: animated on the row from the list-owned `arriving` map, not by redrawing the whole list.
5. **The theme carries everything, computed once:** shadows built once per theme, sizes, motion tokens and status triplets. Builders read `cx.theme()` with no clone, and IDs are built without `format!`. There is one press core, and `button.rs` uses it too: today it re-implements it (`button.rs:319-368`).

## 1. Every v1 module

### 1a. Ported internals

| Module | Lines / tests | Purpose | Verdict and why | What changes for v2 (evidence) | Task | Needs (kit) | Risk |
|---|---|---|---|---|---|---|---|
| `a11y.rs` | 650 / 5 | OS settings (reduce motion, increase contrast, reduce transparency); text size 90–130 % as the rem size; live regions; GPUI's AccessKit dump parsed as `Snapshot` with `problems()` | Port with changes: proven, used by the snapshots and the inspector | Split to ≤ 500 lines: preferences and text scale (`:24-200`) apart from `Snapshot`/`problems` (`:261-560`). `refresh_windows` on a preference change (`:140`, `:149`) is right for a global change and stays. v2 reads reduce motion per transition (K4), not only through GPUI's switch | K5 | `theme` | low |
| `clipboard.rs` | 76 / 0 | `Clip` (HTML and plain text) and an installable platform backend | Port: small, no look | Prelude only. Covered by the editor's copy and paste tests | K8 | none | low |
| `contrast.rs` | 268 / 4 | WCAG 2.2 checker over the semantic colours | Port: the maths and the harness carry over | Colours from tokens v2. `ratios_match_the_design_report` reads v1's report: regenerate it in D7. Add status triplets and person hues | K1 | `tokens` | low |
| `focus.rs` | 628 / 2 | Roving lists with type-ahead, F6 regions, `FocusReturn`, modal traps, debug focus names | Port with changes | Split to ≤ 500 lines (roving and type-ahead; regions; return and traps; names). Type-ahead reads the real clock (`:250`, `Instant::now()`) where the rest uses executor time, so it can't be fake-clocked. `name` scans a list per focusable per render, in debug builds only (`:533-547`) | K5 | `lib` actions (`SelectNext`…) | medium: every keyboard path runs through it |
| `fonts.rs` + `build.rs` | 128 + 24 / 1 | Bundled fonts, deflated at build time and registered once; licence list | Port with changes: the mechanism is good; the families are D2's | New static files and licences (D2). On macOS `SANS` is the system font (`typography.rs:12-16`): D2 decides whether that stays. `theme::init` registers fonts (`theme.rs:127`), so they are needed from K1 on | **K1** (the list says K8) | `typography` | low |
| `icon.rs` | 132 / 1 | Lucide icons embedded by a macro; `icon(icon, colour)` | Port with changes: the embedding and the licence and stroke test carry over; the set, sizes and motion are D5's | `Sizable` instead of three `f32` constants (`:12-16`). Micro-animations as SVG transforms (K10). Ported internals use `Icon` before K10 (the list's jump pill; the editor's error line, `text_editor.rs:1817`), so the enum and embedding land in K1 or K2 | K10 (enum in K1/K2) | none | low |
| `lib.rs` | 279 / 0 | Module list, kit actions, the kit's shortcut list, `FocusGlow`, `init` | Port with changes (a shared file: the lead merges) | Actions and the shortcut list go to K5; `FocusGlow` goes to K2. `focus_glow_on(theme, …)` takes the theme by argument and builds a shadow `Vec` per call, cloned into the style closure (`:255-259`). It should read the theme's cached ring | K2, K5 | `theme`, `shortcuts`; `init` names `menu`, `shell`, `text_editor` | low |
| `menu.rs` | 1,064 / 2 | `MenuItem`, fuzzy `filter`, `ListBox` (focus stays in the field), `ContextMenu` (keys, type-ahead, submenus), and their panels | Port with changes: the logic is proven and the editor needs it; the panels are visual | Port `MenuItem`, `filter` and `ListBox` (`:72-337`) and `ContextMenu`'s behaviour (`:569-853`). Rebuild `panel`, `heading` and `row` (`:448-540`) and the `Render` (`:854-973`). Its entrance couples fade and drift (`:959-961`) | K15 | `focus`, `overlay`, `motion`, `shortcuts` | medium: K8 depends on it |
| `motion.rs` | 356 / 3 | Motion tokens, cubic bézier, a shared loop clock, `changes`, a pre-sampled spring curve, `hop` | Port with changes: tokens and the bézier are good; the helpers are the patterns v2 replaces | The tokens are module constants (`:17-23`, `:176-178`): move them onto `Theme`, where tests can zero them. `loop_phase` (`:190-198`) goes. `spring_curve` (`:233-237`, `gpui::sampled_easing`) goes for anything that changes state. `changes` (`:216-229`) and `hop` (`:247-288`) give way to caller-owned transition state and `Presence`. `hop` formats an ID per render (`:254`) and moves by `top` (`:266`) | K1 (tokens), K4 | none | medium |
| `overlay.rs` | 570 / 2 | Stacking (`next_z`, `priority`), placement (`attach`, flipping), trigger bounds, the layer (click outside, scroll lock), `Exit` (open, leaving, gone), `Slot` (open, focus in, focus back), scrim | Port with changes, onto `Presence` | `Exit` (`:247-355`) becomes `Presence` and gains *entering*. Under reduce motion it jumps straight to gone (`:280-289`), so nothing fades: v2 keeps fades. `Exit::progress` asks for frames (`:341`); keep that inside the overlay's own small view. `scrim(id, theme)` takes the theme by argument (`:479`). Placement and stacking stay as they are | K6 | `focus`, `motion`, `tokens` | **high:** every overlay, focus return and Esc |
| `press.rs` | 445 / 3 | The press core: hover, pressed, focus and disabled for every pressable surface; eased hover; `pressable_element!` | Port with changes: K2's traits sit on it | **Traits:** `Disableable`, `Toggleable`, `Selectable`, `Clickable` and `Sizable` over `Press`.<br>**Theme:** `Feel::layer(theme)` and `wire(…, theme, …)` take it by argument (`:50`, `:154-161`); read `cx.theme()`.<br>**State order:** today it is implicit. The rest fill is read off the caller's style (`:275-281`), and disabled returns early (`:168-171`). Document it and pin it with tests.<br>**Hover:** easing asks the host view for frames for 80 ms on every hover change (`:219-234`); make it instant ("hover instant", CLIENT-WORK.md) or confine it.<br>**Other:** `expect` on the ID (`:194`) | K2 | `motion`, `theme`, `lib` (`FocusGlow`) | medium: every interactive component |
| `responsive.rs` | 71 / 1 | `SizeClass` from the window's width | Port | Breakpoints from tokens v2 (D3) | none listed: **K1** | `tokens` | low |
| `scroll.rs` | 312 / 1 | Scrollbar drawn at paint time for a `ScrollHandle` or `ListState`; `ContainScroll` | Port with changes: the paint-time logic is proven; the look is rebuilt | Port the thumb maths (`:61-90`) and the `Source` impls (`:109-148`). Sizes and colours from tokens (`TRACK` is 12 px at `:48`) | K11 (but K7 needs it first) | `theme` | low |
| `shell.rs` | 727 / 5 | `arrange` (pane widths for each window class), `PaneMotion` (a retargetable spring stepped by hand), the splitter (pointer and keyboard) | Port with changes | Split to ≤ 500 lines (arrange; motion; splitter). The width limits are raw constants (`:51-59`): make them size tokens. `PaneMotion::frame` asks for frames in its caller, which is the shell's root view (`:314`, called at `apps/kizuna-desktop/src/shell/mod.rs:1101-1102`): use K4's spring in the pane's own view. The splitter's look is rebuilt | K9 | `focus` (`ROVING_ROW`, `:33`), `motion`, `responsive`, `shortcuts` (`:35`), `lib` actions (`:38`) | medium |
| `shortcuts.rs` | 569 / 4 | The registry: IDs, categories, defaults, rebinding with conflict checks, key labels per OS, GPUI bindings, `aria-keyshortcuts` | Port | Split to ≤ 500 lines (`key_label`, `:311-392`, to its own file) | K5 | none | low |
| `text_editor.rs` | 3,127 / 22 | The one text view: single-line, secret, multi-line and rich. Display map, shaping per block, a custom `Element`, IME (`EntityInputHandler`), selection, accessibility runs | Port with changes: the hardest internal, and proven | Split into files of ≤ 500 lines along its seams: display map (`:447-492`), sources and shaping (`:493-953`), the view (`:954-1617`), the input handler (`:1618-1760`), render (`:1761-2049`), the element (`:2050-2333`), tests (`:2334-`).<br>Raw constants (`:420-431`) become tokens.<br>Shadow `Vec`s are built per render (`:1791-1795`).<br>It uses `overlay::next_z` (`:1772`, `:1777`) and `Icon` (`:1817`).<br>`run.glyphs[…]` (`:813`) is the item 0.3.16 changes (V1.0) | K8 (K8a) | `clipboard`, `focus`, `overlay`, `shortcuts`, `icon`, `typography`; `menu` through `menus.rs` | **high** |
| `text_editor/commands.rs` | 469 / 0 | The command registry behind `/`, the context and block menus, the toolbar and the shortcuts | Port | Its `MenuItem` (`:17`) needs menu's ported logic | K8 (K8b) | `menu`, `shortcuts` | low |
| `text_editor/link.rs` | 236 / 1 | The ⌘⇧U link dialog; bare domains and emails turned into safe links | Port with changes: the link-safety logic ports; the dialog's look is rebuilt on K16's popover | Its shadow and raw size (`:184`) go | K8 (K8b) | `focus`, `lib` | low |
| `text_editor/menus.rs` | 920 / 0 | The `/` and `@` popups, the context and block menus, the selection toolbar, the block handle | Port with changes: the wiring ports; every panel is visual | Split to ≤ 500 lines. The panels become K15 and K16 components (today they have their own shadows, `:677`, and 12 raw `px` values). It has no tests of its own; 9 editor tests cover it | K8 (K8b) | `menu` (`:21`), `overlay` (`:22`), `focus`, `press` | medium–high |
| `theme.rs` | 241 / 4 | `ThemePreference` (system, light, dark, high contrast; increase contrast), `Theme`, `cx.theme()` | Port with changes | `Theme` holds only a variant and colours (`:57-60`). It gains sizes, motion tokens, status triplets and cached shadows. `shadow()` builds a `Vec` on every call (`:73-91`), at 25 call sites | K1 | `tokens`, `fonts` | low |
| `typography.rs` | 200 / 0 | Type ramp in rems, families, `TypographyExt` | Port with changes: the mechanism stays; the ramp is D2's | The token test covers it (`type_ramp_matches`) | K1 | none | low |
| `virtual_list.rs` | 747 / 0 (7 in the Gallery, plus the bench) | The message list on `list()`: anchored at the bottom, prepends, a window over long history, unloaded counts, keyboard, position in the set, arrivals, the jump pill | Port with changes: already on `list()` with `splice` (`:203-229`) and `remeasure_items` (`:357-363`) | Split to ≤ 500 lines, and add height estimates (new).<br>**Jump pill:** move it out to K17. It uses `button(…, &self.jump, &theme)` (`:654-660`) and a pre-sampled spring that moves `bottom` (`:676-685`).<br>**Arrivals:** they ask for frames for the whole list (`:555-571`) and move rows by `top` (`:601`). Keep the list-owned `arriving` map, which is the caller-owned v2 pattern, but animate on the row.<br>**Per render:** a focus-ring `Vec` (`:535`) is cloned per row (`:584`), and every row gets keyed hover state that asks for frames (`:603`) | K7 | `press`, `focus` (`:44`), `lib` actions (`:50`), `motion`, `scroll` (`:598`, `:741`), `button` and `icon` (pill) | **high** |

### 1b. Rebuilt components

Each is redone against design language v2 with the K2 traits, a Gallery page, an accessibility test and shots (kit rule 2). The "Keep" column lists what is worth carrying over. The next column lists the v1 habits not to repeat.

| Module | Lines / tests | Purpose | Keep | v1 problems not to repeat (evidence) | Task | Needs (kit) | Risk |
|---|---|---|---|---|---|---|---|
| `avatar.rs` | 308 / 2 | Avatars with presence; unread pill and dot | `initials`, `hue_index` and their 2 tests; presence shapes that don't rely on colour | Sizes as `f32` from a list (`SIZES`); positional theme (`count_badge`, `unread_pill`, `unread_dot`, `:256-272`). v2 reserves your own hue, which changes `hue_index` | K18 | `badge` | low |
| `badge.rs` | 173 / 0 | Tag, label, pill, status, dot, count; `Tone` | `Tone` as a status triplet, moved onto `Theme` (K1) | 8 functions take the theme by argument (`:37-148`); `dot(colour, size: f32)` | K18 | `tokens`, `typography` | low |
| `button.rs` | 402 / 0 (1 Gallery test) | Primary, secondary, ghost and danger buttons; icon button; loading; toggled | The states: loading keeps the width, the toggled look, `spoken` names | Re-implements the press core (`:319-368` against `press.rs:154-204`). Positional focus and theme: `button(id, label, style, focus, theme)` (`:85-91`, `:144-150`). `.compact()` instead of one `Size`. Pressing moves it by `top` (`:359`). Shadows built per render (`:117`, `:346`); `format!` names per build (`:122`, `:168`, `:213`) | K12 | `press`, `focus`, `icon`, `status` (spinner) | low |
| `card.rs` | 206 / 0 | Clickable card; panel, table, well, floating and drag-ghost surfaces | Surface roles | 8 functions take the theme by argument (`:98-202`); shadows per render (`:189`, `:202`) | K11 | `press`, `badge` | low |
| `chip.rs` | 215 / 0 | Filter, removable and icon chips; reaction chip | `aria-pressed` filter semantics | The reaction's hop (`:192`) uses a pre-sampled spring that moves `top` | K18 | `press`, `motion`, `icon` | low |
| `choice.rs` | 634 / 0 (1 Gallery test) | Checkbox (with mixed), switch, radio group, tabs, select button, grid check cell | `Check` with three states (`:72-97`): it becomes `ToggleState` | **Springs:** the switch knob and the check mark replay a pre-sampled spring with fixed ends, keyed by a change count, so a quick double toggle jumps (`:147-165`, `:260-282`). They animate layout (`left`, `:280`; `size`, `:163`).<br>**Arguments:** focus and theme by position (`:111-117`, `:223-228`, `:315-325`, `:375-385`).<br>**Per render:** `format!` IDs (`:159`, `:276`, `:336`) and `cx.theme().clone()` (`:145`, `:256`).<br>**Select:** it uses `overlay::TriggerBounds` (`:492`) and belongs with K15 | K13 | `press`, `button`, `focus`, `motion`, `overlay` | low–medium |
| `form.rs` | 272 / 0 (1 Gallery test) | Field, hint, rules, setting row, copy field, field frame and trigger | The rules checklist that ticks as people type | 9 functions take the theme by argument. Hints line up using `choice::TRACK_W` and `MARK` (`:135`, `:151`): make them tokens. Shadows per render (`:191-194`) | K14 | `choice`, `press`, `icon` | low |
| `heading.rs` | 148 / 0 | Page title, section, group label, title at a level | Heading levels for screen readers | `child_id` formats a new ID per render (`:24-26`); positional theme | K11 | `form` (hint) | low |
| `layout.rs` | 86 / 0 | Split, page body, columns, grid | Wrapping without breakpoints | `format!` scrollbar ID per render (`:65`) | K11 | `scroll` | low |
| `link.rs` | 62 / 0 | Accent link and text link | — | Positional theme inside the builder | K12 | `press` | low |
| `list_item.rs` | 219 / 0 | List item, side nav, nav item and headings | Selected and current as separate states | Its own `Density` enum (`:25`) instead of one `Size`; positional theme (`row_heading`, `side_nav`, `nav_heading`) | K17 | `press`, `heading` | low |
| `media.rs` | 93 / 0 | Icon tile, monogram, avatar stack | — | Sizes as `f32` arguments; `format!` ID per avatar per render (`:84`) | K18 | `avatar`, `badge`, `icon` | low |
| `overlay/dialog.rs` | 670 / 5 | Dialog and sheet; actions that can be disabled, loading or keep the dialog open | `DialogAction`'s states (`:60-140`) and the 5 tests; focus on the safe action | Raw widths (`max_w(px(440.0))` `:469`, `SHEET_WIDTH` `:37`). Fade and movement share one pre-sampled spring (`:476-508`), so reduce motion loses the fade too | K16 | `button`, `scroll`, `responsive`, `focus`, `icon`, `motion` | medium |
| `overlay/popover.rs` | 143 / 0 | Non-modal popover | Focus and Tab behaviour | Fade coupled with a 4 px drift by margin (`:133-136`) | K16 | `overlay`, `motion` | low |
| `overlay/toast.rs` | 395 / 0 (3 Gallery tests) | Toasts: auto-dismiss, pause, at most three | `Toaster`'s timing (5 s; paused on hover or focus; 2 s after; three at most; `:28-30`, `:109-230`) | Durations are raw constants. Enter and exit couple fade and movement (`:343-357`) | K16 | `button`, `icon`, `motion` | low–medium |
| `overlay/tooltip.rs` | 153 / 0 (1 Gallery test) | Tooltips on hover after a delay, and at once on keyboard focus; Esc hides them | The keyboard behaviour (WCAG 1.4.13) | `DELAY` 400 ms raw (`:25`); borrows `shortcut_sheet::keycap` (`:19`) | K16 | `shortcut_sheet` | low |
| `screen.rs` | 662 / 3 | `ScreenState` (seven states), `frame`, `skeleton_rows`, `ScreenInfo`/`Place`, `marker`, the pane `header` | `ScreenState` and its tests, **moved out of the kit** (§5); the frame's behaviour (Retry, a lock and who to ask) | **Global state:** forced and connection state live in an app-wide global, and every change calls `refresh_windows` (`:97-155`), bypassing every cache. Kit rule 3: the kit should take the state as a value. Drop it.<br>**Inventory:** `ScreenInfo`/`Place` (`:160-205`) are the app's inventory and move to the app (S1, T4).<br>**Per render:** `marker` formats its selector eagerly (`:212-219`).<br>**Header:** the pane `header` (`:443-597`) has no K task | K19 (frame); header: none, propose K11 | `button`, `status`, `text`, `icon` | medium (P5) |
| `segmented.rs` | 170 / 0 | Segmented control; colour swatch | Radio-group semantics | Shadow per render (`:84`); positional theme | K13 (swatch not named: add it) | `press`, `icon` | low |
| `shortcut_sheet.rs` | 417 / 1 | The ⌘/ sheet | `entries()` (registry to rows) and its test: these port with K5 | **No task:** the modal is a sheet, but no K task names it. Its entrance couples fade and drift (`:323-326`). A second `keycap` (`:208`) duplicates `text.rs:132` | K5 (`entries`); the sheet: none, propose K16 | `overlay`, `focus`, `shortcuts`, `responsive` | low |
| `status.rs` | 546 / 0 | Spinner, progress, skeleton, banner, empty and error states, dividers, callout, live line | The reduce-motion stills (the arc kept, a faint full bar) | **Loops:** spinner, progress and skeleton are `RenderOnce` loops through `loop_phase` (`:67`, `:170`, `:214`), so the view hosting them re-renders every frame. Sweeps move by `left` (`:178`, `:226`). The spinner is a canvas, not an SVG transform.<br>**Raw values:** `spinner(size: f32)`, raw sizes (`:148`, `:200`).<br>**Elsewhere:** `day_label` (`:441`) is view logic for `client/view` (S3). `badge::Tone` (`:460-473`) moves onto `Theme` | K19 | `badge`, `icon`, `motion` | low (practice) |
| `text.rs` | 218 / 0 | Text roles: caption, muted, secondary, strong, mono, meta, quote, code block, keycap, name, toned | The role list | 13 functions take the theme by argument; `keycap` duplicated (`:132`) | K11 | `badge`, `icon` | low |
| `tile.rs` | 114 / 0 | Rail tile; avatar button | The `space-1` gutter that keeps the ring off the picture | — | none listed: propose K17 | `press` | low |
| `tokens.rs` | 668 / 0 (+6 in `tests/`) | v1's colours, scales, shadows, space, radius and layout | Its shape (scales, semantic colours, `Elevation` layers, size modules) and the snapshot test | It is kept by hand and checked against `design-tokens.json`; v2 generates it (K1) | K1 | none | low–medium |
| `toolbar.rs` | 163 / 0 | Floating bar, tool, actions, action bar | The fade-only entrance (`:69-73`, already movement-free) | Positional theme (`floating`, `action_bar`) | K12 | `press`, `icon`, `text`, `motion` | low |

### 1c. Support files and the Gallery

| File | Lines / tests | Verdict | What changes | Task |
|---|---|---|---|---|
| `client/ui-kit/tests/tokens_match_design.rs` | 274 / 6 | Port with changes | Against tokens v2. `motion_matches` reads `Theme`, not module constants | K1 |
| `client/ui-kit/build.rs` | 24 / 0 | Port | Deflates the D2 font files | K1 |
| `client/ui-kit/assets/{fonts,icons}` | — | Replaced | The files come from D2 and D5. The README and licence pattern stays | K1, K10 |
| `ui-gallery/src/lib.rs` | 3,268 / 35 | Rebuild | The Gallery is rebuilt on the registry (K3). Its 35 tests are kit behaviour tests and move to the kit (§4) | K3 |
| `ui-gallery/src/components.rs` | 1,297 / 0 | Rebuild | Each K10–K19 task adds its own pages | K3, K10–K19 |
| `ui-gallery/src/overlays.rs` | 525 / 0 | Rebuild | Overlay pages | K16 |
| `ui-gallery/src/inspector.rs` | 340 / 0 | Port with changes | The accessibility inspector: it reads `a11y::Snapshot` and redraws only when the tree changes. Restyle it | K3 |
| `ui-gallery/src/history.rs` | 271 / 1 | Port | 100,000 made-up messages computed from their position; they feed the list page and the bench | K7, T3 |
| `ui-gallery/benches/virtual_list.rs` | 194 / 0 | Port | `just bench-list` on the v2 list | T3 |
| `apps/kizuna-desktop/tests/{shots,pixel_diff,a11y_tree}.rs` | — | Port (outside the kit) | The `just shots` comparison and the accessibility snapshot harness | T2 |

## 2. GPUI-practice issues in v1 not to carry over

Each was checked in the code. Line numbers are at `c62f829`.

1. **Frame-request loops in big views.** `motion::loop_phase` calls `window.request_animation_frame()` (`motion.rs:190-198`). Its callers are `RenderOnce` components with no view of their own:
   - `Spinner` (`status.rs:67`);
   - indeterminate `Progress` (`status.rs:170`);
   - `Skeleton` (`status.rs:214`).

   So whichever screen hosts a spinner re-renders every frame while it shows (GPUI rule 3). The same pattern appears in:
   - the press core's hover easing (`press.rs:230-232`), for every pressable, including every virtual-list row (`virtual_list.rs:603`);
   - the list's arrivals, which redraw the whole list (`virtual_list.rs:555-571`);
   - `PaneMotion`, which redraws the shell's root view (`shell.rs:314`, called at `apps/kizuna-desktop/src/shell/mod.rs:1101-1102`).

   `Exit::progress` (`overlay.rs:341`) does it too, but inside the overlay's own small view, which is acceptable.
2. **The theme and focus passed positionally.**
   - `button(id, label, style, focus, theme)` (`button.rs:85-91`), `icon_button` (`:144-150`).
   - `checkbox(id, label, value, focus)` and `switch(...)` (`choice.rs:111-117`, `:223-228`).
   - `radio_group` and `tabs` take nine arguments with `#[allow(clippy::too_many_arguments)]` (`choice.rs:314-325`, `:375-385`).
   - 21 files take `theme: &Theme`, most in `text.rs` (13), `status.rs` (11), `form.rs` (9), `card.rs` (8) and `badge.rs` (8).
3. **Springs that can't be interrupted.** `motion::spring_curve` turns a spring into a fixed duration and easing (`motion.rs:233-237`, `gpui::sampled_easing`).
   - The switch knob animates from fixed ends chosen by the new value, under an ID keyed by a change count (`choice.rs:260-282`). A second toggle mid-flight starts a new animation from the far end, so the knob jumps. The checkbox mark is the same (`choice.rs:147-165`).
   - The same pre-sampled curve drives the dialog and sheet (`overlay/dialog.rs:476-508`), the toast's entrance (`overlay/toast.rs:353-356`), the jump pill (`virtual_list.rs:676-685`) and `hop` (`motion.rs:255-268`).
   - Meanwhile `PaneMotion` (`shell.rs:283-321`) already steps a real `SpringState` with velocity: the retargetable kind v2 wants, but in the wrong view.
4. **Allocations on every render.**
   - `Theme::shadow` collects a new `Vec<BoxShadow>` on every call (`theme.rs:73-91`), at 25 call sites, including `FocusGlow`. That one runs for every focusable element on every render, and clones the `Vec` into the style closure (`lib.rs:256`, `:259`).
   - The virtual list builds the ring once per render and clones it for every row (`virtual_list.rs:535`, `:584`).
   - The editor builds and extends two `Vec`s per render (`text_editor.rs:1791-1795`).
   - `format!` builds element IDs per render: `choice.rs:159`, `:276`, `:336`; `motion.rs:254`; `heading.rs:25`; `layout.rs:65`; `media.rs:84`.
   - `format!` also builds eager strings in builders: `screen.rs:213`, and `button.rs:122`, `:168`, `:213` (focus names formatted even in release builds, where `focus::name` throws them away).
   - `cx.theme().clone()` appears at 27 sites (21 files).
5. **Reduce motion is all or nothing.** Hand-written loops do check it: `press.rs:296`, `:306`; `shell.rs:297`; `overlay.rs:282`; `overlay/toast.rs:159`; `virtual_list.rs:319`; `motion.rs:202`. But every transition couples movement and fade in one animation, so under reduce motion the fade goes too. Examples: `overlay/dialog.rs:479`, `:496`, `:507`; `shortcut_sheet.rs:326`; `overlay/popover.rs:135`; `menu.rs:959-961`; `overlay/toast.rs:346`, `:355`; `virtual_list.rs:601`, `:683`. `Exit` jumps straight to gone (`overlay.rs:282-286`). v2's rule is the opposite: movement finishes, fades continue. The Gallery test that pins v1's policy, `loops_and_transitions_stand_still_under_reduce_motion` (`ui-gallery/src/lib.rs:2469`), must be rewritten, not ported.
6. **Layout animated instead of paint.** GPUI divs have no transform, so each of these is a layout change every frame:
   - the switch knob's `left` (`choice.rs:280`) and the check mark's `size` (`choice.rs:163`);
   - `hop`'s `top` (`motion.rs:266`);
   - the pressed button's `top(px(1.0))` (`button.rs:359`);
   - the progress and shimmer sweeps' `left` (`status.rs:178`, `:226`; v2 drops the shimmer: skeletons pulse, docs/04 §9.8);
   - arrivals' `top` (`virtual_list.rs:601`);
   - the dialog and sheet's `top` and `left` (`overlay/dialog.rs:479`, `:496`, `:507`).

   The spinner paints a canvas path per frame (`status.rs:69-72`); an SVG timed transform would cost no re-render.
7. **Raw values in the kit.**
   - Component sizes as constants: `button.rs:36-38`, `choice.rs:202-207`, `shell.rs:51-59`, `text_editor.rs:420-431`.
   - Inline sizes: `choice.rs:157`, `:163`, `:172`; `status.rs:148`, `:200`; `overlay/dialog.rs:469`.
   - Durations: `overlay/tooltip.rs:25`, `overlay/toast.rs:28-30`.
   - Motion tokens as module constants (`motion.rs:17-23`), which tests can't zero.
8. **Full redraws for a narrow change.** `screen::set_connection_state` calls `cx.refresh_windows()` (`screen.rs:145-155`), from `client/session/src/lib.rs:1208`. Every connection change therefore redraws every window, past every cache. This is the opposite of S2's done-when ("a connection update redraws only the status bar").
9. **Two press cores.** `button.rs:319-368` re-implements `Press::wire` (`press.rs:154-204`), with its own order of focus, hover, pressed and disabled. v2 has one core and one documented state order (K2).
10. **A real clock read.** `focus.rs:250` uses `Instant::now()` for type-ahead; everything else in the kit uses the executor's clock, which tests can advance.
11. **Transition state not owned by the caller.** `motion::changes` (`motion.rs:216-229`) and `press::eased` (`press.rs:220`) keep their state in the window's element state, keyed by element ID. *Inferred* from GPUI's element-state lifetime: a virtualised row that scrolls out loses it, so an animation that was running restarts when the row comes back. The list-owned `arriving` map (`virtual_list.rs:107`, `:318-327`) is the right pattern; keep that one.

## 3. Port order

The ported modules, by what each needs. Task labels are this audit's proposal; `K8a` and `K8b` are the proposed split of K8.

```mermaid
flowchart LR
  subgraph K1
    tokens[tokens + contrast]
    type[fonts + typography]
    resp[responsive]
    theme[theme: sizes, motion, shadows, Tone]
    iconenum[Icon enum + embedding]
  end
  tokens --> theme
  type --> theme
  theme --> press[K2 press core + FocusGlow + traits]
  theme --> motion[K4 motion: springs, Presence, loops]
  press --> focus[K5 focus, F6, a11y, shortcuts, actions]
  motion --> overlay[K6 overlay stack on Presence]
  focus --> overlay
  press --> vlist[K7 virtual list + scroll logic]
  motion --> vlist
  focus --> vlist
  focus --> shell[K9 shell: arrange, splitter]
  motion --> shell
  resp --> shell
  overlay --> ed1[K8a editor core, commands registry, clipboard]
  focus --> ed1
  iconenum --> ed1
  overlay --> menulogic[K15 menu logic: MenuItem, filter, ListBox, ContextMenu]
  ed1 --> ed2[K8b editor menus, toolbar, link dialog]
  menulogic --> ed2
  overlay --> k16[K16 dialog, popover, toast, tooltip, ⌘/ sheet]
  k16 --> ed2
```

**Against the K lane** (CLIENT-WORKLIST.md *Needs*):

| Task | The list says it needs | The code says (evidence) | Proposal |
|---|---|---|---|
| K1 | P5, P3, D7 | `theme::init` registers fonts (`theme.rs:127`). Typography, `responsive` (used by `shell.rs:34` and `overlay/dialog.rs:30`) and `contrast` have no other owner | K1 also owns `fonts`, `build.rs`, `typography`, `responsive`, `contrast`, the `Icon` enum and `Tone` |
| K2 | K1, K0 | Agrees. `FocusGlow` (`lib.rs:248-261`) belongs here | — |
| K4 | K1, D4, R2 | Agrees | Note: `shell::PaneMotion` is the one v1 spring that already retargets |
| K5 | K2 | Agrees. `focus.rs` and `shortcuts.rs` need nothing from the kit; `a11y.rs` needs `theme`. The kit's actions and shortcut list live in `lib.rs` | — |
| K6 | K4, K5 | Agrees for `overlay.rs` | Its Gallery tests (§4) need fixture views, or they wait for K3 and K16 |
| K7 | K2 | Also uses `motion` (`virtual_list.rs:46`, `:555-571`): K4. Also `ROVING` and the select actions (`:44`, `:50`, `:716`): K5. Also `scroll` (`:47`, `:598`, `:741`): K11. Also `button` and `icon` for the pill (`:43`, `:45`, `:654-660`): K12 and K10 | Needs K2, K4, K5. Port `scroll`'s logic inside K7 (K11 restyles it later). Move the jump pill to K17. Move its 7 tests out of the Gallery |
| K8 | K5 | `overlay::next_z` (`text_editor.rs:1772`, `:1777`): K6. `menu::{ContextMenu, ListBox, …}` (`text_editor/menus.rs:21`) and `MenuItem` (`text_editor/commands.rs:17`): K15. `Icon` (`text_editor.rs:1817`). Fonts are K1's | Split: **K8a** (core; needs K5, K6) and **K8b** (menus, selection toolbar, link dialog; needs K8a, K15, K16). K14 needs K8a; S5 needs K8b. *Inferred:* K8a can leave the popups out until K8b |
| K9 | K2, K4 | `focus::ROVING_ROW` (`shell.rs:33`), `shortcuts` (`:35`), the select actions (`:38`): K5 | Add K5 |
| K13 | K12, K4 | `Select` uses `overlay::TriggerBounds` (`choice.rs:492`) | Keep `Select` in K15 only, as the list already names it there |
| K14 | K8, K12 | Hints align with `choice::TRACK_W` and `MARK` (`form.rs:135`, `:151`) | Make them size tokens (K1); otherwise add K13 |
| K15 | K6, K12 | It is a port as well as a rebuild (§1a `menu.rs`) | *Done when* also covers the 2 ported menu tests |
| K16 | K6, K12 | The ⌘/ sheet (`shortcut_sheet.rs`) has no task | Add the sheet to K16 |
| K17 | K7, K12 | Gets the jump pill. `tile.rs` (the rail) has no task | Add `tile` to K17 |
| K18 | K11, D1 | The reaction's hop uses `motion` (`chip.rs:192`) | Add K4, or leave the pop to S6 |
| K19 | K11, K4 | The frame's Retry is a `button` (`screen.rs:23`). Status uses `badge::Tone` (`status.rs:460-473`) | Add K12. `Tone` moves to K1 |
| K10 | K3, K4, D5, T1, T2 | Internals use `Icon` long before K10 | The enum and embedding in K1; K10 swaps the set and adds the micro-animations |
| K11 | K3, D8, T1, T2 | The pane `header` (`screen.rs:443-597`) has no task | Add it to K11 |
| K3 | K2 | The Gallery hosts 35 kit tests today | They move to the kit (§4); K3 keeps only `the_inspector_opens_by_keyboard_and_is_a_pane`, `compact_windows_drop_the_index_from_the_tab_order` and `the_layout_adapts_to_the_window_size` |
| P5 | P4 | `client/session` depends on the kit (§5) | P5 also owns `client/session`'s use of `screen`, or a task before P5 moves `ScreenState` |

## 4. Tests that come along

Gallery test lines refer to `client/ui-gallery/src/lib.rs`. They drive the v1 Gallery. Ported, each becomes a kit test with a small fixture view (recommendation 2).

| Ported module | Tests in its file | Tests elsewhere that move with it | Note |
|---|---|---|---|
| `theme` (K1) | `system_follows_the_os_and_explicit_choices_win`, `increase_contrast_turns_follow_system_into_high_contrast`, `the_theme_follows_preference_and_appearance`, `shadows_convert_every_layer` | — | Rewrite the last for cached shadows |
| `tokens` (K1) | — | `tests/tokens_match_design.rs`: `semantic_colours_match`, `colour_scales_and_ink_match`, `shadows_match`, `spacing_radius_and_layout_match`, `motion_matches`, `type_ramp_matches` | Against tokens v2 |
| `contrast` (K1) | `ratio_matches_wcag_reference_points`, `every_theme_passes_aa_and_high_contrast_passes_7_to_1`, `pending_text_still_passes`, `ratios_match_the_design_report` | — | Report regenerated in D7 |
| `fonts` (K1) | `bundled_fonts_are_truetype_and_licensed` | — | D2's files |
| `responsive` (K1) | `classes_follow_the_documented_breakpoints` | — | D3's breakpoints |
| `icon` (K1/K10) | `every_icon_is_a_lucide_outline_with_the_design_stroke` | — | D5's set and stroke |
| `press` (K2) | `hover_eases_in_and_out_from_wherever_it_is`, `reduce_motion_and_presses_jump`, `colours_mix_through_rgb_and_from_clear_without_black` | `every_kit_surface_answers_a_click_and_disabled_ones_do_not` (:2288), `disabled_controls_ignore_the_pointer_and_typing` (:2405) | The first goes if hover becomes instant. Add the state-order tests (K2) |
| `motion` (K4) | `curves_start_and_end_in_place_and_never_go_backwards`, `springs_have_the_documented_damping`, `loops_share_one_clock_and_stop_under_reduce_motion` | `loops_and_transitions_stand_still_under_reduce_motion` (:2469) | Rewrite both loop tests: SVG or `with_max_fps` loops with a render-count test; fades continue under reduce motion |
| `focus` (K5) | `roving_moves_stop_at_the_ends_unless_wrapping`, `type_ahead_cycles_and_matches_prefixes` | `tab_walks_the_exact_focus_order_and_wraps` (:2609), `arrows_home_end_and_type_ahead_move_inside_lists` (:2722), `f6_cycles_panes_and_remembers_where_focus_was` (:2777), `every_action_is_reachable_without_a_pointer` (:2846) | — |
| `a11y` (K5) | `your_choices_outlast_os_changes`, `parses_the_gpui_dump_into_a_tree`, `problems_name_unlabelled_controls_and_missing_roles`, `without_drops_a_subtree_and_its_tab_stops`, `text_scale_is_clamped_and_overrides_the_os` | `text_size_keys_scale_text_between_90_and_130_percent` (:2924), `os_settings_reduce_motion_and_raise_contrast` (:2946) | `apps/kizuna-desktop/tests/a11y_tree.rs` goes to T2 |
| `shortcuts` (K5) | `displays_keys_the_way_each_os_writes_them`, `rebinding_checks_keys_and_conflicts_in_the_same_context`, `conflicts_are_reported`, `groups_keep_registration_order` | `shortcut_sheet.rs`: `entries_cover_the_registry_and_hints`; `the_shortcut_sheet_traps_focus_and_gives_it_back` (:2812) goes with the sheet (K16) | — |
| `overlay` (K6) | `overlays_flip_at_the_window_edges_and_stay_inside`, `later_overlays_stack_higher_and_toasts_and_tooltips_stay_on_top` | `an_open_context_menu_blocks_scrolling_the_gallery` (:1819), `every_overlay_opens_and_closes_by_keyboard_and_focus_returns` (:1949), `an_open_modal_blocks_the_page_and_toasts_stay_on_top` (:2082), `a_closed_menu_fades_out_and_tab_never_lands_in_it` (:2200), `tab_never_lands_in_a_fading_popover` (:2230) | The last two pin `Exit`; they become `Presence` tests |
| `virtual_list` (K7) | — | `the_list_opens_at_the_newest_and_lays_out_only_what_shows` (:3027), `prepending_history_keeps_what_you_read_in_place` (:3050), `scrolling_up_loads_older_pages_without_jumping` (:3079), `arrows_page_keys_home_and_end_move_between_messages` (:3111), `an_arriving_message_fades_in_and_rises_but_a_sent_one_is_there_at_once` (:3183), `new_messages_follow_at_the_bottom_and_wait_on_a_pill_when_scrolled_up` (:3209), `the_wheel_over_the_list_never_scrolls_the_page` (:3248); `history.rs`: `messages_are_stable_and_vary`; `benches/virtual_list.rs` (T3) | The pill test splits: count logic in K7, the pill in K17 |
| `scroll` (K7/K11) | `the_thumb_shows_how_much_is_visible_and_where` | `the_scrollbar_drags_jumps_and_takes_the_wheel` (:2506) | — |
| `text_editor` (K8a/K8b) | 22: `display_map_turns_chips_and_composition_into_whole_steps`, `list_numbers_count_per_level_and_restart_after_other_blocks`, `utf16_offsets_count_surrogate_pairs`, `typing_turns_markdown_into_formatting`, `shortcuts_format_the_selection`, `copy_and_paste_keep_formatting_and_plain_paste_drops_it`, `secret_fields_hide_their_text_and_never_copy_it`, `markdown_text_from_other_apps_pastes_formatted`, `enter_submits_single_line_fields`, `tab_nests_list_items_and_is_never_typed`, `input_methods_compose_outside_the_document`, `a_long_message_scrolls_inside_the_composer`, `mentions_read_as_their_label` (K8a); `slash_menu_filters_as_you_type_and_turns_the_block`, `slash_menu_keys_move_pick_and_close`, `mention_picker_inserts_a_chip`, `context_menu_opens_by_keyboard_and_gives_focus_back`, `an_open_menu_stays_put_and_blocks_the_page_behind_it`, `the_slash_menu_holds_the_pointer_and_the_page_still`, `link_dialog_adds_edits_and_removes_links`, `blocks_move_and_duplicate_by_keyboard`, `selection_toolbar_is_reachable_by_keyboard` (K8b) | `text_editor/link.rs`: `bare_domains_and_emails_become_safe_links`; `scrolling_the_composer_or_its_menu_never_scrolls_the_page` (:1867) | Plus the manual IME check on macOS (K8's *Done when*) |
| `menu` (K15) | `filtering_ranks_prefixes_then_words_then_keywords`, `a_list_box_highlights_the_best_match_and_wraps` | — | — |
| `shell` (K9) | `wide_windows_push_the_main_pane_and_keep_it_readable`, `medium_windows_overlay_the_panel_and_compact_ones_hide_the_sidebar`, `a_collapsed_sidebar_keeps_its_splitter_and_its_width`, `saved_sizes_are_kept_in_range`, `dragging_follows_the_edge_and_snaps_shut_below_half_the_minimum` | — | — |
| `dialog` (K16) | `an_action_closes_the_dialog_by_default`, `a_disabled_action_is_skipped_and_does_nothing`, `a_loading_action_keeps_focus_and_does_nothing`, `an_action_can_keep_the_dialog_open`, `updating_an_action` | `a_busy_action_keeps_the_sheet_open_until_done` (:2050) | Behaviour specs for the rebuilt dialog |
| `toast`, `tooltip` (K16) | — | `toasts_leave_after_five_seconds_but_errors_stay` (:2118), `a_clicked_toast_still_leaves` (:2154), `a_dismissed_toast_fades_out_then_goes` (:2179), `tooltips_show_on_keyboard_focus_and_esc_hides_them` (:2554) | — |
| Rebuilt components | `avatar`: `initials_take_the_first_and_last_word`, `a_person_keeps_their_colour` (K18); `screen`: `every_state_draws_its_own_frame`, `retry_shows_the_content_again` (K19), `labels_and_ids_are_distinct` (with `ScreenState`) | `buttons_work_by_keyboard_and_disabled_or_loading_ones_ignore_presses` (:2317, K12), `choices_toggle_and_select_by_keyboard` (:2353, K13), `a_field_shows_its_error_and_clears_it_once_fixed` (:2431, K14) | Kept as behaviour specs for the rebuilt components |
| Gallery (K3) | — | `the_inspector_opens_by_keyboard_and_is_a_pane` (:2886), `compact_windows_drop_the_index_from_the_tab_order` (:2668), `the_layout_adapts_to_the_window_size` (:2971) | These test the Gallery itself |

## 5. Found outside the kit

- **`client/session` depends on the kit, and P5 archives the kit.**
  - `client/session/Cargo.toml:13` names `kizuna-ui-kit`.
  - `client/session/src/lib.rs:86` imports `screen::{self, ScreenState}`, and `:1208` calls `screen::set_connection_state`.
  - `client/session/src/tests.rs:5` imports `screen`, and calls `kizuna_ui_kit::init` six times (`:11`, `:210`, `:301`, `:538`, `:611`, `:907`).

  P5's *Owns* doesn't include `client/session`, so as written P5 can't keep the workspace green. CLIENT-WORK.md C1.3 already says `ScreenState` stays on the session side. Move it there, or to `client/view`, and drop the call that redraws every window.
- **Gallery-hosted kit tests.** 32 of the Gallery's 35 tests are kit behaviour tests (§4). Until they move, K5, K6 and K7's "ported tests green" depends on K3 and on the rebuilt components the Gallery shows.
