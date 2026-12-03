# Kizuna: Design Language (desktop)

> **Personality:** calm & focused, with quiet depth and purposeful motion · **Accent:** indigo leaning violet · **Theme:** follows the OS (light and dark designed equally, plus high contrast)
> **Implementation:** `client/ui-kit` design tokens (Phase 1, slice 1.1). No view ever uses a raw colour, size or duration; it uses a token from this document.
> **Status:** v1.9, 2026-12-03 (v1.9 adds the shell's pane rules as built to §5: who gives up width, splitters, what is saved; v1.8 adds the message list as built to §9, §11.2 and §11.3: virtualised rows, anchored scrolling, lazy history, the "N new messages" pill and keyboard paging; v1.7 adds the core components to §9 (icon button, checkbox, switch, radio group, tabs, select, progress bar, spinner, skeleton, banner, empty and error states, scroll area, divider, unread dot; button and input states), the bundled Lucide icons to §8, and the `avatar-1`–`avatar-6`, `text-on-avatar` and `shimmer` tokens; v1.6 adds the overlay system to §9 and §11.2 (popover, dialog, sheet, toast and tooltip as built; stacking, scroll and pointer locking) and the `danger.solid` / `text.on-danger` tokens, because white on `danger` misses 4.5:1 in dark themes; v1.5 adds menus, the selection toolbar, the block handle and the link dialog to §9; v1.4 added the text editor's anatomy in §9; v1.3 added §5.1 adaptive layout and §11.2–11.4 keyboard and screen-reader rules as built). Every colour pair below was contrast-checked against WCAG 2.2 (93 checks, 0 failures).

---

## 1. Principles

1. **Conversation first.** Chrome recedes: neutral surfaces, one accent, no decorative gradients. The most saturated thing on screen should be something the user needs to act on (an unread mention, a primary button, a focus ring).
2. **Calm, not flat.** Surfaces have real depth (layered light, tactile controls) and things move the way they physically would. What stays forbidden is *noise*: nothing blinks, loops or pulses to grab attention, and celebration-scale motion is reserved for moments of delight (a reaction, a sent message).
3. **One accent.** Indigo marks "this is interactive / this is you / this needs you". Success, warning and danger colours are only for status, never decoration.
4. **Fast to scan.** Strong typographic hierarchy (weight and colour, not size jumps), consistent alignment on a 4-px grid, tabular numbers for times and counts.
5. **Keyboard-first, pointer-friendly.** Every action has a visible focus state and a shortcut; every target is at least 24 × 24 px.
6. **Never colour alone.** Presence, unread and error states always pair colour with a shape, icon or text.
7. **Same language everywhere.** Light, dark and high contrast are the same design with different token values, never separate designs.

## 2. Colour

### 2.1 Scales (generated in OKLCH, so steps are perceptually even)

| Scale | 50 | 100 | 200 | 300 | 400 | 500 | 600 | 700 | 800 | 900 | 950 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `neutral` | `#f4f7fc` | `#eceef4` | `#dbdee4` | `#c4c7ce` | `#a7abb3` | `#878c96` | `#6e737e` | `#595e67` | `#44484f` | `#303339` | `#212327` |
| `indigo` | `#edf4ff` | `#e4ecff` | `#d3dbff` | `#b8c2ff` | `#97a3fa` | `#757eef` | `#5b5ee3` | `#4a4db9` | `#383b8e` | `#272a66` | `#1b1d47` |
| `green` | `#e3ffe8` | `#dbf7df` | `#c8e8cd` | `#a8d5b0` | `#7ebc8a` | `#4ba162` | `#0e8a40` | `#0f7034` | `#0e5628` | `#0b3e1c` | `#082a13` |
| `amber` | `#fff3d4` | `#ffebcc` | `#f3dab8` | `#e4c192` | `#cfa261` | `#b97f1b` | `#a46200` | `#865000` | `#673d00` | `#4a2b00` | `#341d00` |
| `red` | `#ffeae5` | `#ffe1dc` | `#ffcfca` | `#fbb2ab` | `#ee8b84` | `#dc5e59` | `#ca3235` | `#a52a2b` | `#7f2121` | `#5b1817` | `#40100f` |

Dark-theme surfaces (`ink`): `ink.0` `#090c12` · `ink.1` `#101319` · `ink.2` `#161920` · `ink.3` `#1e2229` · `ink.4` `#2a2e35`

Neutrals carry a faint indigo tint (hue 265, chroma ≤ 0.018), so greys feel related to the accent instead of dead.

### 2.2 Semantic tokens

UI code uses **only** these names. Theme switching swaps the values.

| Token | Light | Dark | High contrast | Use |
|---|---|---|---|---|
| `bg.app` | `#ffffff` | `#101319` | `#000000` | main pane / message list |
| `bg.sidebar` | `#f4f7fc` | `#090c12` | `#000000` | channel sidebar |
| `bg.rail` | `#eceef4` | `#090c12` | `#090c12` | workspace rail |
| `bg.raised` | `#ffffff` | `#1e2229` | `#101319` | popovers, menus, modals |
| `bg.sunken` | `#f4f7fc` | `#090c12` | `#090c12` | inputs, code blocks |
| `bg.hover` | `#eceef4` | `#1e2229` | `#1e2229` | row/button hover |
| `bg.selected` | `#e4ecff` | `#272a66` | `#272a66` | selected channel/row |
| `border.subtle` | `#dbdee4` | `#1e2229` | `#6e737e` | dividers, card edges |
| `border.strong` | `#c4c7ce` | `#2a2e35` | `#a7abb3` | emphasised dividers |
| `border.control` | `#878c96` | `#6e737e` | `#c4c7ce` | input/checkbox outlines (≥3:1) |
| `text.primary` | `#212327` | `#eceef4` | `#ffffff` | body text, names |
| `text.secondary` | `#44484f` | `#c4c7ce` | `#eceef4` | secondary labels |
| `text.muted` | `#595e67` | `#a7abb3` | `#dbdee4` | timestamps, hints |
| `text.disabled` | `#a7abb3` | `#595e67` | `#595e67` | disabled controls (exempt from contrast) |
| `accent.solid` | `#5b5ee3` | `#5b5ee3` | `#97a3fa` | primary buttons, active toggles |
| `accent.solid.hover` | `#4a4db9` | `#4a4db9` | `#b8c2ff` | primary button hover/pressed |
| `accent.subtle` | `#edf4ff` | `#1b1d47` | `#1b1d47` | accent-tinted backgrounds |
| `accent.text` | `#4a4db9` | `#b8c2ff` | `#d3dbff` | links, accent labels |
| `text.on-accent` | `#ffffff` | `#ffffff` | `#000000` | text on accent.solid |
| `focus.ring` | `#757eef` | `#97a3fa` | `#b8c2ff` | keyboard focus ring |
| `mention.bg` | `#e4ecff` | `#272a66` | `#272a66` | @mention highlight |
| `mention.text` | `#383b8e` | `#d3dbff` | `#e4ecff` | @mention text |
| `success` | `#0e8a40` | `#4ba162` | `#4ba162` | success icons |
| `success.text` | `#0f7034` | `#7ebc8a` | `#a8d5b0` | success text |
| `warning` | `#b97f1b` | `#cfa261` | `#cfa261` | warning icons |
| `warning.text` | `#865000` | `#e4c192` | `#f3dab8` | warning text |
| `danger` | `#ca3235` | `#dc5e59` | `#dc5e59` | destructive buttons, errors |
| `danger.text` | `#a52a2b` | `#ee8b84` | `#fbb2ab` | error text |
| `danger.solid` | `#ca3235` | `#ca3235` | `#fbb2ab` | danger buttons |
| `danger.solid.hover` | `#a52a2b` | `#a52a2b` | `#ffcfca` | danger button hover/pressed |
| `text.on-danger` | `#ffffff` | `#ffffff` | `#000000` | text on danger.solid |
| `presence.online` | `#0e8a40` | `#4ba162` | `#4ba162` | online dot |
| `presence.idle` | `#b97f1b` | `#cfa261` | `#cfa261` | idle moon |
| `presence.dnd` | `#ca3235` | `#dc5e59` | `#dc5e59` | do-not-disturb |
| `bg.overlay` | `#ffffff` | `#262a31` | `#101319` | menus, popovers (level 3) |
| `bg.sidebar.translucent` | `#f4f7fccc` | `#090c12b3` | `#000000` | sidebar + rail over window vibrancy |
| `scrim` | `#090c1266` | `#00000099` | `#000000cc` | backdrop behind modals |
| `rim.light` | transparent | `#ffffff0f` | `#ffffff1a` | top-edge highlight on raised dark surfaces |
| `presence.offline` | `#878c96` | `#6e737e` | `#878c96` | offline ring |
| `avatar.1` | `#9f4d48` | `#9f4d48` | `#70312e` | avatar fallback, red (picked from the user ID) |
| `avatar.2` | `#915c08` | `#915c08` | `#663d00` | avatar fallback, amber (picked from the user ID) |
| `avatar.3` | `#3b793f` | `#3b793f` | `#245427` | avatar fallback, green (picked from the user ID) |
| `avatar.4` | `#007b82` | `#007b82` | `#00555b` | avatar fallback, teal (picked from the user ID) |
| `avatar.5` | `#3a6aa7` | `#3a6aa7` | `#234877` | avatar fallback, blue (picked from the user ID) |
| `avatar.6` | `#7c5598` | `#7c5598` | `#56386c` | avatar fallback, violet (picked from the user ID) |
| `text.on-avatar` | `#ffffff` | `#ffffff` | `#ffffff` | initials on an avatar colour (≥ 5:1; ≥ 8.5:1 high contrast) |
| `shimmer` | `#ffffff99` | `#ffffff0f` | `#ffffff1a` | highlight sweeping over skeleton blocks |

### 2.3 Rules

- **Text on surfaces** ≥ 4.5:1 (7:1 in high contrast). **Controls, focus ring, presence shapes** ≥ 3:1 (4.5:1 in high contrast). Verified for every pair above.
- Primary buttons in dark mode use the **deeper** `indigo.600` with white text (5.05:1); hover goes *deeper* (`indigo.700`), never lighter, so white text never loses contrast.
- **@mentions of you** use `mention.bg` + `mention.text` and a 2-px accent bar on the left of the message: colour plus shape.
- **Unread** = bold channel name + white text; **mention count** = accent pill with a number. Muted channels drop to `text.muted` and never show a pill unless you were mentioned.
- Status colours (green/amber/red) are never used for branding or decoration.

## 3. Typography

| Role | Family | Size / line height | Weight | Use |
|---|---|---|---|---|
| Display | Inter | 30 / 36 | 700 | Onboarding, empty states |
| Title 1 | Inter | 24 / 30 | 650 | Modal and settings titles |
| Title 2 | Inter | 20 / 26 | 600 | Section headers |
| Title 3 | Inter | 16 / 22 | 600 | Channel header name, panel titles |
| Body | Inter | **14 / 20** | 400 | Messages (comfortable), most UI text |
| Body strong | Inter | 14 / 20 | 600 | Author names, unread channels |
| Small | Inter | 13 / 18 | 400 | Sidebar items, secondary text, compact density body |
| Caption | Inter | 12 / 16 | 500 | Timestamps, badges, hints (tabular numbers) |
| Micro | Inter | 11 / 14 | 600 | Unread pills, keyboard hint caps |
| Code | JetBrains Mono | 13 / 20 | 400 | Inline code, code blocks |

- **Fonts:** Inter and JetBrains Mono, both SIL OFL 1.1, **bundled in the binary** (no system dependency, identical on every OS). Subset to Latin + Latin Extended + common symbols to keep the binary inside its size budget; emoji use the OS colour emoji font.
- Tabular figures (`tnum`) for timestamps, counts and latencies, so columns don't jitter.
- Hierarchy comes from **weight and colour first, size second**. The message list uses only Body, Body strong and Caption.
- Minimum UI text is 11 px (Micro), for pills only. Readable content is never below 13 px.
- User font-size setting scales the whole type ramp (90 %–130 %).

## 4. Spacing, shape and elevation

**Spacing scale (4-px grid):** `0 · 2 · 4 · 6 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48 · 64`. Component padding uses 4–16; layout gaps use 16–32.

**Corner radius (soft, not bubbly):**

| Token | Value | Used by |
|---|---|---|
| `radius.sm` | 4 px | Badges, inline code, small chips |
| `radius.md` | 6 px | Buttons, inputs, menu items, sidebar rows |
| `radius.lg` | 8 px | Cards, popovers, attachment previews, the composer |
| `radius.xl` | 12 px | Modals, the quick switcher |
| `radius.full` | 9999 | Avatars, presence dots, pills |

### 4.1 Depth: quiet, layered, one light source

Kizuna is calm but **not flat**. Depth tells you what sits above what and what you can touch.

- **One light source**, above the screen. Every elevated surface casts **two shadow layers**: a tight *ambient* shadow (contact) and a soft *key* shadow (distance). One blurry shadow looks fake; two layers look physical.
- **A hairline edge** on every raised surface (`border.subtle`), so depth survives low-contrast displays.
- **Dark themes keep their depth.** Shadows can't be seen on near-black, so each level gets a **lighter surface** (`ink.1` → `ink.4`), darker and larger shadows, and a faint **rim light** (`inset 0 1px 0`, white 6 %) on the top edge, the way light catches a raised object.
- **High contrast** replaces shadows with solid outlines (1–2 px, white 18–45 %), because shadows aren't a reliable cue there.

| Level | Token | Used by | Light | Dark |
|---|---|---|---|---|
| 0 base | `shadow-0` | panes, list rows | none (border only) | none |
| 1 raised | `shadow-1` | cards, attachments, composer, message hover toolbar | `0 1 1 /4%` + `0 1 3 /8%` | `0 1 2 /40%` + rim |
| 2 lifted | `shadow-2` | hovered card, focused composer, selected attachment | `0 2 4 /5%` + `0 6 16 /10%` | `0 2 6 /45%` + `0 8 20 /35%` + rim |
| 3 overlay | `shadow-3` | menus, popovers, tooltips, emoji picker | `0 4 8 /6%` + `0 14 32 /14%` | `0 6 14 /50%` + `0 18 40 /45%` + rim |
| 4 modal | `shadow-4` | dialogs, quick switcher (over `scrim`) | `0 8 16 /8%` + `0 28 64 /20%` | `0 10 24 /55%` + `0 32 72 /60%` + rim |
| 5 drag | `shadow-5` | an item being dragged | `0 12 24 /12%` + `0 40 80 /26%` | `0 14 32 /60%` + `0 44 96 /70%` + rim |

(Values are `x y blur / opacity`; exact strings per theme are in `docs/design/design-tokens.json`.)

**Materials and tactile details**

| Element | Treatment |
|---|---|
| **Sidebar + rail** | Window vibrancy on macOS (`WindowBackgroundAppearance::Blurred`) and Mica on Windows 11, under `bg.sidebar.translucent`; the desktop wallpaper glows through faintly. Linux and "reduce transparency" fall back to the opaque `bg.sidebar` |
| **Primary button** | `shadow-button`: a 1-px white top highlight (16 %) plus a contact shadow, so it reads as pressable. **Pressed:** `shadow-pressed`, an inset shadow so the surface *sinks*, plus 1 px of downward travel |
| **Keyboard focus** | `glow-focus`: a 2-px accent ring plus a soft 5-px accent glow, replacing the plain outline |
| **Cards and attachments** | Rest at level 1. On hover they **lift** to level 2 and travel 1 px up (`duration-fast`, `ease-standard`) |
| **Modals** | Level 4 over `scrim` (40 % light, 60 % dark) |
| **Dragged items** | Level 5, grow by 2 % (size spring), and the rest of the list makes room with `spring-gentle` |

Rules: elevation always matches meaning (a menu is never level 1, a card never level 4). No coloured glows except the focus glow, no gradients beyond the rim light, and shadows always come from above.

## 5. Layout

| Region | Default | Range | Notes |
|---|---|---|---|
| Workspace rail | 64 px | fixed | 40-px workspace icons, `radius.lg`; active = 4-px accent pill on the left edge |
| Sidebar | 264 px | 220–360 px, collapsible | Section headers Caption uppercase-free, sentence case |
| Main pane | flexible | min 480 px | Message list max reading width 860 px in wide windows |
| Right panel | 360 px | 320–520 px, closable | Threads, members, details, search results |
| Title bar | 40 px | n/a | Native traffic lights on macOS; search field centred |
| Channel header | 48 px | n/a | Name (Title 3), topic (Small, muted), actions on the right |
| Composer | min 44 px | grows to 40 % of pane | `radius.lg`, `bg.sunken`, focus = accent ring |

Pane sizes persist per window. Below 900 px wide the right panel overlays instead of pushing; below 700 px the sidebar collapses to the rail.

- **Who gives up width.** The main pane keeps 480 px whenever it can: the right panel narrows first (to 320), then the sidebar (to 220); if the panel still doesn't fit beside them, it overlays the main pane instead. The saved sizes never change by themselves: widen the window and the panes come back.
- **Splitters.** The edge between the sidebar or the right panel and the main pane is a 1-px `border.subtle` line with an 8-px grab area (resize cursor; `border.strong` wash on hover, `focus.ring` line while focused or dragged). It is a focusable separator: ← → move it 8 px, Home and End take the pane to its narrowest and widest, Enter collapses the sidebar and brings it back at its old width; dragging the sidebar below half its minimum collapses it, and a double click restores the default width. A collapsed sidebar keeps its splitter beside the rail.
- **Show and hide.** ⌘⇧D shows or hides the sidebar (compact windows: over the main pane); ⌘. the right panel (focus goes into it). Esc closes whichever is over the main pane. Overlaid panes use elevation 3.
- **Saved.** Sizes, the collapsed sidebar and the open right panel are saved shortly after a change and restored at the next start.

### 5.1 Adaptive layout (every window size)

Kizuna adapts its **layout** to the window, never by scaling the UI. Every screen is designed for all three width classes and must stay fully usable at the minimum window size.

| Size class | Window width | Layout |
|---|---|---|
| **Compact** | < 700 px (min 360) | One column. Sidebar collapses to the rail (opens as an overlay); the right panel, pickers and secondary panes open as full-height sheets; multi-column grids reflow to one column; dialogs go full width with a 16-px margin |
| **Medium** | 700–899 px | Sidebar beside the main pane; the right panel overlays the main pane instead of pushing it |
| **Wide** | ≥ 900 px | Full layout: rail, sidebar, main pane, pushing right panel; message list capped at the 860-px reading width and centred |
| **Short** (height) | < 560 px | Tighter vertical rhythm: header 40 px, composer max 30 % of the pane, banners collapse to one line |

Rules:
- **Reflow, don't shrink.** Text never shrinks below its type role to make something fit; content wraps, grids drop columns, and toolbars move overflow actions into a "More" menu.
- **No horizontal scrolling** of UI. Only code blocks, wide tables and images may scroll sideways, inside their own container.
- **Fluid inside fixed outside.** Rails, headers and controls keep their token sizes; the space between and the content area flex. Minimum targets (24 × 24) hold at every size.
- **Text scaling** (90–130 %) and size classes compose: a larger text size reaches the next-smaller class sooner, by design.
- **Same keyboard model in every class:** a collapsed sidebar or sheet is still reachable with F6 and closes with Esc.
- `client/ui-kit` computes the class from the window (`SizeClass`), so views branch on the class, never on raw pixel widths. Window minimum: 360 × 480 (`layout-window-min-*`).

## 6. Density

| | Comfortable (default) | Compact |
|---|---|---|
| Message body | 14 / 20 | 13 / 18 |
| Avatar in message | 36 px | 24 px (and inline with the name) |
| Message group gap | 16 px | 8 px |
| Sidebar row height | 32 px | 26 px |
| Grouping window | same author within 5 min | same |

## 7. Motion

Motion explains **cause and effect**: where something came from, where it went, and that your action worked. It is never decoration.

### 7.1 Principles

1. **Instant feedback.** Every input gets a visible response within one frame, and it completes within 120 ms (`duration-fast`).
2. **Physical and interruptible.** Anything the user can interrupt or drag uses a **spring**. GPUI springs keep their velocity when retargeted, so a reversed gesture never jumps.
3. **Directional.** Things enter from where they live and leave the way they came: menus from their anchor, the right panel from the right, toasts from below, the next workspace from its side of the rail.
4. **Fast in, gentle out.** Entrances use `ease-enter`; exits use `ease-exit` at about 75 % of the entrance duration.
5. **Never block or shift reading.** Animation never delays input, and the message list never moves under the reader's eye.
6. **Respect the person.** With the OS "reduce motion" setting, GPUI renders end states (no frames scheduled); we additionally swap movement for opacity fades of 80 ms or less. Decorative loops (typing dots, shimmer) run at 60 fps max (`with_max_fps`) to save battery and pause when the window is hidden.

### 7.2 Tokens

| Durations | | Easing | | Springs (stiffness, damping, mass) | |
|---|---|---|---|---|---|
| `duration-instant` | 80 ms | `ease-standard` | `cubic-bezier(0.2, 0, 0, 1)` | `spring-snappy` | 500, 40, 1 (ζ 0.89): toggles, small controls |
| `duration-fast` | 120 ms | `ease-enter` | `cubic-bezier(0.05, 0.7, 0.1, 1)` | `spring-gentle` | 220, 26, 1 (ζ 0.88): panels, reorder, banners |
| `duration-base` | 180 ms | `ease-exit` | `cubic-bezier(0.3, 0, 0.8, 0.15)` | `spring-bouncy` | 400, 18, 1 (ζ 0.45): delight only |
| `duration-moderate` | 240 ms | `ease-linear` | progress, loops | | |
| `duration-slow` | 320 ms | | | | |
| `duration-deliberate` | 420 ms (onboarding only) · `duration-loop` 1200 ms | | | | |

**GPUI mapping.** Containers animate **position, size, opacity and colour** (`with_animation` / `with_spring` on `left/top`, `w/h`, `opacity`, `Hsla`). **Scale and rotation** apply to SVG (icons, emoji, presence shapes) through `Transformation`. Easing curves are implemented as `Fn(f32) -> f32` in `ui-kit`; the springs are `SpringConfig::new(k, c, m)`.

### 7.3 Choreography catalogue

| Moment | Motion | Tokens |
|---|---|---|
| **Send a message** (optimistic) | Appears instantly at 60 % opacity with a small clock; on the server ack it fades to 100 % and the clock fades out. On failure: a `danger` icon plus Retry, with **no shake** | `duration-base`, `ease-standard` |
| **New incoming message** (at bottom) | Fades in and rises 4 px | `duration-fast`, `ease-enter` |
| **New messages while scrolled up** | "N new messages ↓" pill slides up 8 px from the composer edge; clicking it scrolls smoothly to the first unread | `spring-gentle` |
| **Reaction added** | Emoji pops (SVG scale 0.6 → 1, slight overshoot); its count rolls vertically | `spring-bouncy`; count `duration-fast` |
| **Typing indicator** | Three dots in a wave (opacity 0.3 → 1, 2-px lift), staggered 150 ms, synced app-wide | `duration-loop`, `repeat_synced`, 60 fps |
| **Unread pill appears / changes** | Appears by growing from 0 (bouncy); count changes roll up 8 px | `spring-bouncy` / `duration-fast` |
| **Presence changes** | Colour and shape cross-fade; when someone in your DMs comes **online**, one soft ring ripples out once (never loops) | `duration-moderate` |
| **Hover a card or attachment** | Lifts 1 px, level 1 → 2 | `duration-fast`, `ease-standard` |
| **Press a button** | Sinks: `shadow-pressed` plus 1 px down; springs back on release | `spring-snappy` |
| **Menu / popover** | Fades in and travels 4 px from its anchor side; exits fade only | `duration-fast` `ease-enter`; exit `duration-instant` `ease-exit` |
| **Tooltip** | Fades after a 400 ms hover delay; instant between neighbouring tooltips | `duration-instant` |
| **Right panel** (thread, members) | Slides 24 px in from the right and fades; content inside staggers 20 ms per block | `spring-gentle` |
| **Modal / quick switcher** | Scrim fades; dialog rises 8 px and fades | `spring-gentle`; exit 180 ms `ease-exit` |
| **Sheet** | Slides in from the window's edge, its full width (compact windows: from the bottom, its full height), and fades | `spring-gentle` |
| **Toast** | Rises 16 px from bottom-right; auto-dismiss fades with 8 px drift | `spring-gentle`; exit `duration-base` `ease-exit` |
| **Connection banner** | Slides down from under the title bar, pushing content gently (never overlapping it) | `spring-gentle` |
| **Channel switch** | Cross-fade of the message pane only (no slide, so reading stays calm); the sidebar selection bar glides to the new row | `duration-fast`; bar `spring-snappy` |
| **Workspace switch** | Shared-axis: the pane slides 24 px in the direction of the rail order and cross-fades | `duration-slow`, `ease-standard` |
| **Sidebar collapse / resize** | Width follows the pointer (spring with the pointer as target) | `spring-gentle` |
| **Drag to reorder** | Lifted item to level 5 + 2 % size; others make room; drop settles into place | `spring-gentle` |
| **Loading** | Skeleton shimmer: a soft highlight sweeps left to right, synced app-wide (one clock for every loop: shimmer, spinner, indeterminate bar) | `duration-loop`, `ease-linear` |
| **Toggle** (checkbox, switch) | The check grows in; the knob slides to its side. Only when the value changes, never on first appearance | `spring-snappy` |
| **Theme change** | Whole window cross-fades | `duration-moderate` |
| **List load** | First screen of items fades in with a 20-ms stagger, at most 6 items (the rest appear at once) | `duration-fast`, `ease-enter` |

## 8. Iconography

- **Lucide** (ISC licence), outline style, 1.5-px stroke, bundled as SVG.
- Sizes: 16 px (inline, sidebar, menus) and 20 px (toolbar, header actions); 24 px only in empty states.
- Icons inherit text colour; active/selected states may switch to the filled variant (e.g. a filled pin when pinned).
- Bundled: Lucide 1.87.0, stroke set to 1.5, embedded in the binary (`client/ui-kit/assets/icons`, `ui-kit::icon`); add icons there as screens need them. Icons are decoration: the control they sit in carries the accessible name.
- Every icon-only button has a tooltip with its name and shortcut.

## 9. Component anatomy (key pieces)

| Component | Spec |
|---|---|
| **Button** | Height 32 (compact 28), padding 12 × 6, `radius.md`, Body strong 14. Variants: *primary* (`accent.solid`, `text.on-accent`, `shadow-button`; pressed = `shadow-pressed`), *secondary* (`bg.hover` fill, `text.primary`), *ghost* (transparent, hover `bg.hover`), *danger* (`danger.solid` fill, `text.on-danger`, only for irreversible actions; `danger` itself is too light for white text in dark themes). Pressed sinks 1 px. Disabled and loading as in §10: a loading button shows a 16-px spinner over its label (the width stays) and keeps focus |
| **Icon button** | 32 × 32 (compact 28), `radius.md`, a 16-px icon in `text.secondary` (`text.primary` on hover, `bg.hover` fill); always with a tooltip naming it |
| **Input** | Height 32, `bg.sunken`, 1-px `border.control`, `radius.md`; focus = 2-px `focus.ring` outside the border; error = `danger` border + a Small `danger.text` message below with a circle-alert icon (the field's description, announced when it appears); once shown, the error updates as the person types and clears when fixed. Disabled as in §10 (not editable) |
| **Checkbox** | 16-px box, `radius.sm`, 1-px `border.control`; on = `accent.solid` fill with a 12-px check in `text.on-accent`; mixed = a minus ("select all" over a partly chosen list; a click turns everything on). The label is part of the target; Space toggles; the check grows in with `spring-snappy` |
| **Switch** | 32 × 20 track, `radius.full`: off `border.control` with a `bg.app` knob, on `accent.solid` with a `text.on-accent` knob (14 px, 3 px inset), sliding with `spring-snappy`. For settings that apply at once (otherwise a checkbox) |
| **Radio group** | 16-px circles in `border.control`; the chosen one `accent.solid` with a 6-px `text.on-accent` dot. One tab stop; ↑ ↓ ← → move and choose, wrapping |
| **Tabs** | Row of 36-px tabs over a 1-px `border.subtle` rule; Body `text.secondary`, the selected one Body strong `text.primary` over a 2-px `accent.solid` bar. One tab stop; ← → move and select (tabs follow focus); the panel below is named like its tab |
| **Select** | A secondary button reading the current value and a chevron (named "Label: value"); opens a menu below it with the current choice checked |
| **Text editor / composer** | Same field as Input; multi-line grows from its minimum (3 lines); the rich editor stops at 40 % of the window and scrolls inside (the caret stays in view, the wheel scrolls it before the page), and the composer uses `radius.lg` + `shadow-2` when focused. Inside (WYSIWYG, no markers): caret 2 px `text.primary`; selection `bg.selected` (unfocused `bg.hover`); **bold** Inter Bold, *italic* Inter Italic; inline code JetBrains Mono on `bg.hover`; link `accent.text` underlined; spoiler tinted `border.subtle` (the author still reads it); mention chip `mention.text` 600 on `mention.bg`; list markers `text.secondary` in a 24-px gutter per level (• ◦ ▪, numbers count per level); quote = 3-px `border.strong` bar + 14-px inset; code block = full-width `bg.hover` band, mono, 10-px inset; placeholder `text.muted`; text being composed by an input method is underlined |
| **Menu** (context menu, `/` menu, mention picker) | `bg.overlay`, 1-px `border.subtle`, `radius.lg`, `shadow-3`, 4-px inner padding, 220–320 px wide (lists 280 px, up to 320 px tall, then scroll). Rows: 8 × 6-px padding, `radius.md`, the highlighted or focused row on `bg.hover`; a 20-px glyph column in `text.muted` (✓ for formats that are on); label in Body, an optional second line in Small `text.muted`; key caps right-aligned in Small `text.muted`; › for a submenu, which opens beside its row; destructive rows in `danger.text`, unavailable ones in `text.disabled`. Groups are split by a 1-px `border.subtle` rule (menus) or a Caption heading (`/` menu). Menus stay 8 px inside the window and flip above or to the other side when there is no room. While a menu is open nothing behind it is hovered or scrolls: the menu scrolls itself, and ↑ ↓ keep the highlighted row in view |
| **Selection toolbar** | A Menu surface in one row, 4-px padding, 2-px gaps; 28-px square buttons, `radius.md`; a format that is on uses `bg.selected` + `accent.text`; glyphs drawn in their own style (**B**, *I*, ~~S~~, `mono`); sits 4 px above the selection |
| **Block handle** | ⠿ in Small `text.muted`, 16 px wide, line-high, in a 24-px gutter left of the rich editor's text; `bg.hover` on hover; open-hand cursor. While dragging, a 2-px `accent.solid` line shows where the block lands |
| **Link dialog** | Menu surface, 320 px wide, 12-px padding: the address field, an error line in Small `danger.text`, then "Remove link" (ghost, `danger.text`) and "Apply" (`accent.solid`) right-aligned |
| **Avatar** | Sizes 20 · 24 · 32 · 36 · 40 · 64 · 96, `radius.full`; fallback = initials (one below 28 px, else first and last word; SemiBold, 40 % of the size) in `text.on-avatar` on `avatar.1`–`avatar.6`, picked from the user ID (≥ 5:1; ≥ 8.5:1 in high contrast). Screen readers hear "name, presence" unless the name is already beside it |
| **Presence** | Badge on the avatar's bottom-right with a ring in the surface colour: 8 px (avatars ≤ 24), 10 px (≤ 40), 14 px (64), 18 px (96); ring 2 px (3 px on 64 and 96). Shape + colour: **online** filled circle · **idle** crescent · **do not disturb** circle with a bar · **offline** hollow ring |
| **Unread pill** | Micro 11 / 600, min-width 18, height 18, `radius.full`, `accent.solid` + `text.on-accent`; "99+" above 99 (screen readers hear the exact count). Without a count: an 8-px `accent.solid` dot |
| **Sidebar row** | Height 32, 16-px icon, Small 13; unread = Body strong + `text.primary`; selected = `bg.selected` + `text.primary`; muted = `text.muted` |
| **Message** | Avatar 36 + 12 gap; first line = author (Body strong) + time (Caption muted, tabular); body Body 14 / 20; hover = `bg.hover` + floating action bar (react · reply · thread · more) at top-right, `radius.md`, elevation 1. Consecutive messages by one author show no avatar or name (the text keeps its 48-px inset); a run starts with 16 px above it |
| **Message list** | Newest at the bottom, on `bg.app`. Only the rows on screen (plus ~800 px either side) are laid out, so 100 000 messages cost what one screen does. At the bottom it stays there as messages arrive; scrolled up, nothing moves, and the "N new messages ↓" pill (compact primary button, `radius.full`, 16 px above the list's bottom edge) counts what arrived and jumps back down; far up with nothing new, the same pill reads "Jump to present". Older history loads a page at a time as the reader nears the oldest loaded message, and what is on screen does not move. The keyboard's place is a 2-px `focus.ring` frame inside the row, on `bg.hover`, so the text never shifts |
| **Code block** | JetBrains Mono 13 / 20, `bg.sunken`, `radius.lg`, 12-px padding, copy button on hover |
| **Tooltip** | Caption 12, `bg.overlay`, 1-px `border.subtle`, `shadow-3`, `radius.sm`, 8 × 4-px padding; the shortcut in a key cap. Shows after 400 ms of hover and **at once on keyboard focus**, centred 4 px below its control (flips above at the window's bottom); Esc hides one shown by focus. Every icon-only button has one |
| **Toast** | Bottom-right, 16 px from the edges, 360 px wide, `bg.overlay`, 1-px `border.subtle` with a 4-px left bar (`accent.solid` info, `success` success, `danger` error), `radius.lg`, `shadow-3`; Body text, then the action (ghost, `accent.text`) and a × close button. Rises 16 px as it fades in. Text wraps; the buttons never shrink. Auto-dismiss after 5 s, paused while hovered or while one of its buttons has focus (2 s more after; a click on the text does not pause it); errors stay until dismissed. At most three; the oldest gives way. Never takes focus; its buttons come last in the Tab order |
| **Popover** | Menu surface (`bg.overlay`, `shadow-3`, `radius.lg`), 12-px padding, 220–360 px wide, 4 px below its trigger (flips above), 8 px inside the window; scrolls itself when taller. Focus goes to its first control; Tab past either end, Esc or a click outside closes it |
| **Dialog** | Modal, level 4 over `scrim`: `bg.raised`, `radius.xl`, `shadow-4`, up to 440 px wide and 85 % of the window tall, centred (16-px margin on compact windows). Title in Title 2, text in Body `text.secondary`, buttons right-aligned in the footer with the primary last; focus starts on the safe choice (Cancel). Rises 8 px as it fades in. Destructive questions are alert dialogs, which a click on the scrim does not close |
| **Progress bar** | 4 px, `radius.full`, `accent.solid` on a `bg.hover` track; named, with its value as a percentage. Unknown length: a 30 % segment sweeps across (`duration-loop`); under reduced motion the track fills faintly instead |
| **Spinner** | A quarter arc on a faint ring (25 %) of its colour, one turn per `duration-loop`; 16 px in buttons and rows, 24 px alone. Named when it stands alone; still under reduced motion. Never full-screen |
| **Skeleton** | Blocks in `bg.hover` (`radius.sm`; round for avatars) shaped like what they stand for, with the `shimmer` highlight sweeping in step app-wide; inside a busy group named for what is loading ("Loading messages") |
| **Banner** | Full width, at least 36 px, `bg.sunken` between 1-px `border.subtle` rules: a 16-px icon in the severity's colour (info `accent.text`, success `success`, warning `warning`, danger `danger`), Small `text.primary` message, then an optional compact ghost action. Announced when it appears (danger assertively) |
| **Empty state** | Centred: a 24-px icon in `text.muted`, Title 3, one Body `text.secondary` sentence (max 360 px), then one primary action |
| **Error state** | Inline next to what failed: a circle-alert icon in `danger`, then what happened and what to do in Small `danger.text`, then a compact Try again; announced assertively |
| **Scroll area** | A pane that scrolls shows a 6-px `border.strong` thumb on its right edge, 2 px in (8 px `text.muted` while hovered or dragged), sized to how much is visible (at least 32 px), only when the content overflows. Drag the thumb, press the track to jump, or use the wheel over it. Pointer-only: keyboard and screen-reader users scroll by moving focus |
| **Divider** | 1 px `border.subtle`; a labelled divider ("Today", "New messages") centres a Caption `text.muted` label between two rules |
| **Sheet** | Modal, level 4 over `scrim`: a 400-px panel from the right edge, full height (compact windows: from the bottom, full width, 85 % tall), `radius.xl` on its inner corners; title and a × close button in the header, content scrolling between header and footer. Slides in from the edge as it fades in |

## 10. States

| State | Treatment |
|---|---|
| Hover | `bg.hover` (`duration-instant`); cards and attachments also lift to level 2 and travel 1 px up |
| Pressed | Surface sinks: `shadow-pressed` + 1 px down, one colour step deeper; springs back on release (`spring-snappy`) |
| Selected | `bg.selected` + `text.primary` (+ 2-px accent bar for the active channel) |
| Focus (keyboard) | `glow-focus`: 2-px ring + soft accent glow, appearing over `duration-instant`; keyboard focus only (`:focus-visible` semantics) |
| Disabled | 40 % opacity, no hover, `not-allowed` cursor; skipped by Tab and ignores the pointer, but screen readers still list it as unavailable; a tooltip (on hover) explains why when permissions are the reason |
| Loading | Skeleton blocks in `bg.hover` with a synced 1.2-s shimmer sweep (static under reduced motion); in a control, a spinner over its label (busy, focus kept, presses ignored); never a full-screen spinner |
| Empty | Short sentence + one primary action (e.g. "No messages yet. Say hello 👋" + composer focus) |
| Error | Inline, next to what failed, with what happened + what to do; retry action when possible |
| Offline / reconnecting | Thin banner under the title bar in `warning`; content stays readable from cache |

## 11. Accessibility and keyboard

Accessibility is a requirement, not a polish pass: every component is keyboard-operable and screen-reader-labelled **when it is built**, and CI proves it (focus-order walks and accessibility-tree snapshots via GPUI's AccessKit integration; see the software design, Phase 1, slices 1.2–1.5).

### 11.1 Standards

- WCAG 2.2 AA everywhere; the **high-contrast theme** meets 7:1 for text and 4.5:1 for UI shapes (verified, §2).
- Target size ≥ 24 × 24 px (WCAG 2.5.8); rows and buttons are 32 px tall.
- Colour is never the only signal (presence shapes, unread weight, error icons + text).
- Respects OS settings: reduce motion, increase contrast, reduce transparency (vibrancy off), and text size (the whole type ramp scales 90–130 %).
  - **Reduce motion:** animations show their end state (GPUI's `reduce_motion`, read from the OS at start and whenever a window becomes active).
  - **Increase contrast:** "Follow system" switches to the high-contrast theme; an explicit theme choice still wins.
  - **Reduce transparency:** recorded and shown in the inspector; it matters once translucent surfaces (vibrancy) arrive, which then fall back to opaque `bg-sidebar`.
  - **Text size:** type is set in rems, and the window's rem follows the OS size (where the OS has one for apps) or the person's own: **⌘+ / ⌘− / ⌘0** step 10 % between 90 % and 130 %. Spacing does not scale; rows grow with their text (minimum heights, never fixed ones).

### 11.2 Keyboard model

| Mechanism | Behaviour |
|---|---|
| **Regions** | **F6 / Shift-F6** cycle the panes: workspace rail → sidebar → message list → composer → right panel. Each pane remembers its last focused item |
| **Tab order** | Within a pane, Tab / Shift-Tab follow visual order. Composite widgets (lists, menus, rail, tabs, toolbars) are **one tab stop** with **roving focus** inside |
| **Roving focus** | Arrow keys move, Home/End jump, type-ahead letters find (channels, people, menu items), Enter/Space activate |
| **Message list** | One tab stop. ↑/↓ moves between messages (arriving starts at the newest one on screen), Page Up / Page Down by a screenful less one, Home / End to the oldest loaded and the newest; the view scrolls only when the message isn't wholly in view. Enter opens actions; R reply, T thread, E edit (own), + react, P pin, Delete (own, with confirmation). Esc returns to the composer |
| **Overlays** | Focus moves into the overlay and returns to its trigger on close. Esc always closes the topmost overlay. Only modals (dialogs, sheets) trap Tab and F6. While a menu, popover, dialog or sheet is open nothing behind it is hovered, clicked or scrolled; a click outside closes it (except alert dialogs). Stacking: menus, popovers, dialogs and sheets stack in the order they opened (a menu opened from a dialog sits over it); toasts over all of them; tooltips over everything |
| **Visible focus** | Always `glow-focus` for keyboard focus; never removed, never colour-only |
| **No traps** | Outside modals, focus can always leave a widget with Tab, F6 or Esc |
| **Shortcuts** | One registry: every shortcut is rebindable (Settings → Keybindings), conflict-checked, shown in tooltips and menus, and listed on the **⌘/** sheet. Core set: ⌘K switcher · ⌥↑/↓ previous/next channel · ⌥⇧↑/↓ previous/next unread · ⌘⇧A threads · ↑ (empty composer) edit last message · Esc mark read / close |
| **Rebinding rules** | A new binding is refused when it collides with another shortcut in the same key context, is not a real key, or is a plain character without ⌘ / Ctrl / ⌥ (it would swallow typing). `secondary-` means ⌘ on macOS and Ctrl elsewhere; key caps follow each OS (`⌘/` vs `ctrl-/`) |
| **Lost focus** | When a pane disappears with focus inside (the sidebar collapsing in a narrow window), focus moves to the main pane, never to nowhere |
| **Windows** | The ⌘/ sheet and other modals open inside the window that asked for them, not as separate windows. The shortcut registry and the theme are app-wide; focus, F6 regions and open overlays belong to each window, so several windows work independently |

### 11.3 Screen readers (VoiceOver, Narrator/NVDA, Orca)

| Part of the UI | Exposed as |
|---|---|
| Workspace rail | List of workspaces; each item: name, unread state ("3 mentions") |
| Sidebar | Tree: sections (expanded/collapsed) → channels with name, privacy, unread/mention counts, muted state |
| Message list | List with **position in set** ("message 3,412 of 100,000", without materialising every row: only rows on screen are in the tree, each with its position in the whole channel); the keyboard's message is the list's **active descendant**, so it is read as focused while focus stays on the list; each item: author, time, content, edited, reactions summary, thread summary |
| Composer | Multi-line text field with value, caret and selection (synthetic text-run children), placeholder, slow-mode or permission state |
| Presence | Part of the person's label ("Mei Chen, online"), never a colour alone |
| Buttons and icon buttons | Role button + label + shortcut (`keyshortcuts`) |
| Menus, dialogs, toasts | Proper roles; dialogs are modal; toasts and new incoming messages are announced **politely** (they never interrupt typing); errors are announced assertively |
| Headings and landmarks | Screen titles are headings (level 1, sections level 2–3); panes are landmarks (`Navigation`, `Main`, `Complementary`) with names |
| Text | Plain strings are **not** in the tree. Text that is not already the name of its container is exposed with `a11y::text` (a `Label`); groups of facts are lists whose items are named by what they say ("text-muted on bg-app: 6.52 to 1, minimum 4.5, pass"). Symbols are spoken as words ("✓" → "ok", keys as `Meta+/`) |
| Status lines | `Status` role, so changes are announced politely (server status, "Opened #design") |

### 11.4 How it's verified

1. **CI, every commit:** accessibility-tree snapshots per screen (`debug_a11y_tree_json` from real macOS windows, `apps/kizuna-desktop/tests/a11y/*.txt`); the build fails on a control or named container without a name, a focusable element with no role, a tab stop missing from the tree, or any unreviewed change to roles, names and states. Plus focus-order walks and contrast checks.
   - The **accessibility inspector** (Gallery → Accessibility, ⌘⌥I) shows the same tree live, with the focused node highlighted, the problems above, the OS settings in effect and text-size controls.
   - GPUI builds the tree only while assistive technology asks for it; the desktop app turns it on the way VoiceOver does (macOS), so the inspector and the snapshots see what a screen reader gets.
2. **Each phase:** a manual VoiceOver pass on macOS with a short scripted checklist (send a message, reply in a thread, react, switch channel, open settings), keyboard-only.
3. **Before release:** NVDA on Windows and Orca on Linux, plus a review against the WCAG 2.2 AA checklist.

## 12. Voice and tone

- **Calm, concise, human.** Short sentences, everyday words, no jargon ("Couldn't send. Retry?" not "Message delivery failed (error 503)").
- **Sentence case** everywhere (buttons, menus, headers). No ALL CAPS, no Title Case.
- Name the action on buttons ("Delete channel", not "OK"); confirmations repeat the consequence.
- Errors: what happened + what the user can do, never blame ("This file is over 100 MB. Try a smaller file.").
- No exclamation marks in system text; emoji only in friendly empty states, never in errors.
- Technical detail (error IDs, trace IDs) goes behind "Details", not in the headline.

## 13. From language to code

- `client/ui-kit/src/tokens.rs`: the scales and semantic tokens above as Rust constants; a `Theme` struct (`light`, `dark`, `high_contrast`) holding semantic tokens only. A snapshot test (`client/ui-kit/tests/tokens_match_design.rs`) fails if any value differs from `docs/design/design-tokens.json`, and `contrast.rs` re-runs the 93 WCAG checks in CI.
- The theme follows the OS: GPUI's window appearance is observed and the theme swaps live (cross-fade `motion.standard`); the user can override in Settings → Appearance.
- Spacing, radius, type and motion tokens live in the same crate; views import tokens, never literals. A CI check (`cargo xtask check-boundaries`) rejects colour literals outside `ui-kit`.
- Motion lives in `client/ui-kit/src/motion.rs`: duration and easing constants, the three `SpringConfig`s, and helpers (`enter_from(side)`, `lift()`, `press()`, `pop()`), so views never hand-tune curves.
- The **Gallery** window (slice 1.1, growing with every component) renders every token and component in all three themes, with each motion pattern playable on demand; it is the visual-regression baseline. Since slice 1.2 it is also the keyboard baseline: tests walk its exact Tab order and drive every control without a pointer.
- Keyboard behaviour (§11.2) comes from `client/ui-kit`: `focus` (roving lists, type-ahead, F6 regions, focus return, modal traps), `shortcuts` (the registry) and `shortcut_sheet` (⌘/). Views never bind keys directly.
- Everything drawn over the window comes from `ui-kit::overlay` (slice 1.6): `Slot` (open, close, focus back), `layer` (pointer, scroll and click-outside handling, scrim for modals), `attach` (placement with flipping), the stacking order, `Popover`, `Dialog` (dialogs and sheets), `Toaster` and `tooltip`. Menus are `ui-kit::menu`.
- Core components (slice 1.7): `ui-kit::button` (`Button`: styles, compact, disabled, loading; `icon_button`), `choice` (checkbox, switch, radio group, tabs, select button), `avatar` (avatar, presence, unread pill and dot), `status` (spinner, progress, skeleton and `loading`, banner, empty and error states, dividers), `scroll` (the scrollbar) and `icon`. Looping motion uses `motion::loop_phase` (one app-wide clock, still under reduced motion); transitions on a value change use `motion::changes`.
- The shell's pane rules are `ui-kit::shell` (slice 1.9): `PaneSizes` (saved with `client-core::prefs`), `arrange` (what shows where, for a window width) and `splitter`; the app's window is `apps/kizuna-desktop/src/shell.rs`.
- Long lists are `ui-kit::virtual_list` (slice 1.8) over GPUI's `list`: the owner draws a row from its position in the whole set and loads older pages on `NeedOlder`; the list keeps the anchor, the keyboard place, the pill and the accessibility positions. `rows_on_screen()` says what the reader can see. `scroll::list_scrollbar` is its bar. A headless bench (`just bench-list`: real text shaping and GPU, no window) fails if any frame of a 100 000-message scroll takes over 16 ms.
- Text fields and the composer are `ui-kit::text_editor` over the `client/rich-text` model (ADR 026): one view, configured as single-line, plain multi-line or rich. Editor shortcuts live in the registry under the `Editor` key context, so they show on the ⌘/ sheet and can be rebound.
- Accessibility (§11.1, §11.3) comes from `client/ui-kit`: `a11y` (OS settings, text size, `a11y::text`, the tree as data with its `problems()`) and `inspector` (the pane). Each window's root view calls `a11y::follow`; the app reads OS settings in `apps/kizuna-desktop/src/os_access.rs` (safe `objc2` calls, no `unsafe`).
- Changes to this document come first; token changes then follow in code.
