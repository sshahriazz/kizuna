# Kizuna: Design Language v2 (desktop)

> **Personality:** warm, unhurried, kind, crafted: **Washi** (和紙, hand-made paper), a well-kept notebook you share with the people you work and play with · **Accent:** tea-green teal (OKLCH hue 192) on warm paper neutrals (hue 72) · **Theme:** follows the OS: light and dark designed equally, each with a high-contrast version (four themes, one palette)
> **Implementation:** `client/ui-kit` v2 design tokens, generated from `docs/design/design-tokens.json` v2, which `docs/design/tokens.py` builds from `docs/design/palette.json` (colour, §2) and this document (`tokens.py --check` fails if the two differ; the contrast report and the reference page `design-language.html` come from the same run). Until task P5 swaps them in, the v2 generator and its outputs live in `docs/design/v2/`, because desktop v1 still reads v1's `docs/design/design-tokens.json`. No view ever uses a raw colour, size or duration; it uses a token from this document. Identity chosen by the owner from three directions in [`docs/design/identity/`](design/identity/README.md) (Q1, 2026-12-08), with Sumi's compact spacing as the compact density and Matsuri's person-coloured names (an option) and reaction burst borrowed.
> **Status:** v2.0 draft, 2026-12-08: desktop v2, Washi identity; sections written by work-list tasks D1–D8. (v1.9, the calm indigo language that desktop v1 was built with, is in git history.)

---

## 1. Principles

1. **Conversation first.** People and their words are the content; chrome recedes into paper and ink. The most saturated thing on screen is something the user needs to act on: an unread mention, a primary button, a focus ring.
2. **Paper, not glass.** Surfaces are sheets of warm paper laid on each other. Depth comes from soft, low shadows and a hairline edge, never from blur, glow or gradients.
3. **One calm colour.** Tea-green marks only three things: you, what you can act on, and what needs you. Status colours are only for status, people colours only for people; none of them is ever decoration.
4. **Room to breathe.** Comfortable by default, with generous space between people. A compact density exists for those who want more on screen (§6), but the default is relaxed.
5. **Soft, settling motion.** Things ease in and settle, like paper landing on a desk. Nothing blinks, loops or pulses to get attention. The one burst of delight is a new reaction (§7). Reduce motion is always respected.
6. **Fast to scan.** Hierarchy comes from weight and colour before size; alignment sits on a 4 px grid; times and counts use tabular numbers.
7. **Kind words.** States say what happened and what to do, in plain words: "Couldn't send. Try again." Never codes, never blame (§12).
8. **Keyboard first, pointer friendly.** Every action has a visible focus state and a shortcut; every target is at least 24 × 24 px.
9. **Never colour alone.** Presence, unread, mentions, errors and people always pair colour with a shape, icon or text.
10. **One design, four themes.** Light, dark and both high-contrast themes are the same design with different token values, never separate designs. There is one palette: no saturation setting and no custom accent.

## 2. Colour

Every colour comes from `docs/design/palette.py`, which builds the scales in OKLCH, resolves the semantic tokens of all four themes, writes `docs/design/palette.json` and checks contrast (WCAG 2.2). The tables below are its output (`python3 docs/design/palette.py --markdown`); to change a colour, change the script, run it, and regenerate the tokens. Values are sRGB hex, `#rrggbbaa` where translucent; the kit turns them into GPUI `Hsla` once, when the theme is built.

### 2.1 Scales

Six scales of 12 steps, each step with one role (Radix's model). Every scale uses the same lightness ladder per base theme, so step *n* has the same job and about the same lightness in every hue; chroma tapers towards both ends, and a few of steps 9–12 are tuned where a contrast pair needs it. Chroma is reduced where a colour would fall outside sRGB, keeping hue and lightness. The high-contrast themes start from the light or dark scales and replace the values that need to be stronger (listed in `palette.py`).

| Step | Role | Typical tokens |
|---|---|---|
| 1 | App background | `bg-app` (light), `bg-sidebar` (dark) |
| 2 | Subtle background | `bg-sidebar` and `mention-bg` (light), `bg-app` (dark) |
| 3 | UI element background | `bg-rail` (light), `bg-raised` (dark), `accent-subtle`, status `-bg` |
| 4 | Hovered UI element | `bg-selected`, `bg-overlay` (dark), `mention-pill-bg` (light) |
| 5 | Selected / active element | `mention-pill-bg` (dark) |
| 6 | Subtle border, separator | `border-subtle` |
| 7 | UI element border | `border-strong`, `accent-border`, status `-border` |
| 8 | Strong border, hovered border | `text-disabled` |
| 9 | Solid fill | `accent-solid`, `focus-ring`, `border-control`, status `-solid` |
| 10 | Hovered solid fill | `accent-solid-hover`, `danger-solid-hover` |
| 11 | Low-contrast text | `text-muted` (light), `accent-text`, status `-text` |
| 12 | High-contrast text | `text-primary`, `mention-pill-text` |

Steps 9 and 10 are saturated; they cover small areas only (buttons, pills, dots, a bar).

| Scale | Hue | Character |
|---|---|---|
| `neutral` | 72 | Warm paper and ink (chroma up to 0.018), so greys read as paper, not steel |
| `accent` | 192 | Deep tea-green teal: calm, unusual in chat apps, far from v1's indigo |
| `success` | 145 | Leaf green |
| `warning` | 70 | Amber ochre |
| `danger` | 28 | Brick red |
| `info` | 248 | Ink blue |

| Scale | Theme | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `neutral` | light | `#fefaf7` | `#faf5ef` | `#f4eee7` | `#ede7df` | `#e5dfd7` | `#dbd4cc` | `#cdc5bb` | `#b5aca3` | `#877f75` | `#787067` | `#635c54` | `#24201a` |
| `neutral` | dark | `#12100e` | `#191512` | `#211d18` | `#28241e` | `#302b25` | `#3a342e` | `#49423b` | `#615951` | `#877f75` | `#968e84` | `#c4bcb3` | `#f2ece4` |
| `accent` | light | `#f2fefd` | `#eaf9f8` | `#dcf5f4` | `#cff0ee` | `#c1e9e7` | `#a0e4e1` | `#84d7d4` | `#59c1be` | `#007c79` | `#006c6a` | `#006966` | `#003634` |
| `accent` | dark | `#011414` | `#011b1a` | `#002322` | `#002b2a` | `#003432` | `#003e3d` | `#004f4d` | `#006966` | `#48c7c3` | `#6dd9d5` | `#73d8d4` | `#d1f8f5` |
| `success` | light | `#f5fef5` | `#ecfbeb` | `#dff7de` | `#d2f2d2` | `#c5edc5` | `#b5e4b5` | `#9fd7a0` | `#7ec180` | `#3b8841` | `#2b7532` | `#2c6a31` | `#032907` |
| `success` | dark | `#071407` | `#0a1b0a` | `#0b240d` | `#0c2c0f` | `#0c3510` | `#134017` | `#1a511f` | `#2c6a31` | `#5bb661` | `#71c575` | `#91d993` | `#d8f7d8` |
| `warning` | light | `#fffaf5` | `#fff4e8` | `#ffecd6` | `#ffe3c3` | `#fed9b0` | `#f8cd9c` | `#efbb80` | `#dca158` | `#bf7b0f` | `#a86b02` | `#875814` | `#301b00` |
| `warning` | dark | `#190e02` | `#211202` | `#2c1800` | `#361f00` | `#3f2500` | `#4c2e00` | `#5f3a00` | `#7e4f00` | `#f0a646` | `#fab45f` | `#f9be78` | `#ffe9d0` |
| `danger` | light | `#fffaf9` | `#fff3f1` | `#ffeae6` | `#ffe0db` | `#ffd5ce` | `#ffc5bd` | `#ffaea3` | `#fa887b` | `#bd3931` | `#a82e27` | `#a8372e` | `#410705` |
| `danger` | dark | `#1f0907` | `#280c09` | `#360f0b` | `#44100c` | `#52110d` | `#601914` | `#77211c` | `#98342c` | `#c0453b` | `#af3d34` | `#f8a59a` | `#ffe6e3` |
| `info` | light | `#f8fcff` | `#eff7ff` | `#e3f1ff` | `#d6ebff` | `#c8e4ff` | `#b4daff` | `#98ccfd` | `#76b4ee` | `#2376b9` | `#1764a0` | `#13619d` | `#00223e` |
| `info` | dark | `#06111d` | `#081726` | `#081f33` | `#072640` | `#062e4e` | `#0c385b` | `#134671` | `#235e91` | `#63aaec` | `#7abaf7` | `#95cafc` | `#dfefff` |

**People.** Six hues for everyone else and one reserved for you. Each other person gets a slot from a stable hash of their account ID (mod 6), so they keep their colour on every device; your own account always gets `-self`, the accent hue, and nobody else's hue comes within 50° of it. Washi's people hues were 30, 75, 140, 200, 255 and 320; 200 sat 8° from the accent, so it became 350, and 320 moved to 305 to keep the spacing even.

| Slot | Hue | Colour | Avatar fill | Name |
|---|---|---|---|---|
| 1 | 30 | Terracotta | `avatar-1` | `name-1` |
| 2 | 75 | Ochre | `avatar-2` | `name-2` |
| 3 | 140 | Moss | `avatar-3` | `name-3` |
| 4 | 255 | Blue | `avatar-4` | `name-4` |
| 5 | 305 | Plum | `avatar-5` | `name-5` |
| 6 | 350 | Rose | `avatar-6` | `name-6` |
| you | 192 | Tea-green (the accent) | `avatar-self` | `name-self` |

Each theme uses one lightness and chroma for all avatar fills and one for all names, so every person is equally readable: avatars L 0.52 / C 0.10 (light), 0.50 / 0.09 (dark), 0.38 / 0.09 (both high-contrast themes); names L 0.46 / C 0.11 (light), 0.80 / 0.09 (dark), 0.36 / 0.10 (high-contrast light), 0.88 / 0.07 (high-contrast dark).

### 2.2 Semantic tokens

UI code uses **only** these names; switching theme swaps the values. Names are kebab-case here and in `design-tokens.json`, and snake_case fields in Rust (`bg-app` is `colors.bg_app`). The raw scale steps are in `palette.json` for the generators and the reference page, never for views.

- **Surfaces** step from back to front: **rail < sunken < sidebar < app < raised < overlay**. In light and dark each is a distinct value, so a card never melts into the page and a menu never melts into a card (the checker fails if two match). The high-contrast themes may share values (white, or black) because there every edge has a visible border.
- **State layers** (`bg-hover`, `bg-control`, `bg-pressed`, `text-selection`) are translucent: warm ink in the light themes, warm white in the dark ones, laid over whatever surface is underneath. One value works on every surface, and a chip inside a hovered row stays a step apart from the row. `bg-selected` and `bg-highlight` are opaque.
- **Depth.** `shadow-ink` is the colour of every drop shadow and is opaque here; each shadow layer applies its own opacity (§4.1). `rim-light` is the dark themes' top-edge highlight, and `scrim` dims everything behind a modal.
- **Status triplets.** Each status (success, warning, danger, info) has a background (`-bg`), a border (`-border`) and a text-and-icon colour (`-text`) that are used together on banners, toasts and inline notices, plus `-solid` for dots, filled badges and buttons.
- **People.** `avatar-*` are the fallback fills behind initials (in `text-on-avatar`) when someone has no picture. `name-*` colour a sender's name only when the user turns on the **Colour names by person** option (off by default); otherwise names are `text-primary`.

| Token | Light | Dark | HC light | HC dark | Use |
|---|---|---|---|---|---|
| `bg-rail` | `#f4eee7` | `#0e0c09` | `#faf5ef` | `#000000` | Workspace rail: the furthest back. |
| `bg-sunken` | `#f7f1eb` | `#110e0b` | `#fefaf7` | `#000000` | Text inputs and code blocks: set into the surface. |
| `bg-sidebar` | `#faf5ef` | `#12100e` | `#fefaf7` | `#000000` | Channel sidebar: one step back from bg-app. |
| `bg-app` | `#fefaf7` | `#191512` | `#ffffff` | `#090705` | Main pane and message list (surface 0). |
| `bg-raised` | `#fffdfa` | `#211d18` | `#ffffff` | `#14110e` | Cards, attachments, the composer (surface 1); with border-subtle and a soft shadow. |
| `bg-overlay` | `#fffffe` | `#28241e` | `#ffffff` | `#181512` | Menus, popovers, dialogs, toasts (surface 2). |
| `scrim` | `#1c150c66` | `#00000099` | `#1c150c99` | `#000000cc` | Backdrop behind modals. |
| `rim-light` | `#ffffff00` | `#ffffff0f` | `#ffffff00` | `#ffffff00` | Top-edge highlight on raised surfaces in the dark theme (none in high contrast, §4.1). |
| `shadow-ink` | `#5c3c18` | `#000000` | `#5c3c18` | `#000000` | Colour of every drop shadow, only ever at a level's opacity (§4.1): warm brown in light, black in dark. |
| `shimmer` | `#ffffff99` | `#ffffff0f` | `#ffffff99` | `#ffffff1a` | The highlight that sweeps over skeleton blocks (bg-control). |
| `bg-hover` | `#372b1d0e` | `#f9f4ee0f` | `#372b1d1a` | `#f9f4ee1f` | State layer: hovered rows, messages, items and ghost buttons. |
| `bg-control` | `#372b1d13` | `#f9f4ee14` | `#372b1d12` | `#f9f4ee1a` | Resting fill of secondary buttons, chips, tags and inline code. |
| `bg-pressed` | `#372b1d1c` | `#f9f4ee1f` | `#372b1d29` | `#f9f4ee2e` | State layer: pressed, and hovered chips or secondary buttons. |
| `bg-selected` | `#cff0ee` | `#002b2a` | `#dcf5f4` | `#023634` | Selected channel or row (opaque); text-primary sits on it. |
| `bg-highlight` | `#feefcb` | `#31240e` | `#fdeab6` | `#2e1e01` | A message you jumped to (link, search, pin, reply): a warm marker tint that fades out. |
| `text-selection` | `#007c7938` | `#48c7c352` | `#007c794c` | `#48c7c366` | Selected text in messages and inputs. |
| `border-subtle` | `#dbd4cc` | `#3a342e` | `#787068` | `#777069` | Dividers and card edges. |
| `border-strong` | `#cdc5bb` | `#49423b` | `#534c44` | `#a49d95` | Emphasised dividers; edges of menus and floating toolbars. |
| `border-control` | `#877f75` | `#877f75` | `#4d463e` | `#b0aaa1` | Outlines of inputs, checkboxes, radios and switches (3:1). |
| `text-primary` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` | Body text and names on every surface. |
| `text-secondary` | `#47413a` | `#c4bcb3` | `#28231e` | `#ebe7e2` | Secondary labels, channel names in the sidebar. |
| `text-muted` | `#635c54` | `#b0aaa1` | `#3c3731` | `#dcd6d0` | Timestamps, hints, muted channels. |
| `text-disabled` | `#b5aca3` | `#615951` | `#b5aca3` | `#615951` | Disabled controls only (exempt from contrast; pair with a tooltip). |
| `accent-solid` | `#007c79` | `#48c7c3` | `#005351` | `#7be6e2` | Primary buttons, active switches, unread and mention pills, the mention bar. |
| `accent-solid-hover` | `#006c6a` | `#6dd9d5` | `#004140` | `#aef4f0` | Primary hover and press: moves away from text-on-accent, so contrast only grows. |
| `accent-subtle` | `#dcf5f4` | `#002322` | `#dcf5f4` | `#002322` | Accent-tinted fills: your reaction chip, a just-sent message. |
| `accent-border` | `#84d7d4` | `#004f4d` | `#16716f` | `#51b0ad` | Edge of accent-subtle fills (your reaction chip). |
| `accent-text` | `#006966` | `#73d8d4` | `#004745` | `#97e9e5` | Links and accent labels. |
| `text-on-accent` | `#ffffff` | `#12100e` | `#ffffff` | `#000000` | Text and icons on accent-solid. |
| `focus-ring` | `#007c79` | `#48c7c3` | `#005351` | `#81ede8` | 2 px keyboard focus ring, drawn inside the control over a 2 px bg-app halo (ring-focus, §4.1) (3:1). |
| `mention-bg` | `#eaf9f8` | `#002322` | `#eaf9f8` | `#02201f` | Row of a message that mentions you, with an accent-solid bar on its left edge. |
| `mention-pill-bg` | `#cff0ee` | `#003432` | `#cff0ee` | `#004140` | The inline @name or @here pill. |
| `mention-pill-text` | `#003634` | `#d1f8f5` | `#002b2a` | `#ffffff` | Text of the @name pill. |
| `unread-dot` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` | Unread mark: the 8 px pill on the rail and the dot (a badge without a count). |
| `code-bg` | `#f7f1eb` | `#110e0b` | `#fefaf7` | `#000000` | Code blocks and inline code. |
| `code-keyword` | `#006966` | `#73d8d4` | `#004745` | `#97e9e5` | Syntax: keywords. |
| `code-string` | `#2c6a31` | `#91d993` | `#18491c` | `#a9ebab` | Syntax: strings. |
| `code-comment` | `#696259` | `#b0aaa1` | `#3c3731` | `#cfcac4` | Syntax: comments. |
| `success-bg` | `#dff7de` | `#0b240d` | `#dff7de` | `#0b240d` | Success banner and toast fill (status triplet). |
| `success-border` | `#9fd7a0` | `#1a511f` | `#9fd7a0` | `#1a511f` | Success banner edge (status triplet; decorative). |
| `success-text` | `#2c6a31` | `#91d993` | `#18491c` | `#a9ebab` | Success text and icons (status triplet). |
| `success-solid` | `#3b8841` | `#5bb661` | `#236228` | `#7bd77f` | Success dots and filled badges (3:1). |
| `warning-bg` | `#ffecd6` | `#2c1800` | `#ffecd6` | `#2c1800` | Warning banner and toast fill (status triplet). |
| `warning-border` | `#efbb80` | `#5f3a00` | `#efbb80` | `#5f3a00` | Warning banner edge (status triplet; decorative). |
| `warning-text` | `#875814` | `#f9be78` | `#5d3904` | `#ffcd94` | Warning text and icons (status triplet). |
| `warning-solid` | `#bf7b0f` | `#f0a646` | `#7b4c00` | `#ffbb69` | Warning dots and filled badges (3:1). |
| `danger-bg` | `#ffeae6` | `#360f0b` | `#ffeae6` | `#360f0b` | Danger banner and toast fill (status triplet). |
| `danger-border` | `#ffaea3` | `#77211c` | `#ffaea3` | `#77211c` | Danger banner edge (status triplet; decorative). |
| `danger-text` | `#a8372e` | `#f8a59a` | `#791a16` | `#ffbfb6` | Danger text and icons (status triplet). |
| `danger-solid` | `#bd3931` | `#c0453b` | `#94221d` | `#fb998c` | Danger dots and filled badges (3:1). |
| `danger-solid-hover` | `#a82e27` | `#af3d34` | `#791a16` | `#ffbfb6` | Danger button hover and press. |
| `text-on-danger` | `#ffffff` | `#ffffff` | `#ffffff` | `#000000` | Text on danger-solid. |
| `info-bg` | `#e3f1ff` | `#081f33` | `#e3f1ff` | `#081f33` | Info banner and toast fill (status triplet). |
| `info-border` | `#98ccfd` | `#134671` | `#98ccfd` | `#134671` | Info banner edge (status triplet; decorative). |
| `info-text` | `#13619d` | `#95cafc` | `#003f6d` | `#b2d9ff` | Info text and icons (status triplet). |
| `info-solid` | `#2376b9` | `#63aaec` | `#005590` | `#85c4ff` | Info dots and filled badges (3:1). |
| `presence-online` | `#3b8841` | `#5bb661` | `#236228` | `#7bd77f` | Online: filled circle. |
| `presence-idle` | `#bf7b0f` | `#f0a646` | `#7b4c00` | `#ffbb69` | Idle: crescent. |
| `presence-dnd` | `#bd3931` | `#c0453b` | `#94221d` | `#fb998c` | Do not disturb: circle with a bar. |
| `presence-offline` | `#877f75` | `#877f75` | `#56524d` | `#b5b0aa` | Offline: hollow ring. |
| `text-on-avatar` | `#ffffff` | `#ffffff` | `#ffffff` | `#ffffff` | Initials on avatar-1 to avatar-6 and avatar-self. |
| `avatar-1` | `#9a5146` | `#8f4e44` | `#6a2d24` | `#6a2d24` | Avatar fallback fill, hue 30; picked by account ID. |
| `avatar-2` | `#8a5f18` | `#815b1f` | `#5b3b00` | `#5b3b00` | Avatar fallback fill, hue 75; picked by account ID. |
| `avatar-3` | `#48773e` | `#46703d` | `#254e1c` | `#254e1c` | Avatar fallback fill, hue 140; picked by account ID. |
| `avatar-4` | `#3f6aa1` | `#3e6596` | `#1d4371` | `#1d4371` | Avatar fallback fill, hue 255; picked by account ID. |
| `avatar-5` | `#765997` | `#6f558c` | `#4e3468` | `#4e3468` | Avatar fallback fill, hue 305; picked by account ID. |
| `avatar-6` | `#934f71` | `#894d6a` | `#642c49` | `#642c49` | Avatar fallback fill, hue 350; picked by account ID. |
| `avatar-self` | `#007976` | `#007270` | `#004d4b` | `#004d4b` | Your own avatar fallback: the accent hue, reserved for you. |
| `name-1` | `#8b3c31` | `#f2a89b` | `#68231b` | `#ffc9bf` | Name colour, hue 30, when names are coloured by person. |
| `name-2` | `#774f00` | `#e0b67b` | `#543600` | `#f3d2a4` | Name colour, hue 75, when names are coloured by person. |
| `name-3` | `#336627` | `#9fcc95` | `#1b490f` | `#c0e3b8` | Name colour, hue 140, when names are coloured by person. |
| `name-4` | `#285994` | `#97c1f7` | `#113d70` | `#bedaff` | Name colour, hue 255, when names are coloured by person. |
| `name-5` | `#674689` | `#cbafed` | `#4a2d66` | `#e2ccfd` | Name colour, hue 305, when names are coloured by person. |
| `name-6` | `#843b61` | `#eba6c6` | `#622344` | `#fcc5de` | Name colour, hue 350, when names are coloured by person. |
| `name-self` | `#006663` | `#72d0cd` | `#004745` | `#a1e7e3` | Your own name when names are coloured by person: the accent hue. |

**Renamed from v1** (everything else keeps its v1 name and meaning):

| v1 | v2 | Why |
|---|---|---|
| `success`, `warning` | `success-solid`, `warning-solid` | Status sets are now triplets plus a solid; icons use `-text` |
| `danger` | `danger-solid` (fills, dots) or `danger-text` (icons) | v1 had both `danger` and `danger-solid` with the same light value |
| `mention-text` | `mention-pill-text` | The @name now sits on its own pill (`mention-pill-bg`), not on the row |
| `avatar-1` … `avatar-8` | `avatar-1` … `avatar-6`, `avatar-self` | Six hues for others, the accent reserved for you; v1's seven and eight are gone |
| theme `high-contrast` | `high-contrast-light`, `high-contrast-dark` | High contrast exists in both appearances, as macOS's "Increase contrast" does |
| scales `neutral-50` … `-950`, `indigo-*`, `green-*`, `amber-*`, `red-*`, `ink-0` … `-7` | `neutral`, `accent`, `success`, `warning`, `danger`, `info`, steps 1–12 | 12 steps with one role each; dark surfaces come from the dark ladder instead of a separate ink run |

New in v2: `bg-highlight`, `text-selection`, `accent-border`, `mention-pill-bg`, the `-bg` and `-border` of every status, the whole `info` set, `code-bg`, `code-keyword`, `code-string`, `code-comment`, `shadow-ink`, `unread-dot`, `avatar-self` and `name-1` … `name-self`.

### 2.3 Rules

- **Contrast (WCAG 2.2).** Text is at least 4.5:1, and UI parts (control outlines, the focus ring, solid fills, presence shapes, status dots) at least 3:1. The high-contrast themes ask for 7:1 and 4.5:1. Translucent tokens are checked laid over each surface they are drawn on. `palette.py` checks 212 pairs per theme (848 in all) and exits 1 if any fails; `text-disabled` and the decorative status borders are exempt.
- **Every surface a message sits on** is checked for `text-primary`, `text-secondary`, `text-muted`, `accent-text` and every `name-*`: `bg-app`, `bg-raised`, `bg-highlight` and `mention-bg`, each plain and hovered (`bg-hover` over it). That covers the plain message, the hovered one, the one you jumped to, the one that mentions you, and the thread pane on either `bg-app` or `bg-raised`.
- **Hover moves away from the text.** `accent-solid-hover` and `danger-solid-hover` change in the direction that makes the text on them stronger: deeper under white text (light, and danger in dark), lighter under dark text (the accent in dark). Contrast never drops on hover.
- **Mentions of you:** the row is `mention-bg` with an `accent-solid` bar on its left edge (colour plus shape); the @name itself is a pill, `mention-pill-text` on `mention-pill-bg`, for anyone mentioned.
- **Jumping to a message** (a link, search result, pin or reply) tints it `bg-highlight`, a warm marker colour kept apart from the accent, which then fades away (timing in §7).
- **Unread** is a bold name in `text-primary`, and the rail's unread pill and the unread dot are `unread-dot`; the **mention count** is an `accent-solid` pill with `text-on-accent`. Muted channels drop to `text-muted` and never show a pill unless you were mentioned.
- **The accent means you, action or attention.** It is never used for decoration, branding flourishes or large fills; steps 9–10 cover small areas only.
- **Status colours mean status.** Green, amber, red and blue are never decoration, and people hues never stand in for status.
- **People colours are identity, not meaning.** A person's colour is always beside their name or initials, never on its own. Person-coloured names are off by default; when on, they apply to sender names in the message list and the thread pane only (the sidebar, member list and menus keep `text-primary`). Your own name and fallback avatar use the reserved accent hue.
- **One palette.** No saturation setting, no custom accent, no per-workspace theme colours. Colour comes only from tokens: no raw hex, `rgb()` or `hsla()` in views, and no gradients.
- **GPUI:** colours are `Hsla`, converted once from the hex here when the theme is built. Translucent tokens are fills with alpha over the surface; the checker composites them in gamma-encoded sRGB, as browsers do. Divs have no transforms, so colour and opacity carry most state changes.

## 3. Typography

Washi's type: **Figtree** for everything people read and type, **Fraunces** only for the names of places (workspace and channel titles, onboarding and empty-state headlines), **DM Mono** for code. One set of fonts on every OS: v1's rule that macOS uses its system font (SF Pro) for UI text is gone. All three are bundled as **static TrueType files**, because GPUI's text system doesn't use variable-font axes. The values match the Washi identity page (`docs/design/identity/washi.html`, *Typography*) that the owner chose.

### 3.1 Families

| Use | Family (as GPUI names it) | Designer | Styles used | Why |
|---|---|---|---|---|
| Text: all UI and message text | **Figtree** | Erik Kennedy | 400, 500, 600, 700, italic 400, bold italic 700 | Friendly, open geometric sans; reads well at 13–15 px; has tabular figures |
| Titles: names of places | **Fraunces 14pt** | Undercase Type (Phaedra Charles, Flavia Zimbardi) | 600 only | A soft "Old Style" serif that makes workspace and channel names feel like headings in a notebook |
| Code | **DM Mono** | Colophon Foundry | 400 only | Soft, round monospace that matches Figtree; 0/O and 1/l/I are distinct |
| Emoji | The emoji font (set chosen by D6, emoji section) | — | — | Colour glyphs drawn through font fallback |

**Fraunces is never used for running text, numbers that change, or anything a person types.** If a workspace or channel name has a character Fraunces doesn't cover (Greek, Cyrillic, CJK, Arabic and other non-Latin scripts), draw that whole title in Figtree 700 at the same size and line height, rather than mixing a serif with fallback glyphs inside one name. Check once per title string with the font's character map, and cache the result with the string.

**Emoji in text.** An emoji in a line of text takes the size of the role around it (15 px in `body`, 12.5 px in `caption`), sits on the same baseline, and never makes the line taller: the role's line height holds. Emoji come from the emoji font through the fallback chain (§3.4); if D6 bundles a set, its family goes first in the fallback list on every OS. Emoji-only messages, reaction chips and the picker have their own sizes in the emoji section (D6).

### 3.2 The ramp

Sizes and line heights are in px at 100 % (one px = one GPUI logical pixel). These are the comfortable-density values, which are the default.

| Role | Family | Size / line height | Weight | Tracking | Figures | Used for |
|---|---|---|---|---|---|---|
| `display` | Fraunces 14pt | 32 / 38 | 600 | 0 | proportional | Onboarding and empty-state headlines |
| `title` | Fraunces 14pt | 20 / 26 | 600 | 0 | proportional | Channel name in the header, workspace name in the sidebar header, dialog and settings-page titles |
| `heading` | Figtree | 16 / 22 | 700 | 0 | proportional | Section headers in settings, panels and dialogs |
| `body` | Figtree | 15 / 22 | 400 | 0 | proportional | Message text, most UI text, inputs and the composer |
| `body-strong` | Figtree | 15 / 22 | 700 | 0 | proportional | Author names, **bold** in messages |
| `label` | Figtree | 14.5 / 20 | 400; 600 when selected, 700 when unread | 0 | proportional | Sidebar rows, member rows, menu items. Buttons use `body` at weight 600 |
| `small` | Figtree | 13.5 / 20 | 500 | 0 | proportional | Secondary text: channel topic, file details, thread summary, the account strip, hints under inputs |
| `caption` | Figtree | 12.5 / 16 | 600 | 0 | **tabular** | Timestamps, counts, category labels, the day divider (which sets its line height to 20) |
| `micro` | Figtree | 11 / 14 | 700 | 0 | **tabular** | Unread and mention badges, key-hint caps. The hover time in the message gutter uses `micro` at weight 400 |
| `code` | DM Mono | 13 / 21 | 400 | 0 | fixed width | Code blocks. Inline code is 13 px inside the line height of the role around it |
| `body-compact` | Figtree | 14 / 20 | 400 | 0 | proportional | Message text in compact density (§6) |

- **Density.** §6 (Density, D3) owns which parts change in compact density. The only type size compact density may use is `body-compact`; every other role stays the same.
- **Tracking is 0 everywhere,** because GPUI's `TextStyle` has no letter-spacing (checked in 0.3.15 and 0.3.16). The identity page tightened `title` by −0.01em (−0.2 px at 20 px); GPUI can't draw that, and the difference is too small to fake. If GPUI gains letter-spacing, `title` and `display` take −0.01em.
- **Italic** is a style of a role, not a role: `body` italic uses Figtree Italic and `body-strong` italic uses Figtree Bold Italic. Other weights in italic resolve to the nearest bundled italic (400 or 700). Fraunces and DM Mono are never italic or bold: a bold or italic mark over inline code keeps DM Mono 400.
- **Hierarchy** comes from weight and colour first, size second. The message list uses only `body`, `body-strong`, `small`, `caption`, `micro` and `code`. Text colours (`text-primary`, `text-secondary`, `text-muted`, `accent-text`) belong to §2.
- **Minimum size.** `micro` (11 px) is for badges, key caps and the gutter time only. Text people read is never below `caption` (12.5 px), and paragraphs are never below `small` (13.5 px).
- **User scaling.** The font-size setting (90 %–130 %) multiplies every size and line height in the ramp. Line heights are rounded to whole pixels after scaling.
- **Avatar initials** use Figtree 700 at 0.38 × the avatar size. Avatar sizes belong to §4.

### 3.3 Numerals

| Font | Tabular figures? | Rule |
|---|---|---|
| Figtree | **Yes.** `tnum` is in the font's GSUB (checked in `Figtree-Regular.ttf`, version 2.001); the default figures are proportional | `caption` and `micro` turn on `tnum` through GPUI's `FontFeatures` (`("tnum", 1)`). So do times, counts, badges, file sizes, durations, upload progress and any number in a column or one that changes while shown. Numbers in running text (`body`, `small`) stay proportional |
| Fraunces 14pt | **No** (no `tnum` feature) | Titles may contain numbers, but numbers that change or need to line up are never set in Fraunces |
| DM Mono | Not needed: every glyph is the same width (all digits are 600 units) | — |

Badge counts over 99 show "99+", so a badge never grows past three characters.

### 3.4 Fallback per OS

The bundled fonts cover Latin only. Figtree has Latin-1 and Latin Extended-A but almost no Latin Extended-B, no Vietnamese, Greek or Cyrillic. Fraunces adds Latin Extended-B and Vietnamese. User names, channel names and messages can be in any script, so every other character comes from the OS through GPUI's font fallback. GPUI tries the families in the style's `FontFallbacks` list first, then the platform's own fallback.

| Script (expected font) | macOS (first) | Windows | Linux |
|---|---|---|---|
| How the OS chooses | CoreText cascade list for the user's preferred languages (GPUI's `cascade_list_for_languages`) | DirectWrite system font fallback, using the user's default locale (`GetUserDefaultLocaleName`) | cosmic-text 0.19 per-script lists, then its common list (Noto Sans, DejaVu Sans, FreeSans, …, Noto Color Emoji) |
| Latin Extended-B, Vietnamese, Greek, Cyrillic | SF Pro (system font) | Segoe UI | Noto Sans, then DejaVu Sans |
| Japanese (kana; kanji when the language is Japanese) | Hiragino Sans | Yu Gothic UI | Noto Sans CJK JP |
| Chinese, Simplified | PingFang SC | Microsoft YaHei UI | Noto Sans CJK SC |
| Chinese, Traditional (Taiwan; Hong Kong) | PingFang TC; PingFang HK | Microsoft JhengHei UI | Noto Sans CJK TC; Noto Sans CJK HK |
| Korean | Apple SD Gothic Neo | Malgun Gothic | Noto Sans CJK KR |
| Arabic, Hebrew, Thai, Devanagari and others | The system font for that script (for example Geeza Pro, Thonburi, Kohinoor Devanagari) | Segoe UI, Leelawadee UI, Nirmala UI and others | Noto Sans Arabic, Noto Sans Hebrew, Noto Sans Thai, Noto Sans Devanagari, … |
| Symbols the fonts lack (⌘ ⌥ ⇧ ✓, thin and narrow no-break spaces) | SF Pro, Apple Symbols | Segoe UI Symbol | Noto Sans Symbols, Noto Sans Symbols2 |
| Emoji (unless D6 bundles a set) | Apple Color Emoji | Segoe UI Emoji | Noto Color Emoji |

- **Han characters follow the reader's language,** not the writer's. A name in kanji is drawn with Japanese glyph shapes on a Japanese system and Chinese shapes on a Chinese one. That is what every native app does, and we can't know a name's language. macOS and Windows already work this way.
- **Linux needs one fix (K1).** cosmic-text picks the CJK font only when the locale is exactly `ja`, `ko`, `zh-TW` or `zh-HK`, but real locales are `ja-JP`, `ko-KR` and so on. Without a fix, kanji fall to Noto Sans CJK SC, while kana always go to JP. So on Linux the kit puts one family at the head of `FontFallbacks`, chosen from the locale's language: `ja*` → Noto Sans CJK JP, `ko*` → Noto Sans CJK KR, `zh-TW` or `zh-Hant*` → Noto Sans CJK TC, `zh-HK` → Noto Sans CJK HK, anything else → none.
- **What each OS must have.** All the macOS fonts above ship with macOS. On Windows 11, Segoe UI, Segoe UI Emoji, Segoe UI Symbol, Yu Gothic UI, Microsoft YaHei UI, Microsoft JhengHei UI and Malgun Gothic are in the default install; Meiryo UI and the other CJK families are optional Feature-on-Demand packs, so we don't rely on them. On Linux, the CJK fonts come from distribution packages (`fonts-noto-cjk` on Debian and Ubuntu, `noto-fonts-cjk` on Arch, the `google-noto-sans-cjk` fonts on Fedora). The Linux packages should list them as recommended dependencies, along with Noto Sans and Noto Color Emoji. Without them, CJK text may show as missing-glyph boxes.
- **Times.** Some OS time formats put a narrow no-break space (U+202F) before "AM"/"PM", and Figtree doesn't have that character. The formatter replaces it with U+00A0, so the gap comes from Figtree, not a fallback font.
- **To verify in K1** (Gallery, each OS): a test line `Figtree Ωμέγα Привет Tiếng Việt 日本語 中文 한국어 עברית العربية ⌘⌥⇧ 👍` in `body`, `body-strong` and `title`. It checks that the fallback fonts above are the ones drawn, that the weight carries into fallback faces, and that right-to-left runs are ordered correctly. GPUI's bidirectional support hasn't been checked yet.

### 3.5 Truncation and wrapping

| Text | Lines | When it doesn't fit |
|---|---|---|
| Single-line labels: sidebar rows, workspace and channel titles, author names, tabs, menu items, member rows | 1 | End ellipsis: `TextOverflow::Truncate("…")` |
| File names (attachments, uploads, search results) | 1 | Middle ellipsis, so the extension stays: `TextOverflow::TruncateMiddle("…")`, for example `spacing-au…dit.pdf` |
| Channel topic in the header | 1 | End ellipsis; the full topic is in channel details |
| Reply quote, message previews in search, notification lists and thread summaries | 1 (reply quote) or 2 (the others) | `line_clamp` with an end ellipsis |
| Message text | Any | Wraps at word boundaries. A run with no break that is wider than the line (a URL, a hash) breaks between characters. CJK text may break between any two characters |
| Code blocks | Any | **No wrapping:** the block scrolls sideways. Inline code wraps like a word and may break between characters |
| Buttons, badges, timestamps, error and status messages | — | **Never truncated.** Buttons size to their label, badges cap at "99+", and messages wrap |

- When text is truncated, the full text stays reachable: it's the element's accessibility name, so screen readers read all of it, and a tooltip shows it on hover or keyboard focus.
- Truncation is done by GPUI's text layout, never by cutting strings in the view: cutting by `char` splits grapheme clusters (emoji with skin tones, combining accents).
- Line length: paragraphs in settings and dialogs are capped by the content widths in §5. The message list uses the pane's full width.

### 3.6 Font files to bundle

All files are TrueType (`glyf` outlines). The kit's font test checks for the `00 01 00 00` header, so every file here is TTF, never OTF/CFF. All are under the **SIL Open Font License 1.1**, and none declares a Reserved Font Name: each `OFL.txt` has only a copyright line. So subsetting and cutting instances under the original names is allowed. Each family's `OFL.txt` ships next to the files and in the app's notices, as v1 does today. Sizes are upstream bytes; "deflated" is what `build.rs` stores in the binary (measured with zlib level 9 on the Regular of each family, the rest estimated).

| File to bundle | Upstream source (pin this commit) | Font version | Size | Deflated |
|---|---|---|---|---|
| `Figtree-Regular.ttf` | `github.com/erikdkennedy/figtree`, `fonts/ttf/Figtree-Regular.ttf`, commit `48ad76bba9fa1d25241f5ef53382bf8143055ff5` (2025-04-02, "build fonts") | 2.001 | 57.5 KB | 31 KB |
| `Figtree-Medium.ttf` | same, `fonts/ttf/Figtree-Medium.ttf` | 2.001 | 57.3 KB | ≈ 31 KB |
| `Figtree-SemiBold.ttf` | same, `fonts/ttf/Figtree-SemiBold.ttf` | 2.001 | 57.6 KB | ≈ 31 KB |
| `Figtree-Bold.ttf` | same, `fonts/ttf/Figtree-Bold.ttf` | 2.001 | 57.7 KB | ≈ 31 KB |
| `Figtree-Italic.ttf` | same, `fonts/ttf/Figtree-Italic.ttf` | 2.001 | 56.9 KB | ≈ 31 KB |
| `Figtree-BoldItalic.ttf` | same, `fonts/ttf/Figtree-BoldItalic.ttf` | 2.001 | 57.6 KB | ≈ 31 KB |
| `Figtree-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `Fraunces14pt-SemiBold.ttf` (**cut by us**, see §3.7) | `github.com/undercasetype/Fraunces`, `fonts/variable/Fraunces[SOFT,WONK,opsz,wght].ttf`, commit `ea507ccb0a2a8a3f8644385c4de7fa3fa1078ffe` (2025-10-20, "build fonts") | 1.003 | 78.8 KB | 44 KB |
| `Fraunces-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `DMMono-Regular.ttf` | `github.com/googlefonts/dm-mono`, `exports/DMMono-Regular.ttf`, commit `57fadabfb200a77de2812540026c249dc3013077` (2020-04-15); byte-identical to `google/fonts` `ofl/dmmono/DMMono-Regular.ttf` | 1.000 | 49.7 KB | 26 KB |
| `DMMono-OFL.txt` | `github.com/google/fonts`, `ofl/dmmono/OFL.txt`. The DM Mono repository has no licence file; its README and the font's name table (IDs 13 and 14) state OFL 1.1 | — | 4.4 KB | — |

**Total:** about 470 KB of font files, about 260 KB deflated in the binary (v1's subset Inter and JetBrains Mono files are about 1.2 MB). Figtree is already Latin-only, so subsetting it saves little. If K1 subsets anyway, it uses v1's `pyftsubset` command (`client/ui-kit/assets/fonts/README.md`) and must keep `tnum`.

Not bundled: other Figtree weights; the static Fraunces files (see §3.7); DM Mono Medium, Light and the italics.

### 3.7 Fraunces: the one static instance we cut

Fraunces is variable upstream, with four axes: `opsz` 9–144, `SOFT` 0–100, `wght` 100–900 and `WONK` 0–1. The repository also ships static TTFs in `fonts/ttf/`, but only at optical sizes 9, 72 and 144 (`Fraunces9pt-*`, `Fraunces72pt-*`, `Fraunces144pt-*`, each also in Soft and SuperSoft). None of them is the face the identity page showed:

- **What the page drew** (checked against the font Google Fonts served for `family=Fraunces:wght@500;600`): Google pins the axes a page doesn't request to the Google Fonts axis-registry defaults. So the page drew **opsz 14, SOFT 0, WONK 0, wght 600** at every size.
  - The served file has only a `wght` axis. Its outlines match the upstream variable font cut at opsz 14 and SOFT 0 more closely than any other value tried (9–144; SOFT 0, 50 and 100).
  - Its baked-in `rvrn` substitution replaces `h m n s &` (and accented forms) with their `.alt` glyphs, which are the normal, upright forms that WONK 0 selects.
- **Optical size matters.** opsz changes stroke contrast, spacing and x-height; 9pt is looser and lower in contrast, while 72pt and 144pt are tight, high-contrast display cuts. 14 is what the owner saw.
- **WONK matters.** The upstream static files resolve WONK the way the variable font's default (WONK 1) does. The 9pt files use the normal forms, but the 72pt and 144pt files use the "wonky" leaning `h m n`. This was checked by comparing advance widths and bounds: for example `n` is 1169 units wide at 72pt, the same as the wonky glyph and not the normal `n.alt` at 1173. The page used the normal forms.
- **SOFT** is 0 on the page (sharp, not rounded, serifs), so the Soft and SuperSoft files don't match either.

So we cut **one** static instance: **opsz 14, SOFT 0, WONK 0, wght 600**. `display` (32 px) and `title` (20 px) both use it, as on the page. A separate opsz 32 file for `display` would be marginally truer to the type design, but it would add a file and differ from what the owner approved.

The cut, done once and committed with the fonts. Install fontTools first (`pip install 'fonttools>=4,<5'`; checked with 4.60.2):

1. Make the instance:
   `fonttools varLib.instancer 'Fraunces[SOFT,WONK,opsz,wght].ttf' wght=600 opsz=14 SOFT=0 WONK=0 --static -o Fraunces14pt-SemiBold.ttf`.
   `--update-name-table` fails here, because the STAT table has no axis value for opsz 14, so the names are set in step 3.
2. **Bake the WONK 0 forms into the cmap.** The instancer leaves them as a plain `rvrn` lookup. Point each code point that `rvrn` maps (`h m n s &`, `ñ` and the other accented forms: 26 in all) to its `.alt` glyph, then delete the `rvrn` feature. The normal forms then don't depend on whether CoreText, DirectWrite or cosmic-text applies `rvrn`.
3. **Rename in the upstream static style:**

   | Name ID | Value |
   |---|---|
   | 1 (family) | `Fraunces 14pt SemiBold` |
   | 2 (subfamily) | `Regular` |
   | 3 (unique ID) | `Version 1.003;Fraunces14pt-SemiBold (static instance cut with fontTools)` |
   | 4 (full name) | `Fraunces 14pt SemiBold` |
   | 6 (PostScript name) | `Fraunces14pt-SemiBold` |
   | 16 (typographic family) | `Fraunces 14pt` |
   | 17 (typographic subfamily) | `SemiBold` |
   | 25 (variations PostScript prefix) | removed |

   The licence (OFL 1.1, no Reserved Font Name) allows keeping "Fraunces". A distinct family name ("Fraunces 14pt") still avoids a clash with any Fraunces the user has installed. The OS/2 weight class is 600 (set by the instancer). Copyright and licence records (IDs 0, 13 and 14) are kept.
4. Result: 78.8 KB, 698 glyphs, Latin with Latin Extended-B and Vietnamese, features `aalt case liga locl ss01`, no `tnum`. A trial cut with these steps (fontTools 4.60.2, upstream 1.003) produced exactly this. The few lines of Python for steps 2 and 3 live next to the fonts with their README (K1).
5. **Hinting.** The upstream static files are run through ttfautohint; the cut is unhinted. At 19–32 px that is fine on macOS and Linux. K1 checks Windows at 100 % scale, and runs `ttfautohint` on the cut only if titles look soft there.

Figtree and DM Mono need no cut: every weight the ramp uses exists upstream as a static TTF.

## 4. Spacing, size, shape and elevation

Washi is sheets of warm paper laid on each other: a 4-px grid with an 8-px rhythm, round shapes whose radius grows with the size of the thing, hairline edges and soft, low shadows from one light above. Views use only the tokens below, never a raw number. A token marked **D** has a second value in compact density; §6 lists every one of them, and only there.

### Grid and space

- **Base unit 4 px; rhythm 8 px.** Gaps between groups and regions are multiples of 8 where they can be.
- **Half steps** (2, 6, 10, 14) exist for insets inside controls and rows, where Washi's round shapes need them. They are never used for gaps between regions.
- **Heights of controls and rows are even**, so text and icons centre on whole pixels.
- **Spacing does not scale with text size** (§11.1): rows have minimum heights and grow with their text.

| Token | px | Use |
|---|---|---|
| `space-0` | 0 | No gap |
| `space-0-5` | 2 | Gaps between nav rows; optical nudges |
| `space-1` | 4 | Icon to a small label; padding inside the selection toolbar |
| `space-1-5` | 6 | Inside chips and badges; label above a field |
| `space-2` | 8 | Default gap between controls; menu and composer inner padding; message plate margin |
| `space-2-5` | 10 | Row padding and icon gap in nav rows; sidebar inset |
| `space-3` | 12 | Card and popover padding; gap inside cards |
| `space-3-5` | 14 | Message plate inner padding; avatar to text |
| `space-4` | 16 | Composer from the pane edges; section gap in the sidebar; toast from the window edges |
| `space-5` | 20 | Pane header padding |
| `space-6` | 24 | Dialog padding; gap between form sections |
| `space-8` | 32 | Gap between page sections (settings) |
| `space-10` | 40 | Empty-state spacing |
| `space-12` | 48 | Onboarding and large empty states |
| `space-16` | 64 | Onboarding only |

Roles: inside a control 4–14 · between controls 8 · between groups 16–24 · between regions and page sections 24–48.

### Sizes

Every fixed size is a token. Controls that sit side by side share a height, so a button, an input and a select line up.

**Controls and rows**

| Token | px | Use |
|---|---|---|
| `size-control` | 38 **D** | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | 30 **D** | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | 34 **D** | Icon buttons in headers and toolbars |
| `size-tool` | 28 | Floating and selection toolbar tools |
| `size-row-nav` | 34 **D** | Sidebar and side-navigation rows |
| `size-row-menu` | 32 **D** | Menu, list-box and mention-picker rows |
| `size-row-line` | 40 **D** | One-line list rows with an avatar (members, people, search results) |
| `size-row-table` | 48 | Table rows |
| `size-tab` | 38 | Tabs |
| `size-chip` | 32 **D** | Filter and removable chips |
| `size-reaction` | 28 **D** | Reaction chips |
| `size-check` | 18 **D** | Checkbox box and radio circle |
| `size-switch` | 36 × 22 | Switch track (knob 16, 3 px inset) |
| `size-badge` | 18 | Count badge height and minimum width |
| `size-dot` | 8 | Unread dot, badge without a count |
| `size-progress` | 4 | Progress bar track |
| `size-scrollbar` | 6 (8 hovered) | Scroll thumb; its track is 12 |

**Icons** (Tabler, on a 24-px grid; which glyph goes where is §8)

| Token | px | Use |
|---|---|---|
| `size-icon-xs` | 12 | Section chevrons, the × in a chip |
| `size-icon-sm` | 14 | Inline with `small` text: reply quote, read check, toned text |
| `size-icon-md` | 16 | Rows, menus, buttons with a label, inputs |
| `size-icon-control` | 18 **D** | Icon buttons, header actions, composer tools |
| `size-icon-lg` | 20 | Rail tiles, file tiles, toolbar emphasis |
| `size-icon-xl` | 24 | A spinner on its own |
| `size-icon-empty` | 32 | Empty and error states |

**Avatars and presence.** Avatars are round at every size: 16 · 20 · 24 · 28 · 32 · 38 · 44 · 64 · 96 (`size-avatar-16` … `size-avatar-96`). Two are density tokens: `size-avatar-message` 38 **D** (the message column) and `size-avatar-row` 24 **D** (DMs in the sidebar, avatar stacks).

| Avatar | Presence badge | Ring (in the surface colour) |
|---|---|---|
| 16–24 | 8 | 2 |
| 28–44 | 12 | 2 |
| 64 | 14 | 3 |
| 96 | 18 | 3 |

**Hit targets.** Every pointer target is at least **24 × 24 px** (WCAG 2.5.8) in both densities and every size class. A drawing smaller than that (a presence badge, a chip's ×, an unread dot) either belongs to a larger target (the whole chip) or gets an invisible hit area of 24 × 24 centred on it. Compact density never goes below 24: Sumi's 22-px reactions become 24.

### Radii

Round and soft, never bubbly: the radius grows with the size of the thing.

| Token | px | Used by |
|---|---|---|
| `radius-xs` | 6 | Badges with square ends (labels, tags), inline code, mention chips in text, key caps, tooltips, checkboxes, skeleton blocks |
| `radius-sm` | 10 | Buttons, inputs, selects, icon buttons, nav and menu rows, segmented options, toolbar tools, file and icon tiles under 40 px |
| `radius-md` | 14 | Cards, files and link previews, code blocks, message plates (hover, mention, keyboard place), images in messages, icon tiles from 40 px |
| `radius-lg` | 18 | The composer, menus, popovers, toasts, the floating toolbar |
| `radius-xl` | 20 | Dialogs, sheets (inner corners only), the quick switcher |
| `radius-full` | 9999 | Avatars, presence, workspace tiles, chips, reactions, count badges, pills, switches, progress bars, the day-divider label |

Rules:
- **Concentric corners.** When a container holds a child close to its edge (8 px or less), the outer radius is the inner radius plus the gap: a menu (`radius-lg`, 8-px padding) around rows (`radius-sm`); the composer (`radius-lg`) around its send button (`radius-sm`).
- **Per corner.** GPUI sets each corner on its own; use it rather than drawing tricks: the rail's active pill (right corners 4, left 0), a sheet (inner corners `radius-xl`, the edge it slides from 0), the mention bar (right corners 3), joined buttons in a group (outer corners only).
- **GPUI clips to rectangles, not to rounded corners.** A child that touches a rounded edge gets the matching corners itself: an image in a card, a header band in a dialog, a selected row at the top of a menu.
- **Window corners are the OS's.** Kizuna never draws its own window frame radius.

### Borders and lines

| Width | Colour token | Used for |
|---|---|---|
| 1 px | `border-subtle` | Every edge of a raised surface, dividers, pane edges, splitters at rest, table rules |
| 1 px | `border-strong` | Hovered cards and chips, the floating toolbar's edge, every raised edge in high contrast, the splitter on hover |
| 1 px | `border-control` | Inputs, checkboxes, radios, switch tracks, the composer (≥ 3:1 against their surface) |
| 2 px | `focus-ring` | The keyboard focus ring (over a 2-px halo in `bg-app`, drawn inside the control); the splitter while focused or dragged |
| 2 px | `accent-solid` | The selected tab's bar, the drop line while dragging |
| 3 px | `accent-solid` | The mention bar on a message that mentions you |
| 3 px | a tone | The left bar of a toast or a toned panel |

- Borders are drawn **inside** an element's bounds in GPUI, so adding or thickening one never moves anything; a state change never changes a border's width (hover changes its colour only).
- A hairline is 1 logical pixel, 2 device pixels on Retina.
- Dashed lines (GPUI `border_dashed`) are only for "add" places: the add-workspace tile, a drop zone.
- A labelled divider ("Today", "New messages") centres its label between two 1-px rules; the label sits on a `radius-full` paper chip (`bg-raised`, `border-subtle`).

### 4.1 Depth: paper layers, one light source

Depth tells you what sits above what and what you can touch. Washi's depth is paper on paper: **each layer is a lighter sheet with a hairline edge and a soft, low, warm shadow**. Never blur behind a surface, never a glow.

- **One light source, straight above the screen.** Every drop shadow falls downwards: x offset 0, y offset > 0. Nothing is lit from the side or from below.
- **Two layers per level:** a tight *contact* shadow and a soft *key* shadow whose negative spread keeps it under the sheet, so it reads as paper resting close to the page, not floating.
- **A hairline edge** (`border-subtle`) on every raised surface, so depth survives low-contrast displays and high contrast.
- **Tone climbs with the level.** Light theme: the page is warm paper and raised sheets are brighter paper (`bg-raised`, `bg-overlay`). Dark theme ("lamplight"): each level is a step lighter: `bg-rail` < `bg-sidebar` < `bg-app` < `bg-raised` < `bg-overlay`.

**Levels**

| Level | Token | Used by | Surface |
|---|---|---|---|
| 0 page | `shadow-0` | Panes, rows, messages, reactions, chips, inputs (sunken), code blocks (sunken) | `bg-app`, `bg-sidebar`, `bg-rail`, `bg-sunken` |
| 1 sheet | `shadow-1` | Cards, files, link previews and attachments in messages | `bg-raised` |
| 2 lifted | `shadow-2` | The composer, a hovered card, the "N new messages" pill, the floating message toolbar, a selected attachment | `bg-raised` |
| 3 overlay | `shadow-3` | Menus, popovers, tooltips, toasts, the selection toolbar, a sidebar or right panel over the main pane | `bg-overlay` |
| 4 modal | `shadow-4` | Dialogs, sheets and the quick switcher (over `scrim`); an item being dragged | `bg-overlay` |

**GPUI values.** Each layer is one `BoxShadow { color, offset, blur_radius, spread_radius, inset }`. GPUI's `blur_radius` is the Gaussian **sigma**, half of a CSS blur: the HTML reference (D7) doubles it. The colour is `shadow-ink` at the opacity shown. The shadow follows the element's own corner radii.

| Token | Light: (x, y) · blur · spread · opacity | Dark: the same with black `shadow-ink` |
|---|---|---|
| `shadow-0` | none | none |
| `shadow-1` | (0, 1) · 1 · 0 · 9 % + (0, 6) · 7 · −6 · 11 % | (0, 1) · 1 · 0 · 45 % + (0, 6) · 7 · −6 · 55 % |
| `shadow-2` | (0, 2) · 2 · 0 · 8 % + (0, 10) · 9 · −8 · 14 % | (0, 2) · 2 · 0 · 40 % + (0, 10) · 9 · −8 · 70 % + rim |
| `shadow-3` | (0, 4) · 4 · 0 · 6 % + (0, 16) · 12 · −10 · 16 % | (0, 4) · 4 · 0 · 30 % + (0, 16) · 12 · −10 · 80 % + rim |
| `shadow-4` | (0, 6) · 6 · 0 · 8 % + (0, 24) · 12 · −8 · 20 % | (0, 6) · 6 · 0 · 40 % + (0, 24) · 12 · −8 · 85 % + rim |
| `shadow-button` | (0, 1) · 1 · 0 · 11 % | (0, 1) · 1 · 0 · 55 % |
| `shadow-pressed` | none: the shadow flattens | none |
| rim (dark only) | n/a | (0, 1) · 0 · 0, **inset**, `rim-light` |

In CSS terms the light `shadow-1` is `0 1px 2px` + `0 6px 14px -6px`; the values are Washi's sample page converted.

**Dark themes keep their depth** through tone first: shadows barely show on dark surfaces, so the level is carried by the lighter surface, the hairline edge and, from level 2, a faint **rim light** (an inset 1-px line along the top edge, the way a lamp catches the edge of a sheet). The shadows are black and stronger so they still separate an overlay from the page.

**High contrast (light and dark)** has no soft shadows: they are not a reliable cue there. Instead:
- levels 1 and 2: the surface's edge turns `border-strong`;
- levels 3 and 4: the edge turns `border-strong`, plus a 1-px outline outside it in the same colour (a `BoxShadow` with blur 0 and spread 1, cheap, and it moves no layout), so an overlay has a 2-px edge;
- no rim; the scrim is darker (D1's `scrim`).

**Cost.** GPUI draws each layer as a quad covering the shape grown by three times its blur, so cost grows with blur and area. So:
- blur never above 12 (24 in CSS terms);
- at most two drop layers plus the rim per surface;
- **no shadow on anything repeated in a list** (rows, messages, reactions): a list is level 0, and a message's attachments are the only level-1 sheets inside it;
- the theme builds each level's `Vec<BoxShadow>` once and hands out references; no view builds shadows while drawing.

**Materials and tactile details**

| Element | Treatment |
|---|---|
| **Sidebar and rail** | Opaque paper (`bg-sidebar`, `bg-rail`). Washi has no window vibrancy or blur: paper, not glass |
| **Buttons** | Primary and secondary rest at `shadow-button`. **Pressed:** the shadow flattens to `shadow-pressed` and the fill deepens (how fast: §7) |
| **Keyboard focus** | `ring-focus`: a 2-px `focus-ring` over a 2-px `bg-app` halo, drawn **inside** the control as inset shadows, so a neighbour can't cover it, a clip or scroll area can't cut it off, and no control needs spare padding round it. A bordered control's border takes `focus-ring` too. The composer uses the same ring (Washi has no glow) |
| **Composer** | `bg-raised`, `border-control`, `radius-lg`, `shadow-2` at rest and while focused (focus adds the ring) |
| **Cards and attachments** | Rest at level 1; hovered, level 2 and `border-strong` |
| **Modals** | Level 4 over `scrim` |
| **Dragged items** | Level 4. No scale: GPUI divs have no transform, and resizing a box would reflow it |

Rules: elevation always matches meaning (a menu is never level 1, a card never level 4). No glows, no gradients, no blur behind surfaces; shadows always fall downwards.

## 5. Layout

The window, left to right: the workspace rail, the sidebar, the main pane, and the right panel when open. Heights and widths below are tokens; **D** marks the ones that change with density (§6).

| Region | Token | Default | Range | Notes |
|---|---|---|---|---|
| Workspace rail | `layout-rail` | 72 **D** | fixed | Round workspace tiles (`size-rail-tile` 44 **D**), `space-rail-gap` 10 **D** apart, 12 from the top. Active: a 4-px `accent-solid` pill on the rail's left edge, 62 % of the tile tall, right corners rounded. Unread: the same pill 8 px tall in `unread-dot` |
| Title bar | `layout-titlebar` | 40 | fixed | Native traffic lights on macOS; the search field centred |
| Sidebar | `layout-sidebar` | 248 **D** | 220–360, collapsible | Head as tall as the pane header, with the workspace name. Rows inset `space-sidebar-inset` 10 **D**. Section headings in sentence case |
| Pane header | `layout-header` | 58 **D** | fixed | `title` (§3), topic in `small` `text-muted` after a 1-px divider, actions on the right; padding 20 left, 12 right |
| Main pane | `layout-main-min` | flexible | min 480 | The message list is capped at `layout-reading-max` 860 and centred in wide windows |
| Right panel | `layout-panel` | 360 | 320–520, closable | Threads, members, details, search results |
| Composer | n/a | one text line + its tool row | grows to 40 % of the pane | `space-composer-edge` 16 **D** from the pane's sides and bottom; field padding 12 × 14 **D** |
| Typing line | n/a | 24 | fixed | Between the list and the composer |

**Messages in the list.** Each message is a row with a rounded plate (`radius-md`) inset `space-message-plate` 8 **D** from the pane's edges, with `space-message-x` 14 **D** padding inside it, so content starts 22 px (compact 16) from the edge. Avatar column `size-avatar-message` 38 **D**, `space-avatar-gap` 14 **D** to the text; `space-message-y` 6 **D** above and below each message; `space-message-group` 8 **D** more above a run by a new author. Continuations keep the avatar column empty. Day dividers sit `space-day` 14 **D** above and below. The plate shows on hover, on a mention of you (with the mention bar) and at the keyboard's place.

Behaviour (as built in v1; kept for v2):
- **Who gives up width.** The main pane keeps 480 px whenever it can: the right panel narrows first (to 320), then the sidebar (to 220); if the panel still doesn't fit beside them, it overlays the main pane instead. The saved sizes never change by themselves: widen the window and the panes come back.
- **Splitters.** The edge between the sidebar or the right panel and the main pane is a 1-px `border-subtle` line with an 8-px grab area (resize cursor; `border-strong` on hover, `focus-ring` while focused or dragged). It is a focusable separator: ← → move it 8 px, Home and End take the pane to its narrowest and widest, Enter collapses the sidebar and brings it back at its old width; dragging the sidebar below half its minimum collapses it, and a double click restores the default width. A collapsed sidebar keeps its splitter beside the rail.
- **Show and hide.** ⌘⇧D shows or hides the sidebar (compact windows: over the main pane); ⌘. the right panel (focus goes into it). Esc closes whichever is over the main pane. Panes over the main pane are level 3 (§4.1).
- **Saved.** Sizes, the collapsed sidebar and the open right panel are saved shortly after a change and restored at the next start. A saved width wins over the density's default; changing density never moves a pane the person has sized.

### Overlay and dialog widths

| Surface | Width | Height | Padding |
|---|---|---|---|
| Tooltip | content, max 280 | content | 8 × 4 |
| Menu | 220–320 (lists 280) | up to 320, then it scrolls | 8 |
| Popover | 220–360 | up to 85 % of the window | 12 |
| Toast | 360 | content | 12 × 16 |
| Alert dialog (a question) | `size-dialog-sm` 400 | content | 24 |
| Dialog (a form, a setting) | `size-dialog-md` 480 | up to 85 % | 24 |
| Wide dialog (pickers, invites, the quick switcher) | `size-dialog-lg` 640 | up to 85 % | 24 |
| Sheet | `size-sheet` 400, full height | full | 24 |

Menus, popovers and toasts stay 8 px (toasts 16 px) inside the window and flip when there is no room. In compact windows (§5.1) dialogs go full width less 16 px each side, and sheets come from the bottom at full width and 85 % of the height.

### Label columns and forms

| Where | Label | Field | Gap |
|---|---|---|---|
| Settings rows, wide windows | Left column, 200 px (`size-label-column`), top-aligned with the field's first line | Flexible, up to 360 (`size-field-max`) | 16 |
| Settings rows, medium windows | Left column, 160 px (`size-label-column-medium`) | Flexible, up to 360 | 12 |
| Compact windows, and every dialog | Above the field | Full width | 6 |

- A settings page is at most 720 px wide (`layout-content-max`) and centred; form sections are 24 apart, page sections 32.
- A hint or error under a checkbox, radio or switch lines up with its label, not with the control: its indent is `size-check` plus `space-2`.
- Controls in a row share `size-control`, so labels, fields and buttons align on one line.

### 5.1 Adaptive layout (every window size)

Kizuna adapts its **layout** to the window, never by scaling the UI. Every screen is designed for all three width classes and must stay fully usable at the minimum window size.

| Size class | Window width | Layout |
|---|---|---|
| **Compact** | < 700 px (min 360) | One column. The sidebar collapses to the rail (opens as an overlay); the right panel, pickers and secondary panes open as full-height sheets; multi-column grids reflow to one column; dialogs go full width with a 16-px margin; form labels go above their fields |
| **Medium** | 700–899 px | Sidebar beside the main pane; the right panel overlays the main pane instead of pushing it |
| **Wide** | ≥ 900 px | Full layout: rail, sidebar, main pane, pushing right panel; the message list capped at the 860-px reading width and centred |
| **Short** (height) | < 560 px | Tighter vertical rhythm whatever the density: headers at the compact 44 px, the composer at most 30 % of the pane, banners collapse to one line |

Breakpoints are tokens: `layout-breakpoint-medium` 700, `layout-breakpoint-wide` 900, `layout-breakpoint-short` 560; window minimum `layout-window-min-width` 360 × `layout-window-min-height` 480.

Rules:
- **Reflow, don't shrink.** Text never shrinks below its type role to make something fit; content wraps, grids drop columns, and toolbars move overflow actions into a "More" menu.
- **No horizontal scrolling** of UI. Only code blocks, wide tables and images may scroll sideways, inside their own container.
- **Fluid inside, fixed outside.** Rails, headers and controls keep their token sizes; the space between and the content area flex. Minimum targets (24 × 24) hold at every size.
- **Size class and density are separate.** A narrow window never switches density, and density never changes the breakpoints.
- **Text scaling** (90–130 %) and size classes compose: a larger text size reaches the next-smaller class sooner, by design.
- **Same keyboard model in every class:** a collapsed sidebar or sheet is still reachable with F6 and closes with Esc.
- `client/ui-kit` computes the class from the window (`SizeClass`), so views branch on the class, never on raw pixel widths.

## 6. Density

Two densities: **Comfortable**, the default, is Washi's own spacing; **Compact** is Sumi's compact spacing worn by Washi. It is one setting for the whole app (Settings → Appearance), applied at once to every window and saved with the other appearance preferences.

**Only space and size change.** Shapes, radii, colours, type families and weights, shadows, border widths, icon stroke, motion, the 24-px minimum target, breakpoints and layout behaviour are the same in both. Compact keeps Washi's round avatars and tiles; it borrows Sumi's spacing, not its square shapes.

**How it is built.** The theme carries the density, and every **D** token resolves through it. Components never take a "compact" flag of their own (v1's `.compact()` and the list item's own `Density` enum go); a component that comes in sizes takes one `Size`, which is separate from density. The Gallery shows every component at both densities.

Every token that changes:

| Token | Comfortable (default) | Compact |
|---|---|---|
| `size-control` | 38 | 30 |
| `size-control-sm` | 30 | 26 |
| `size-icon-button` | 34 | 28 |
| `size-icon-control` | 18 | 16 |
| `size-row-nav` | 34 | 26 |
| `size-row-menu` | 32 | 26 |
| `size-row-line` | 40 | 32 |
| `size-chip` | 32 | 26 |
| `size-reaction` | 28 | 24 |
| `size-check` | 18 | 16 |
| `size-avatar-message` | 38 | 28 |
| `size-avatar-row` | 24 | 20 |
| `size-rail-tile` | 44 | 34 |
| `layout-rail` | 72 | 56 |
| `layout-sidebar` (default width) | 248 | 236 |
| `layout-header` | 58 | 44 |
| `space-rail-gap` | 10 | 6 |
| `space-sidebar-inset` | 10 | 6 |
| `space-row-x` (padding in nav and menu rows) | 10 | 8 |
| `space-row-icon` (icon to label in rows) | 10 | 8 |
| `space-row-gap` (between nav rows) | 2 | 0 |
| `space-section` (above a sidebar section heading) | 16 | 12 |
| `space-message-plate` (plate from the pane edge) | 8 | 4 |
| `space-message-x` (padding inside the plate) | 14 | 12 |
| `space-message-y` (above and below each message) | 6 | 4 |
| `space-message-group` (more above a new author's run) | 8 | 4 |
| `space-avatar-gap` (avatar to text) | 14 | 10 |
| `space-day` (above and below a day divider) | 14 | 10 |
| `space-composer-edge` | 16 | 12 |
| `space-composer-field` (field padding, vertical × horizontal) | 12 × 14 | 8 × 12 |
| `space-button-x` (button side padding) | 16 | 12 |
| Message text (§3 role) | `body` | `body-compact` |
| Sidebar row text (§3 role) | `label` | `label` (§3 has no compact row role: only message text changes size) |

- **Grouping window:** consecutive messages by one author within 5 minutes form a run, in both densities.
- **The compact message keeps its avatar column** (28 px, beside the text, as in Sumi); it is no longer inline with the name as in v1.
- Gaps between people come out the same as Sumi's: 4 + 4 + 4 = 12 px in compact, against 6 + 8 + 6 = 20 px in comfortable.

## 7. Motion

Washi's motion is soft and settling: things fade and ease into place, then settle, like paper landing on a desk. Motion explains **cause and effect** (where something came from, where it went, that your action worked) and is never decoration. Frequent actions are instant. The one moment of play is borrowed from Matsuri: a small burst when you add a reaction.

Everything here is drawn within what GPUI can do cheaply. Boxes (divs) have no transform, so they change only **opacity, colour, size and offset**. Only SVG scales, rotates and moves, and an SVG `with_timed_transformation` costs no re-render. Every `with_animation` and `with_spring` re-renders its view and every view above it, each frame, so animated things are small leaf views under thin parents.

### 7.1 Principles

1. **Instant where it's frequent.** Hover, press, selection, focus, typing, scrolling, channel and workspace switches, resizing and theme changes have no animation at all. They change within one frame.
2. **Fade first, move little.** Opacity and colour do most of the work. Movement is kept apart from fades and stays short: at most 16 px. The exceptions travel their own size (panes, sheets, the connection banner, gaps closing, the tab underline), plus the reaction burst and an item being dragged (§7.2.4).
3. **Ease in, then settle.** Entrances start quickly and land softly (`ease-enter`). Panels and other things that can be interrupted use springs that barely overshoot. Only the reaction emoji overshoots visibly (`spring-lift`), and only by about 5 % of its size.
4. **Exits are shorter and stay put.** An exit takes about two thirds of its entrance and fades where it is. Panes and sheets go back the way they came. A leaving element takes no clicks and no focus.
5. **Reading never moves.** Rows in the message list never slide. A new message makes its room at once and fades in. Text never re-wraps during an animation: a pane that changes the main pane's width does so in one step (§7.3).
6. **Interruptible.** A spring retargets and keeps its velocity, so a toggle pressed twice reverses smoothly. A timed animation that is interrupted jumps to its end, and the next one starts from there.
7. **Loops only while something is in progress.** Typing dots, skeletons and spinners loop while their process runs and stop when it ends. Nothing loops, pulses or blinks for attention: not unread, not mentions, not errors.
8. **Delight only at moments.** The reaction pop and burst play only when *you* add a reaction. Nothing else celebrates.
9. **Played once.** Transition state is owned by the caller (the kit's rule from K4), so a virtualised row that scrolls out and back doesn't replay its animation, and nothing animates on first appearance unless it is entering.
10. **Respect reduce motion.** Every item has a reduce-motion version (§7.2.5 and the catalogue's last column). Under it, nothing moves, scales or loops.

### 7.2 Tokens

All motion values are tokens on the theme (task K1), so tests can set them to zero. A screen never uses a raw duration, curve or spring.

#### 7.2.1 Durations, by distance and size

Choose the duration by how far something travels and how big it is. The exit is about two thirds of the entrance.

| Token | In | Exit | Distance | Size of the thing | Used for |
|---|---|---|---|---|---|
| `duration-instant` | 0 ms | 0 ms | none | any | Hover, press, selection, focus ring, typing, scrolling, channel and workspace switch, resize, theme change, presence |
| `duration-micro` | 80 ms | 60 ms | ≤ 4 px | ≤ 24 px: dots, checks, digits, tooltips | Count cross-fades, a badge appearing, check marks, tooltips, the pending note |
| `duration-small` | 140 ms | 100 ms | ≤ 8 px | ≤ 64 px tall: chips, menu items, a line of text | Menus, reaction chips, the typing line, a failed state, a pane's content fading in, the quick switcher |
| `duration-medium` | 200 ms | 140 ms | ≤ 16 px | up to about 480 px: a message, a popover, a toast, a dialog | Messages fading in, popovers, the emoji picker, dialogs, toasts, the "N new messages" pill |
| `duration-large` | 260 ms | 180 ms | an edge-to-edge travel or a size change over 200 px | panes, sheets, scrims | Scrims; the time `spring-settle` roughly takes (panes and sheets use the spring, not this duration) |
| `duration-page` | 360 ms | 240 ms | none (fade only) | a whole window's content | Signing in to the shell, onboarding steps. Rare by design |

Special durations:

| Token | Value | Used for |
|---|---|---|
| `duration-settle` | 600 ms | A tint fading back to the surface (colour only, nothing moves): a sent or arrived message, a jumped-to message, a dropped item |
| `duration-burst` | 390 ms | The reaction burst (borrowed from Matsuri as is) |
| `duration-loop` | 1400 ms | One period of the typing wave |
| `duration-pulse` | 1600 ms | One period of the skeleton pulse (there and back) |
| `duration-spin` | 900 ms | One turn of the spinner |
| `duration-reduced` | 100 ms in, 80 ms out | The reduced fade (§7.2.5) |
| `delay-tooltip` | 500 ms | Hover or keyboard focus before a tooltip shows; for 300 ms after one hides, the next shows at once |
| `delay-pending` | 500 ms | A sending message waits this long before "Sending…" shows, so fast sends never flash it |
| `delay-content` | 60 ms | A pane's content starts fading in this long after its surface starts to open |

#### 7.2.2 Easing curves

The kit implements each curve as `Fn(f32) -> f32` (a cubic-bezier solver) for `with_animation`. SVG timed transformations accept only GPUI's fixed `Easing` enum, so each curve names its nearest match.

| Token | Value | Character | Used for | SVG `Easing` |
|---|---|---|---|---|
| `ease-enter` | `cubic-bezier(0.25, 0.8, 0.3, 1)` | Quick start, long soft landing | Everything entering: fades in, rises, the burst | `EaseOutQuint` |
| `ease-exit` | `cubic-bezier(0.4, 0, 1, 1)` | Leaves without lingering | Everything leaving | `Quadratic` |
| `ease-move` | `cubic-bezier(0.45, 0, 0.2, 1)` | Gentle start and end | Something on screen changing state in place: chip colour, a failed tint, a count | `EaseInOut` |
| `ease-settle` | `cubic-bezier(0.42, 0, 0.58, 1)` | Even, unhurried | Tints settling (`duration-settle`), the typing wave, the skeleton pulse | `EaseInOut` |
| `ease-linear` | `linear` | Constant | The spinner, the reduced fade, determinate progress | `Linear` |

#### 7.2.3 Springs

Use a spring for anything that can be interrupted or retargeted: panes, sheets, the switch knob, the tab underline, the gap while reordering. A newly mounted spring starts at its target, so an entering element passes `SpringAnimation::from(start)` (the kit's `Presence` does this). Mass is always 1. The epsilon is 0.25 px for sizes and offsets and 0.005 for opacity, so springs stop asking for frames once the change is invisible.

| Token | Stiffness, damping, mass | Damping ratio ζ | Overshoot | Time to 95 % / 99 % | Used for |
|---|---|---|---|---|---|
| `spring-settle` | 260, 30, 1 | 0.93 | none visible (under 0.1 %) | about 260 / 350 ms | Panes and the sidebar opening, sheets, the toast stack closing a gap, the connection banner, scrolling to the latest message |
| `spring-snug` | 500, 42, 1 | 0.94 | none visible | about 200 / 270 ms | Small controls and closing: the switch knob, the tab and category underline, the reorder gap, determinate progress, panes closing |
| `spring-lift` | 380, 22, 1 | 0.56 | about 12 % of the travel (from 60 %: peaks near 105 %) | about 125 ms to 95 %, settled by about 500 ms | **Delight only:** the reaction emoji you add |

Under reduce motion GPUI snaps every spring to its target; entrances then use the reduced fade.

#### 7.2.4 Movement apart from fades

What moves, how far, and how. Nothing else moves: messages, rows, typing dots, counts, badges and presence only fade or change colour.

| What | Moves | How far | How (GPUI) |
|---|---|---|---|
| Menus, popovers, the emoji picker | Away from their anchor, toward where they open | 4 px | Offset (`top` or `left`) on the overlay |
| Quick switcher | Up | 4 px | Offset |
| Dialog | Up | 8 px | Offset |
| Toast | Up from the window's bottom edge | 12 px | Offset |
| "N new messages" pill | Toward its resting place, from the edge it is attached to | 8 px | Offset |
| Pane over the main pane, sheet, compact sidebar | In from its window edge (compact sheets: from the bottom) | Its full width (or height) | Offset, `spring-settle` |
| Pane beside the main pane, the sidebar | Its surface widens inside its slot; its content stays at full width, clipped | Its width | Size, `spring-settle` |
| Connection banner | Grows down from under the title bar, pushing content | Its height (at most 40 px) | Size |
| Toast stack, when one leaves | The others close the gap | One toast's height | Offset, `spring-settle` |
| Reaction emoji you add | Grows in place from 60 % in a fixed box, so nothing around it moves | At most about 9 px | Drawn size of the emoji, `spring-lift` |
| Reaction burst | A ring of 8 dots expands | Ring radius 15 → 35 px | SVG scale |
| Switch knob | Across its track | The track's travel | Offset, `spring-snug` |
| Tab or category underline | To the new tab | The distance between tabs; its width changes to fit | Offset and width, `spring-snug` |
| Reorder gap | Rows after the gap shift to make room | One row's height | Size of a placeholder, `spring-snug` |
| Check mark | Grows in | 60 % → 100 % | SVG scale |
| Drag preview | Follows the pointer | Wherever it goes | No animation (GPUI's drag preview) |
| Icons | See §8 (task D5) | | SVG transforms only |

#### 7.2.5 Reduce motion

GPUI already honours the OS setting: under it, `with_animation` draws its end state (or a loop's start state), springs snap to their targets, SVG timed transformations draw their `from` pose, and GIFs stop. The kit adds one thing: entrances that would otherwise pop in get the **reduced fade**, opacity only, `duration-reduced` (100 ms in, 80 ms out), `ease-linear`.

GPUI skips `with_animation` entirely under reduce motion, so the kit drives the reduced fade itself: a small leaf requests about six frames with `request_animation_frame`, which is allowed because it only changes opacity and always ends. It is the kit's only hand-written frame loop. Every other kit animation must go through `with_animation`, `with_spring` or an SVG timed transformation.

| Under reduce motion | Becomes |
|---|---|
| Movement or size change of something entering (overlays, panes, sheets, toasts, the pill, messages) | The reduced fade, at the end position and size |
| Movement or size change of something leaving | The reduced fade out, where it is, then removed |
| Movement of something that stays (knob, underline, reorder gap, toast stack, scrolling) | Instant |
| Colour changes and cross-fades (chip colour, counts, failed tint) | Instant |
| A tint that carries meaning (a jumped-to message) | Shown at full strength for 1 s, then removed at once (a timer, not an animation) |
| A tint that only decorates (a sent or arrived message settling) | Not shown |
| `spring-lift` and the burst | None |
| Loops (typing dots, skeleton, spinner) | Static: dots at 70 % opacity, skeleton at full opacity, the spinner's icon still with its text label |

### 7.3 Choreography catalogue

**Cost classes** (the "Cost" column), cheapest first:

| Class | What runs each frame | Allowed for |
|---|---|---|
| **None** | Nothing: the change happens in one render (GPUI may already redraw for a click, focus change or resize) | Anything |
| **GPU** | No render or layout: GPUI moves an SVG sprite in the scene it already has and presents it | Loops and icon motion |
| **Leaf** | A small view (an overlay, the pill, a toast, a burst) plus its thin parents; cached siblings are reused | One-shots; loops only with `with_max_fps(30)` |
| **Row** | The message list's frame, with every other visible row reused from its cache (rows that animate must be cached views, task K7) | One-shots up to `duration-settle` |
| **Region** | One cached region: the sidebar, the message list, a pane, the rail | One-shots up to `duration-page`, never loops, never on frequent actions, one at a time |
| **Window** | A full redraw every frame | Never |

The **GPUI method** column names `with_animation` (timed, eased), `with_spring` (retargetable), `SVG timed` (`with_timed_transformation`) or "none". "Presence" means the kit keeps the leaving element mounted until its exit ends, because GPUI has no exit API.

| # | Moment | Element | What changes | Token | GPUI method | Cost | Reduce motion |
|---|---|---|---|---|---|---|---|
| **Panes, overlays and windows** | | | | | | | |
| 1 | Pane opens beside the main pane (thread, members, details) | Pane surface and content | The main pane narrows at once (one re-wrap). The surface widens from 0 to its width inside its slot, anchored to the outer edge. Its content, laid out at full width and clipped, fades in after `delay-content` | Surface `spring-settle`; content `duration-small`, `ease-enter` | `with_spring` (width), `with_animation` (opacity) | Region (the pane only; the main pane lays out once) | Reduced fade at full width |
| 2 | Pane closes beside the main pane | Pane surface and content | Content fades out, the surface narrows to 0, then the main pane widens at once | Content `duration-small` exit; surface `spring-snug` | `with_spring`, Presence | Region | Reduced fade out, then removed |
| 3 | Pane opens over the main pane (narrow window), or the sidebar in a compact window | Pane, scrim | Slides in its full width from its window edge; the scrim fades in. Closing runs backwards | Pane `spring-settle`; scrim `duration-large`, `ease-enter` | `with_spring` (offset), `with_animation` (scrim opacity), Presence | Region (pane) + Leaf (scrim) | Pane and scrim take the reduced fade together |
| 4 | Sidebar collapses or shows | Sidebar | Like row 1 and 2, from the left, out from behind the rail. Dragging a splitter follows the pointer with no animation | `spring-settle` / `spring-snug` | `with_spring` | Region | Instant, then the reduced fade on the sidebar's content |
| 5 | Sheet opens or closes | Sheet, scrim | Slides in its full width from the window's edge (compact: its full height from the bottom); the scrim fades. Exit fades out with its scrim | In `spring-settle`; exit `duration-large` exit, `ease-exit` | `with_spring`, `with_animation`, Presence | Region (sheet) + Leaf (scrim) | Reduced fade |
| 6 | Dialog opens | Dialog, scrim | Scrim fades in; the dialog fades in and rises 8 px | Dialog `duration-medium`, `ease-enter`; scrim `duration-large` | `with_animation` (opacity, `top`) | Leaf (overlay layer) | Reduced fade |
| 7 | Dialog closes | Dialog, scrim | Both fade out where they are | `duration-medium` exit, `ease-exit` | `with_animation`, Presence | Leaf | Reduced fade out |
| 8 | Quick switcher opens; closes | Switcher | Fades in and rises 4 px. Choosing a result closes it at once (the destination is the feedback); Esc fades it out | In `duration-small`, `ease-enter`; Esc `duration-micro` exit | `with_animation`, Presence | Leaf | Reduced fade in; closing instant |
| 9 | Popover opens; closes (profile card, link preview, the emoji picker) | Popover | Fades in and moves 4 px away from its anchor; exits fade where they are | In `duration-medium`, `ease-enter`; out `duration-medium` exit, `ease-exit` | `with_animation`, Presence | Leaf | Reduced fade |
| 10 | Menu opens; closes (context menu, dropdown, select) | Menu | Fades in and moves 4 px from its anchor side; a submenu fades only. Choosing an item closes it at once; Esc or clicking away fades it out | In `duration-small`, `ease-enter`; out `duration-small` exit | `with_animation`, Presence | Leaf | Reduced fade in; closing instant |
| 11 | Tooltip shows; hides | Tooltip | After `delay-tooltip`, fades in with no movement. Moving to a neighbour within 300 ms swaps it at once | `duration-micro` in and exit | `with_animation`, Presence | Leaf | Instant |
| 12 | Toast arrives | Toast | Rises 12 px from the bottom edge and fades in | `duration-medium`, `ease-enter` | `with_animation` (opacity, `bottom`) | Leaf (toast layer) | Reduced fade |
| 13 | Toast leaves (timed out or dismissed) | Toast, the stack | Fades out where it is; the toasts behind it close the gap | `duration-medium` exit, `ease-exit`; gap `spring-settle` | `with_animation`, Presence; `with_spring` (offsets) | Leaf | Reduced fade out; gap closes at once |
| 14 | Connection banner appears; goes | Banner, content below | Grows down from under the title bar, pushing content (never overlapping it); its text fades in after. Going: text fades, then it shrinks | `spring-settle`; text `duration-small` | `with_spring` (height), `with_animation` | Region (the list's viewport gets shorter; text doesn't re-wrap) | At full height with the reduced fade; going is instant |
| 15 | Files dragged over the window | Drop zone overlay | Fades in; its border is at full strength at once. Fades out on leave or drop | `duration-small` in and exit | `with_animation`, Presence | Leaf | Instant |
| 16 | Window resize | Everything | Nothing animates. Layout follows at once; a size-class change (a pane moving from beside the main pane to over it) happens at once and the pane stays open; a running pane animation jumps to its end | `duration-instant` | none | None beyond GPUI's own full redraw on resize | Same |
| 17 | Theme change (light, dark, high contrast, from the OS or settings) | Whole window | Swaps at once in one full redraw. A cross-fade would need the window drawn twice per frame, which GPUI can't do cheaply | `duration-instant` | none | None (one full redraw) | Same |
| **Navigation** | | | | | | | |
| 18 | Switch channel (click, keyboard, quick switcher) | Message pane, header, composer, sidebar selection | Everything swaps at once; the selection highlight moves at once. No fade, no slide: this is the most frequent action | `duration-instant` | none | None | Same |
| 19 | Switch workspace | Rail selection, sidebar, main area | Swaps at once, like row 18 | `duration-instant` | none | None | Same |
| 20 | Content replaces a skeleton (a channel or list loading for the first time) | The list's container | Fades in once. Switching back to a loaded channel shows it at once (row 18) | `duration-small`, `ease-enter` | `with_animation` (opacity) | Region, once per load | Instant |
| 21 | Sign-in to the shell; onboarding steps | The window's content | The old screen goes, the new one fades in (never two screens mounted at once) | `duration-page`, `ease-enter` | `with_animation` | Region, rare | Reduced fade |
| 22 | Jump to a message (a reply, a search result, a pin, the first unread far away) | Target row | The list jumps there; the row shows the `bg-highlight` tint, which settles back to its surface | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row | Tint for 1 s, then removed at once |
| 23 | Scroll to the latest (the pill, End) | Message list | Within two screens: the scroll offset glides to the bottom. Farther: it jumps | `spring-settle` | `with_spring` on the scroll offset | Region | Jumps |
| **Messages** | | | | | | | |
| 24 | You send: the draft clears | Composer | The text clears at once. The send icon's nudge belongs to §8 (D5) | `duration-instant` | none | None | Same |
| 25 | You send: the message appears (pending) | Your new row | Room is made at once (the list follows its tail); the row fades in with the fresh tint (`accent-subtle`, §2) and keeps it while pending. Queued while offline: the same, with the queued note | `duration-medium`, `ease-enter` | `with_animation` (opacity) | Row | Reduced fade; no tint |
| 26 | Still pending after `delay-pending` | "Sending…" note | Fades in under the message | `duration-micro` | `with_animation` | Row | Instant |
| 27 | Confirmed (the server's ack) | Your row | The note goes at once; the tint settles back to the surface, starting when the fade-in has ended | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row | Instant (no tint was shown) |
| 28 | Sending failed | Your row | The tint turns to the danger tint (`danger-bg`, §2); the danger icon and "Couldn't send. Try again." appear. No shake and no movement | `duration-small`, `ease-move` | `with_animation` (colour, opacity) | Row | Instant |
| 29 | Try again | Your row | Back to row 25's pending state: the danger tint changes to the fresh tint | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 30 | A message arrives while you are at the bottom | New row | Like rows 25 and 27: room made at once, fades in with the fresh tint, the tint settles. If another arrived within the last second, the new one fades in with no tint, so a busy channel stays calm | `duration-medium` + `duration-settle` | `with_animation` | Row | Reduced fade; no tint |
| 31 | A message arrives while you are scrolled up | Message list | Nothing moves: the list keeps its anchor. Row 32 counts it | `duration-instant` | none | None | Same |
| 32 | "N new messages" pill appears | Pill | Fades in and moves 8 px toward its resting place | `duration-medium`, `ease-enter` | `with_animation` (opacity, offset), Presence | Leaf (the pill is its own view over the list) | Reduced fade |
| 33 | The pill's count changes | Number | The old number fades out as the new one fades in, in the same place | `duration-micro`, `ease-move` | `with_animation` | Leaf | Instant |
| 34 | The pill goes (read, or scrolled to the bottom) | Pill | Fades out where it is | `duration-medium` exit, `ease-exit` | Presence | Leaf | Reduced fade out |
| 35 | A message is deleted | Row | Fades out, then the gap closes at once | `duration-small` exit, `ease-exit` | `with_animation`, Presence (owned by the list, K7) | Row | Removed at once |
| 36 | A message is edited | Row | The text and "(edited)" change at once | `duration-instant` | none | Row, once | Same |
| 37 | Someone starts or stops typing | Typing line (its space is reserved, so the list never moves) | Fades in; fades out when they stop, or just before their message fades in | `duration-small` in and exit | `with_animation`, Presence | Leaf | Instant |
| 38 | Typing dots | Three dots | An opacity wave, 35 % → 100 % → 35 %, each dot 180 ms behind the one before; the phase is shared app-wide | `duration-loop`, `ease-settle` | `with_animation` with `repeat_synced` and `with_max_fps(30)` in a leaf view. Moves to an SVG timed transformation (GPU) when GPUI gains a phase offset (§7.5) | Leaf, 30 renders a second while visible | Static at 70 % |
| **Feedback** | | | | | | | |
| 39 | Hover (rows, buttons, chips, cards, attachments) | Background, border, text colour | Changes at once; no lift, no movement | `duration-instant` | none (GPUI hover style) | None (GPUI re-renders the region once on enter and leave) | Same |
| 40 | Press | Fill and shadow | The fill deepens and the shadow flattens at once; back at once on release. No movement | `duration-instant` | none | None (a mouse-down already redraws the window) | Same |
| 41 | Focus ring | Ring | Appears and moves at once; never animates | `duration-instant` | none | None (a focus change already redraws the window) | Same |
| 42 | Switch toggled | Knob, track | The knob slides across; the track's colour changes. Only when the value changes, never on first appearance | Knob `spring-snug`; colour `duration-small`, `ease-move` | `with_spring` (offset), `with_animation` (colour) | Region (a settings page; not a hot path) | Instant |
| 43 | Checkbox or radio toggled | Check mark or dot (SVG) | Grows from 60 % and fades in; unchecking fades it out. Only on a value change | `duration-micro`, `ease-enter` | `with_animation` driving the SVG's `with_transformation` | Leaf | Instant |
| 44 | Tab, segmented control or emoji-picker category changes | Underline | Moves to the new tab and fits its width | `spring-snug` | `with_spring` (offset, width) | Region (the tab bar) | Instant |
| 45 | Sidebar category collapses or expands | Rows, chevron | Rows appear or go at once (fixed-height list). The chevron's turn is in §8 (D5) | `duration-instant` | none | None | Same |
| 46 | Determinate progress (an upload) | Fill | Follows each new value smoothly and retargets on the next | `spring-snug` | `with_spring` (width) | Leaf | Jumps |
| **Unread and presence** | | | | | | | |
| 47 | Unread dot appears or goes (sidebar row, rail) | Dot | At once: it is a state, not an event | `duration-instant` | none | None | Same |
| 48 | Mention badge appears or goes | Badge | Fades in; goes at once when read | `duration-micro` | `with_animation` | Region (sidebar or rail), once | Instant |
| 49 | A badge counts up or down | Number | Cross-fades in place; a width change (9 → 10) happens at once. If the count changed less than 500 ms ago, the change is instant, so a busy channel doesn't flicker | `duration-micro`, `ease-move` | `with_animation` | Region, once | Instant |
| 50 | Someone's presence changes | Presence mark (shape and colour) | Swaps at once. No ripple, no pulse | `duration-instant` | none | None | Same |
| **Reactions** | | | | | | | |
| 51 | You add a reaction: the chip | Chip | If new, it fades in (chips after it shift at once); its colour turns to "yours" | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 52 | You add a reaction: the emoji | Emoji in a fixed box | Grows from 60 % with one small overshoot; nothing around it moves. Emoji are images or colour glyphs, which take no transform, so its drawn size changes | `spring-lift` | `with_spring` with `.from(0.6)` | Row | Instant, no growth |
| 53 | You add a reaction: the count | Number | Cross-fades | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 54 | You add a reaction: **the burst** (Matsuri's) | 8 dots in `accent-solid`, evenly on a ring, as one monochrome SVG centred on the emoji, drawn above the chip and outside its bounds, with no hit area | The ring scales from 50 % to 115 % (radius 15 → 35 px) as its alpha goes from 1 to 0. Plays once, only for your own add, never for others' reactions or on replay | `duration-burst`, `ease-enter` | `with_animation` in a leaf `Burst` view, setting the SVG's `with_transformation` (scale, alpha) each frame, `with_max_fps(60)`. GPU only once GPUI has one-shot timed transformations (§7.5) | Leaf, about 24 frames | None |
| 55 | Someone else reacts | Chip, count | A new chip fades in; an existing count cross-fades. No pop and no burst | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 56 | You remove your reaction | Chip, count | The colour turns back and the count cross-fades. At 0 the chip fades out, then the chips after it close the gap at once | `duration-small` (exit for the fade-out) | `with_animation`, Presence | Row | Instant |
| **Emoji picker** | | | | | | | |
| 57 | Picker opens and closes | Picker | As a popover (row 9). Picking an emoji closes it at once; the reaction (rows 51–54) is the feedback | Row 9's | Row 9's | Leaf | Row 9's |
| 58 | Hovering or moving through the grid | Cell, preview | The cell's background and the preview area change at once | `duration-instant` | none | None | Same |
| 59 | Searching, changing category | Grid | Results change at once; a category jump scrolls the grid at once; the category underline is row 44 | `duration-instant` | none | None | Same |
| 60 | Skin tone selector | Small popover | As a popover (row 9) at `duration-small` | `duration-small` | `with_animation`, Presence | Leaf | Reduced fade |
| 61 | Animated emoji in the picker and in messages | | Designed in the emoji section (task D6, spike R1), not here | | | | |
| **Loading** | | | | | | | |
| 62 | Skeleton | Skeleton bars, each a monochrome SVG rectangle sized by layout | A soft, synced pulse: alpha 100 % → 55 % → 100 %, all bars in phase app-wide. A pulse, not a sweep: a travelling highlight would need layout changes on divs every frame, or an SVG moving far from its start bounds, which GPUI clips | `duration-pulse`, `ease-settle` | SVG timed (alpha, `alternate()`, `EaseInOut`, `with_max_fps(30)`) | GPU | Static at full opacity |
| 63 | Spinner | Spinner icon (SVG) | Turns clockwise | `duration-spin`, `ease-linear` | SVG timed (`TimedTransformation::rotation`, `with_max_fps(60)`) | GPU | Static, with its text label |
| **Drag and drop** | | | | | | | |
| 64 | Pick up (reorder channels, categories, workspaces, pins) | Item, drag preview | The item in place dims to a placeholder at once; the preview, at the raised elevation, follows the pointer directly | `duration-instant` | none (GPUI drag preview) | None beyond GPUI's own redraw on each move while dragging | Same |
| 65 | Others make room | Placeholder gap | The gap moves to where the item would land; the rows after it shift | `spring-snug` | `with_spring` (placeholder height) | Region (the list; the window already redraws while dragging) | Instant |
| 66 | Drop | Item | The preview goes; the item is in its new place at once, and a tint settles on it | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row or Region, once | No tint |
| 67 | Cancel (Esc, or dropped outside) | Gap, item | The gap closes back to the item's old place; the preview goes at once | `spring-snug` | `with_spring` | Region | Instant |
| **Later tasks** | | | | | | | |
| 68 | Icon micro-animations (bell, send, add reaction, chevron and others) | Icons | Designed in §8 (task D5): SVG transforms only, durations and curves from §7.2, one-shot at a moment or a loop only while in progress | §7.2 tokens | SVG (see §7.5 for one-shots) | GPU or Leaf | Defined per icon in §8; static or a short tint |

### 7.4 Rules and frame budget

- **Nothing loops for attention.** Loops are only the typing dots, the skeleton and the spinner, and only while their process runs. Unread, mentions, errors, calls and presence never pulse, blink or ripple.
- **Delight only at moments.** `spring-lift` and the burst are the only overshoot and the only celebration, and they play only when you add a reaction. A new delight moment needs the owner's approval and a row in §7.3.
- **No animation on frequent actions:** hover, press, selection, focus, typing, scrolling, switching channels or workspaces, resizing.
- **Text never re-wraps during an animation.** Width changes that reflow the message list happen in one step.
- **Loops in a view** (`with_animation` with `repeat` or `repeat_synced`) are leaf views with `with_max_fps(30)` or `with_steps`. A loop in a region view is a bug, caught by K4's render-count test.
- **Off screen, nothing runs.** An animation in a row that leaves the visible list, in a hidden pane, or in a window that is minimised or hidden stops asking for frames. When it comes back it shows its end state (or the loop's current phase).
- **Tests zero the tokens.** With motion tokens at zero every animation draws its end state at once, so screen tests and `just shots` are deterministic.

**Frame budget per animation**, measured in a release build with GPUI's `profiler` feature on the reference Mac (the baselines in `docs/CLIENT-WORK.md`):

| Cost class | CPU per animated frame (render, layout and paint of what it re-renders) | At once |
|---|---|---|
| GPU | 0 ms of render; presents limited by `with_max_fps` (30 for pulses, 60 for spins) | Any number |
| Leaf | ≤ 1 ms | Up to 8; a ninth starts at its end state |
| Row | ≤ 2 ms | Up to 4 rows in the visible list; more start at their end state |
| Region | ≤ 3 ms | One; a second starts at its end state |
| Whole frame, everything together | ≤ 8 ms, so 120 Hz displays keep up | |

### 7.5 Hooks for later tasks, and what GPUI lacks

**Later tasks.**
- **Icon micro-animations (D5, §8).** §8 lists which icons move, how and when, using only SVG transforms and the tokens above. Row 68 is its place in this catalogue. D5 must allow for the first gap below: one-shot icon motion runs as `with_animation` in a leaf until GPUI has one-shot timed transformations.
- **Animated emoji (D6, spike R1).** The emoji section decides whether emoji animate, which ones, when (only visible, hovered, or at a moment) and the cost with 50 on screen. It must follow §7.4 (no loops for attention; budget per class) and §7.2.5 (static under reduce motion). This section's reaction pop (row 52) works on static emoji and doesn't depend on R1.

**What GPUI 0.3.16 lacks, and what we do instead.** These are not blockers; each has a fallback above.

| Gap | Effect here | Fallback now | What would fix it |
|---|---|---|---|
| SVG timed transformations only repeat, phase-locked to an app-wide clock the kit can't read | One-shot SVG motion (the burst, check marks, D5's icon moments) can't start at zero, so it can't run as GPU-only | `with_animation` in a leaf view, setting `with_transformation` each frame | A one-shot `TimedTransformation` that starts at first paint |
| No phase offset for timed transformations | The typing dots' stagger can't be done as SVG | `with_animation` with `repeat_synced`, `with_max_fps(30)`, in a leaf | A phase offset on `TimedTransformation` |
| Timed transformations take only the fixed `Easing` enum | Washi's curves are approximated on SVG (§7.2.2) | Nearest enum member | A custom easing function |
| Reduce motion skips `with_animation` entirely | No built-in way to keep a short fade under reduce motion | The kit's reduced fade (§7.2.5), a hand-written six-frame loop | A per-animation reduce-motion policy, such as "fade allowed" |
| No exit animations | Leaving elements vanish | The kit's `Presence` keeps them mounted until the exit ends | n/a (kit-owned by design) |
| No transform on boxes | Boxes can't scale or rotate (no dialog zoom, no chip pop) | Opacity, colour, size and offset only; the emoji's drawn size in a fixed box | n/a (designed around it) |
| No snapshot of a window or layer to cross-fade | Theme and screen changes can't cross-fade cheaply | Instant (rows 17–19) or fade-in only (row 21) | n/a (instant is the choice) |
| Timed SVGs are clipped by the bounds of their starting pose | A shimmer sweep can't travel across a skeleton | The synced pulse (row 62) | n/a |

## 8. Iconography

Washi draws its icons with **Tabler Icons**, outline: round caps and joins on a 24-px grid, friendly without being cartoonish. Icons are one-colour SVGs, so they take any colour token, and they are the only things in the app that scale, rotate or move by transform (§7). A few of them move at a moment that matters (§8.6); the rest never move.

### 8.1 The set

| | |
|---|---|
| **Set** | Tabler Icons **3.56.0** (released 2026-12-07), MIT licence, © 2020–2026 Paweł Kuna. Pinned: a newer release is taken only in its own commit, after its changed glyphs are checked in the Gallery |
| **Source** | The npm package `@tabler/icons` 3.56.0 (`icons/outline/*.svg`, `icons/filled/*.svg`), the same files as the tag `v3.56.0` of github.com/tabler/tabler-icons. D0's copies in `docs/design/identity/src/icons/tabler/` come from this version |
| **Style** | **Outline** everywhere. **Filled** only for the "on" state of a toggle the user sets on a thing: `pin-filled` (pinned) and `bookmark-filled` (saved). Status, navigation and actions are never filled |
| **Drawing** | Tabler's grid: 24 × 24 viewBox, a 2-unit margin (the drawing lives in the middle 20 × 20), `stroke="currentColor"`, round caps and joins. We change only the stroke width (§8.2) |
| **Not in the set** | Things the kit draws itself, never icons: presence marks (§2), the unread dot, badges, the checkbox box and radio dot, the switch, typing dots, skeleton bars, the reaction burst ring (§7.3 row 54) and the Kizuna mark on the launch screen. Emoji are §7.3 rows 51–61 and the emoji section, not icons |

**Mixing sets is not allowed.** If a screen needs a glyph that Tabler lacks, ask first; the answer is either a different Tabler glyph or a new one drawn on Tabler's grid and stroke, added to §8.4 with a note.

### 8.2 Sizes and stroke

GPUI draws an SVG by rasterising it once per path and size, at twice the icon's size (`SMOOTH_SVG_SCALE_FACTOR`, so exactly the device resolution on a Retina display), and caching the result in the sprite atlas. The stroke width is in viewBox units, so it scales with the icon: **on-screen stroke = file stroke × size ÷ 24**. Tabler's own stroke of 2 would draw 1.33 px at 16 px and 1.67 px at 20 px, heavier than Washi's text.

The kit therefore serves each icon at one of three **stroke bands**, chosen from the size token, never by a view:

| Size token | px | Stroke band | File stroke (24 grid) | On screen | Use (§4) |
|---|---|---|---|---|---|
| `size-icon-xs` | 12 | `icon-stroke-small` | 2 | 1.00 px | Section chevrons, the × in a chip |
| `size-icon-sm` | 14 | `icon-stroke-small` | 2 | 1.17 px | Inline with Small text: reply quote, sent check, toned text |
| `size-icon-md` | 16 | `icon-stroke` | **1.75** | 1.17 px | Rows, menus, buttons with a label, inputs |
| `size-icon-control` | 18 (16 compact) | `icon-stroke` | **1.75** | 1.31 px (1.17) | Icon buttons, header actions, composer tools |
| `size-icon-lg` | 20 | `icon-stroke` | 1.75 | 1.46 px | Rail tiles, file tiles, toolbar emphasis |
| `size-icon-xl` | 24 | `icon-stroke-large` | 1.5 | 1.50 px | A spinner on its own |
| `size-icon-empty` | 32 | `icon-stroke-large` | 1.5 | 2.00 px | Empty and error states |

- **16 and 18 px use 1.75, not 1.5.** 1.75 is the stroke the owner approved on the Washi page. 1.5 would draw a 1.0-px line at 16 px, which looks faint beside body text on warm paper and brings back v1's thinner Lucide look.
- **12 and 14 px use Tabler's 2**, so the smallest icons never draw under 1 px.
- **24 and 32 px use 1.5**, so large icons don't turn heavy.
- The line grows slowly with size (1.0 → 2.0 px), so an icon always reads as the same weight as the text beside it.
- Filled icons have no stroke; the bands don't touch them.
- Density changes only `size-icon-control` (18 → 16); the stroke band stays the same.

### 8.3 Colour and optical alignment

**Colour is always a token.** An icon is a one-colour alpha mask painted in its element's text colour, so it has exactly one colour and no duotone. A view never gives an icon a raw colour.

| Where | Token |
|---|---|
| Beside text (rows, menus, buttons with a label) | The same token as its text: `text-secondary` in a sidebar row, `text-primary` when the row is selected or unread, `text-muted` beside muted text |
| Icon buttons at rest (header, composer, hover toolbar) | `text-muted`; `text-primary` on hover (instant, §7.3 row 39) |
| A toggle that is on (pinned, saved, the open pane's button) | `accent-text`, with the filled glyph where §8.1 allows it |
| On `accent-solid` (the send button, a selected rail tile) | `text-on-accent` |
| On `danger-solid` | `text-on-danger` |
| Status (banners, toasts, toned text, field errors) | `success-text`, `warning-text`, `danger-text`, `info-text` (never `-solid`, §2) |
| Empty and error states | `text-muted` |
| Disabled | `text-disabled`, with a tooltip saying why |

The accent never colours an icon for decoration, and a status colour never colours an icon that isn't about status (§2.3).

**Optical alignment.**
- **The icon box is the size token, and the drawing is 20/24 of it.** A 16-px icon therefore sits well with 14-px Body text, and an 18-px icon with a Title 3 header.
- **Centre on the line box, not the baseline.** Beside one line of text, the icon is centred on that line's height (a 16-px icon in a 20-px Body line has 2 px above and below). Beside two lines (a two-line row), it centres on the first line.
- **Whole pixels.** Icon sizes and control heights are even (§4), so icons centre on whole pixels and GPUI's bounds snapping never shifts them by half a pixel.
- **Icon buttons centre their icon:** 18 in 34 leaves 8 px a side; compact 16 in 28 leaves 6.
- **Gaps** come from §4: `space-row-icon` (10, compact 8) from icon to label in rows, `space-1` to a small label, `space-1-5` inside chips.
- **Swapped glyphs share one box** (bell and bell-off, copy and check, pin and pin-filled, refresh and the spinner), so a swap never moves anything around it.
- **No per-icon nudges** by default. If the Gallery shows a glyph off-centre in its button, it gets a static `with_transformation(translate)` of at most 1 px, recorded in its row of §8.4. None is needed at the time of writing.
- **Direction.** v2 is left to right only. If right-to-left is ever added, `reply`, `send`, `chevron-left`, `chevron-right`, `logout` and `external-link` mirror; nothing else does.

**Accessibility.** Icons are decoration: the control they sit in carries the accessible name, and an icon is never the only carrier of meaning (§1.9). Every icon-only button has a tooltip with its name and shortcut. An icon's motion is never announced; when a moment carries meaning (copied, searching), its words go to the live region.

### 8.4 The icon list

One row per icon. **Our name** is the kit's name (kebab-case here, `Icon::PascalCase` in Rust, so `add-reaction` is `Icon::AddReaction`). **Tabler** is the 3.56.0 glyph. **v1** is the Lucide icon it replaces (all 55 of v1's are covered; "new" means v1 had none). Every name was checked against the 3.56.0 package: **Tabler has every glyph v2 needs**, so nothing has to be drawn.

**86 icons in all:** 85 bundled outline glyphs plus `star`, which stays listed but unbundled, and two filled variants (`pin-filled`, `bookmark-filled`), so the kit bundles 87 SVG files. A row marked ◆ has a micro-animation (§8.5).

**Shell and navigation**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `hash` | `hash` | `hash` | Channels in the sidebar, header, quick switcher, search results, inbox, create-channel modal, confirmations; admin channel pickers (moderation, retention) |
| `lock` | `lock` | `lock` | Private channels; the permission-denied state; legal holds; security; channel access |
| `dm` | `message-circle` | `message-square` | The DM tile on the rail, the DM list, the new-DM picker; forum posts; "posted" in agent activity; integration posts |
| `threads` | `messages` | `messages-square` | The Threads shortcut, a thread summary ("12 replies"), the thread panel, the threads inbox, the quick switcher; "created a thread" in agent activity |
| `inbox` ◆ | `inbox` | `inbox` | The Inbox shortcut in the sidebar; inbox, audit log and agent empty states |
| `bookmark`, `bookmark-filled` ◆ | `bookmark`, `bookmark` (filled) | `bookmark` | The Saved shortcut; saving a message (filled = saved) |
| `compass` | `compass` | new | Discover communities: the rail tile and first run |
| `users` | `users` | `users` | The header's members button, the member list, group DMs, join by invite; admin members, roles, invites and agents |
| `user` | `user` | `user` | Your menu and profile; "signed in" in security activity; an agent acting as a person (connect, consent); the emoji picker's People tab |
| `at` | `at` | `at-sign` | The inbox's Mentions filter; the composer's mention button; the username field |
| `search` ◆ | `search` | `search` | The sidebar's search trigger, the search overlay, the quick switcher, filters in the member list, DM list and admin members |
| `settings` | `settings` | `settings` | User settings (⌘,), workspace settings, the admin overview |
| `sidebar` | `layout-sidebar` | new | Show or hide the sidebar (⌘⇧D), and the sidebar button in a compact window (§5.1) |
| `server` | `server` | `monitor` (servers) | Server picker rows and its empty state |
| `chevron` ◆ | `chevron-down` | `chevron-down`, `chevron-right` (as a disclosure) | Collapsible categories in the sidebar (turned −90° when collapsed), the workspace header menu, select and dropdown triggers, the launch screen's details, expandable audit and agent-activity rows |
| `chevron-up` | `chevron-up` | `chevron-up` | The launch screen's "fewer details" |
| `chevron-left` | `chevron-left` | `chevron-left` | Back (settings pages, full profile), with Esc as its shortcut |
| `chevron-right` | `chevron-right` | `chevron-right` | Rows that open a page (settings and workspace-settings navigation). A collapsed disclosure uses `chevron` turned, not this |
| `arrow-down` | `arrow-down` | `arrow-down` | The "N new messages" pill and jump to present |
| `arrow-up` | `arrow-up` | `arrow-up` (unused in v1) | The pill when the first unread is above: jump to first unread |

**Messages and the composer**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `send` ◆ | `send` | `send-horizontal` | The composer's send button (Tabler's plane points up and right, as on the Washi page) |
| `paperclip` | `paperclip` | `paperclip` | Attach a file; the search filter "has a file" |
| `smile` | `mood-smile` | `smile` | The composer's emoji button, the custom status editor, the emoji picker's Smileys tab |
| `add-reaction` | `mood-plus` | `smile-plus` | Add a reaction in the hover toolbar and at the end of the reactions bar; the inbox's Reactions filter; "reacted" in agent activity |
| `reply` | `arrow-back-up` | `reply` | Reply in the hover toolbar, the reply quote, the composer's reply mode, the inbox's Replies filter |
| `pencil` | `pencil` | `pencil` | Edit a message, the composer's edit mode, edit profile and status; rename events in system messages |
| `trash` | `trash` | `trash-2` | Delete a message, the deleted tombstone, remove an integration, delete my account, delete a channel or role |
| `dots` | `dots` | `ellipsis` | "More" in the hover toolbar and every overflow menu (§5.1: overflow actions) |
| `pin`, `pin-filled` ◆ | `pin`, `pin` (filled) | `pin` | The header's pins button, pin or unpin a message, the pinned marker on a message (filled), the pins panel, pinned forum posts; pin events in system messages |
| `copy` ◆ | `copy` | `copy` | Copy an invite link or code, the sign-in code, a message's text, a code block |
| `link` | `link` | new | Copy a link to a message; the invite link; a link card's source |
| `file` | `file-text` | `file` | Attachments in messages and the composer, the Files panel, eDiscovery export files |
| `photo` | `photo` | `image` | Image attachments, the Files panel and search filters for images |
| `download` | `download` | `download` | Download an attachment, export my data, eDiscovery export, "Get the update" |
| `external-link` | `external-link` | `external-link` | Anything that opens the browser: sign in, create an account, join, integrations, a link card, a search result's link |
| `phone` | `phone` | `phone` | The header's call button (later; "coming soon") |
| `clock` | `clock` | `clock` | "Sending…" (pending), retention, waiting approvals, a member timeout, forum post times, the emoji picker's Recent tab |
| `hourglass` | `hourglass` | new (v1 used `clock`) | The composer's slow-mode countdown, the status bar's "slow down", the slow-mode setting in moderation |
| `cloud-off` | `cloud-off` | `cloud-off` | A message or draft queued while offline |
| `wifi-off` | `wifi-off` | `wifi-off` (unused in v1) | The connection banner and the status bar's connection pill when offline |
| `refresh` | `refresh` | `refresh-cw` (unused in v1) | Try again (a failed send, error states, the launch screen's retry), "Reconnect now", the status bar's sync state at rest |
| `loader` ◆ | `loader-2` | new (v1's spinner was a canvas) | The spinner: buttons that are working, the status bar's sync, loading lists (§7.3 row 63) |
| `tag` | `tag` | new | Forum tags |
| `sort` | `arrows-sort` | new | Forum sort; sortable table columns in admin |
| `filter` | `filter` | new | Search filters |

**Status and controls**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `check` ◆ | `check` | `check` | The checkbox mark, the chosen item in menus and selects, the chosen segment, the sent check on your message, save in the composer's edit mode, copied, mark as read, a confirmed sign-in |
| `circle-check` | `circle-check` | `circle-check` | Success banners and toasts, form rules that are met, approved (agents), a connected agent, a resolved moderation item |
| `alert-circle` | `alert-circle` | `circle-alert` | Errors: a failed send, error states, field errors, a stopped agent, the kill switch |
| `alert-triangle` | `alert-triangle` | `triangle-alert` | Warnings: warning banners, a failed sign-in in security activity |
| `info-circle` | `info-circle` | `info` | The header's channel details button (⌘.), info callouts, system messages |
| `help-circle` | `help-circle` | `circle-question-mark` | Keyboard shortcuts and help |
| `x` | `x` | `x` | Close dialogs, panes and toasts; remove a chip; cancel an upload; dismiss; denied (agents) |
| `minus` | `minus` | `minus` | The mixed checkbox, a form rule not met yet, a paused agent |
| `plus` | `plus` | `plus` | Add or join a workspace (rail), create a channel or category, new message, connect an agent |

**Notifications**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `bell` ◆ | `bell` | `bell` | A channel's notification level (the header button and the sidebar row menu), notification settings |
| `bell-off` | `bell-off` | `bell-off` | Muted channels in the sidebar; the mute toggle when muted |
| `moon` | `moon` | `moon` (unused in v1) | Do not disturb (presence picker, DND schedule); the Dark theme option |
| `calendar` | `calendar` | new | The DND schedule; consent and invite expiry |

**Settings, admin and agents**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `sun` | `sun` | `sun` (unused in v1) | The Light theme option |
| `device-desktop` | `device-desktop` | `monitor` | Desktop sessions, "new device" in security activity, the "Follow the system" theme option |
| `device-mobile` | `device-mobile` | new | Phone sessions (the later Flutter client) |
| `world` | `world` | new | Web sessions; public communities (Discover, community settings) |
| `keyboard` | `keyboard` | `keyboard` | Keybindings settings |
| `text-size` | `text-size` | new | Font size in Appearance |
| `accessible` | `accessible` | new | Accessibility settings |
| `eye` | `eye` | `eye` | The read-only composer ("You can read #x but not post"), "who can see" in channel access, "read" in agent activity |
| `eye-off` | `eye-off` | `eye-off` (unused in v1) | Hidden channels in channel access; a community hidden from Discover |
| `logout` | `logout` | `log-out` | Sign out; revoke a session; "session revoked" in security activity |
| `shield` | `shield` | new | Roles and permissions, moderation, privacy, security activity |
| `ban` | `ban` | new | Bans; ban a member |
| `user-x` | `user-x` | new | Kick a member; remove from a channel |
| `user-plus` | `user-plus` | new | Invite people (workspace menu, invite modal); join events in system messages |
| `mail` | `mail` | new | Invites by email; email verification |
| `history` | `history` | new | Audit log |
| `plug` | `plug` | new | Integrations |
| `robot` | `robot` | new | Agents: the admin list, connect, activity, and the agent mark beside an agent's name |
| `power` | `power` | new | The kill switch |
| `activity` | `activity` | new | The agent activity feed; round-trip time in the status bar |
| `star` | `star` | `star` (unused in v1) | No v2 screen uses it. Listed so v1's set is fully accounted for; **not bundled** until a screen needs it |

**Emoji picker category tabs** (the tab order and grouping belong to the emoji section; Recent, Smileys and People reuse `clock`, `smile` and `user`)

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `paw` | `paw` | new | Animals and nature |
| `food` | `tools-kitchen-2` | new | Food and drink |
| `ball` | `ball-football` | new | Activities |
| `car` | `car` | new | Travel and places |
| `bulb` | `bulb` | new | Objects |
| `heart` | `heart` | new | Symbols |
| `flag` | `flag` | new | Flags |

**Inventory check.** Every item of `docs/design/screen-inventory.md` is covered: each screen's icons are in the rows above, and screens with no icon of their own (day dividers, author grouping, code blocks, the presence picker's marks, badges) are drawn by the kit (§8.1). A new screen adds its glyphs here first.

### 8.5 How icons ship

- **Files.** `client/ui-kit/assets/icons/<our-name>.svg`, one per bundled icon (87 files), copied from `@tabler/icons` 3.56.0 with two changes only: the invisible bounding path (`<path stroke="none" d="M0 0h24v24H0z" fill="none"/>`) and the `class` attribute are removed. The stroke stays at Tabler's 2 in the file, so a diff against upstream stays clean. The folder keeps a `README.md` (our name → Tabler name, the version, how to add one) and Tabler's `LICENSE`.
- **Embedded** in the binary with `include_bytes!`, served through the app's `AssetSource`. Views draw `svg().path(path)` with a `&'static str` path from the `icons!` macro, such as `icons/175/bell.svg`. They never use `svg().data(bytes)`: in gpui-pre 0.3.16 `Svg::data` hashes and copies the bytes and formats a path on every render (`elements/svg.rs:56-66`).
- **Stroke bands.** The asset source serves `icons/<band>/<name>.svg` by rewriting the root's `stroke-width="2"` to the band's value (§8.2) when GPUI first loads that path. GPUI then caches the raster per path and size, so the rewrite runs once per icon, band and size.
- **The `Icon` enum** (K1 or K2, per the port audit) has one variant per file, `ALL`, `name()` and `path(size)`, which picks the band from the size token. `icon(Icon, token)` takes a size token, not a number.
- **Tests** (plain Rust, no window):
  1. Every file has `viewBox="0 0 24 24"`, a root `stroke="currentColor" stroke-width="2"`, and no `stroke-width` on a child element, so the band rewrite reaches every line. Filled files have `fill="currentColor"` and no stroke.
  2. Every file is an `Icon`, and every `Icon` has a file.
  3. The README's list matches `Icon::ALL`.
- **Licence.** Tabler's MIT text ships in the app's notices (About → Open-source licences) as a bundled asset in `xtask/src/licences.rs`'s `BUNDLED` list, replacing the Lucide entry: name "Tabler Icons (icons)", version 3.56.0, MIT, `https://github.com/tabler/tabler-icons`, `client/ui-kit/assets/icons/LICENSE`. `cargo xtask licences` regenerates `apps/kizuna-desktop/licenses.json`, and `just licences` checks it.
- **Adding an icon:** check that Tabler 3.56.0 has it, add a row to §8.4, copy the file with the two changes, add a line to `icons!` (kept sorted), and run the tests.

### 8.6 Micro-animations

Nine icons move, each at one moment that explains something: your message left, something landed in your inbox, a setting took, a thing opened, work is under way. Every movement is a transform of the icon's SVG (scale, rotate, translate, alpha), never of a box. Durations and curves are §7.2's tokens; the few distances and angles that are only for icons are below, as theme tokens beside §7's (task K1).

**How they run in GPUI 0.3.16** (§7.5):
- **One-shots** can't use an SVG timed transformation, which only repeats and is phase-locked to the app clock. They run in a small leaf view, the kit's **`IconMoment`** (K10): `with_animation` (or `with_animations` for two phases) sets the SVG's `with_transformation` each frame. Each play uses a new element ID (a play counter), so it starts from zero and plays once.
- **The cost of a one-shot is Leaf**: the moment's view and its thin parents re-render each frame (≤ 1 ms, §7.4), about 5–36 frames at 60 Hz. A moment inside a message row that is already animating rides on that row's re-render (Row).
- **Loops** (only while waiting) are SVG timed transformations: GPU, with no re-render.
- **Pivot.** GPUI rotates and scales about the icon's centre. A pivot elsewhere (the bell's top) is the rotation plus the translation (p − c) − R(θ)(p − c), where c is the centre and p the pivot; `IconMoment` computes it each frame.
- **Scale never goes above 1.** The raster is made at twice the icon's size, which is the device resolution on Retina, so a scale-up would blur. Moments grow from below 1 to 1.
- **Clipping.** Movement stays within the icon's button or row (at most 4 px), so no parent clips it.

**Icon motion values** (tokens; tests zero the durations as §7.4 says):

| Token | Value | Used by |
|---|---|---|
| `icon-nudge` | 4 px | Send: travel along the plane's heading |
| `icon-dip` | 2 px | Inbox: the drop |
| `icon-swing` | 14° | Bell: the first swing's amplitude |
| `duration-swing` | 600 ms | Bell: the whole swing |
| `icon-turn` | −90° | Chevron: its collapsed angle |
| `icon-grow-from` | 0.6 | Check: its starting scale (as §7.3 row 43) |
| `icon-press-from` | 0.8 | Pin and bookmark: their starting scale |
| `icon-press-turn` | −15° | Pin: its starting angle |
| `icon-sway` | ±10° | Search: the sway while searching |
| `delay-copied` | 1500 ms | Copy: how long the check stays |
| `icon-quiet` | 10 s | Inbox: at most one dip per this period |

**The catalogue** (§7.3 row 68 points here):

| Icon | Trigger | What moves | Duration and easing | GPUI method | Cost | Reduce motion |
|---|---|---|---|---|---|---|
| `send` | You send and the composer accepts it (Enter or the button; not when the send is refused or empty) | Translate `icon-nudge` along the plane's heading (+2.8, −2.8 px), alpha 1 → 0.85, then back to rest | Out `duration-small`, `ease-enter`; back `duration-medium`, `ease-move` (340 ms) | `with_animations` (two phases) → `with_transformation`, in `IconMoment` | Leaf, ~20 frames | Still: the message appearing (§7.3 row 25) is the feedback |
| `inbox` | A new mention of you, or a reply to you, reaches the Inbox while the window is focused and the shortcut is visible. Not for muted channels unless you were mentioned, not while do not disturb holds alerts, and at most once per `icon-quiet` | Translate down `icon-dip`, then back: something landed in the tray | Down `duration-micro`, `ease-enter`; back `duration-small`, `ease-move` (220 ms) | `with_animations` → `with_transformation`, `IconMoment` | Leaf, ~13 frames | Still: the count changing (§7.3 row 49) is the signal |
| `bell` | You turn a channel's notifications back on (unmute, or from "Nothing" to a level that alerts). Muting swaps to `bell-off` at once, with no motion: going quiet is quiet | Rotate about the bell's top (pivot at 12, 3 on the 24 grid): θ(t) = `icon-swing` · (1 − t)² · sin(5πt), a swing that dies away (peaks about +11°, −7°, +3.5°, −1°) | `duration-swing`, `ease-linear` (the curve is in θ) | `with_animation` → `with_transformation` (rotation plus pivot translation), `IconMoment` | Leaf, ~36 frames | Still: the glyph swaps at once |
| `check` (confirm) | The server acknowledges your message (the sent check appears, §7.3 row 27); a checkbox or radio is ticked (§7.3 row 43); "Saved" after a setting is stored | Scale `icon-grow-from` → 1 and alpha 0 → 1. Going away (unticking) fades out with no scale | `duration-micro`, `ease-enter` | `with_animation` → `with_transformation`; in a message row it rides on row 27's animation, with no view of its own | Leaf (controls), Row (the sent check) | Appears at once |
| `copy` → `check` | A copy succeeds (the clipboard write returned) | `copy` swaps to `check` in `success-text`, which grows in as the confirm check does. After `delay-copied` it swaps back to `copy` at once. "Copied" goes to the live region and the tooltip | Grow `duration-micro`, `ease-enter`; the hold is a timer | `with_animation` → `with_transformation`, `IconMoment`; timer for the swap back | Leaf, ~5 frames | Swaps at once, holds, swaps back |
| `chevron` | You collapse or expand a disclosure (a sidebar category, the launch details, an expandable row) | Rotate 0 ↔ `icon-turn` about its centre. At rest the angle is a static `with_transformation`, which costs nothing. A second toggle mid-turn jumps to the end and turns back from there (§7.1) | `duration-small`, `ease-move` | `with_animation` → `with_transformation`, `IconMoment`; static `with_transformation` at rest | Leaf, ~9 frames | At the new angle at once (GPUI draws the end pose) |
| `pin` / `bookmark` | You pin or save a message; the marker appears on the row and the toggle turns on. Unpinning or unsaving swaps back at once | The filled glyph replaces the outline and scales `icon-press-from` → 1, pressed in like a pin into paper; the pin also turns from `icon-press-turn` to 0 | `duration-small`, `ease-enter` | `with_animation` → `with_transformation`; the row re-renders for the marker anyway | Row (the marker), Leaf (a toggle button) | Filled at once |
| `search` | A search or member search has been waiting on the server for longer than `delay-pending`. It stops when results arrive. It takes the spinner's place in the search field and is the only spinner there | Rotate ±`icon-sway` about its centre, back and forth, while waiting (a loop only while in progress, §7.1) | `duration-loop` per sway there and back, `alternate()`, `Easing::EaseInOut` (`ease-settle`) | SVG timed (`TimedTransformation` from −10° to +10°, `alternate()`, `with_max_fps(30)`) | GPU | Still magnifier; "Searching…" in the field's live region |
| `loader` | Waiting is real: a button's action, the status bar's sync, or a list loading, each only after `delay-pending`. `refresh` never turns: when a retry is pending it swaps to `loader` in the same box, because a timed rotation starts at the app clock's phase, and a visible glyph would jump to a random angle | Turns clockwise (§7.3 row 63) | `duration-spin`, `ease-linear` (`Easing::Linear`) | SVG timed (`TimedTransformation::rotation`, `with_max_fps(60)`) | GPU | Still, with its text label |

**Not icon moments.**
- The reaction you add is §7.3 rows 51–54 (the emoji's pop and the burst), not an icon.
- `add-reaction` doesn't move. The Washi page's lift on hover is dropped, because hover is instant (§7.1).
- Hover, press and focus on any icon change only its colour, at once.

### 8.7 Rules

**An icon animates only when:**
- the moment is in §8.6;
- the user caused it (send, copy, toggle, unmute, pin), or it is news for you (the inbox), or the app is waiting for something real (search, loader);
- the icon is visible, in a focused window. Off screen, in a hidden pane or a minimised window, nothing plays and nothing catches up later (§7.4).

**An icon never animates:**
- on hover, press, focus, selection, or channel and workspace switches (§7.1);
- on first appearance, when a virtualised row scrolls back, or when a screen is restored. The caller owns whether a moment has played (§7.1, K4);
- for attention. No icon loops, pulses, blinks or swings to draw the eye, not for unread, mentions, errors or calls. The only loops are `search` and `loader`, and only while waiting;
- for other people's actions, except the inbox dip, which is about you;
- as a celebration. The only celebration is the reaction burst (§7.4). A new icon moment needs the owner's approval and a row in §8.6.

**Cost limits** (§7.4):
- **One-shots are Leaf:** an `IconMoment` re-renders only itself and its thin parents, ≤ 1 ms per frame, never longer than `duration-swing`.
  - At most 8 Leaf animations run at once, counting §7.3's. A moment that would be the ninth draws its end pose.
  - Moments in message rows count against the Row limit (4) instead.
- **Loops are GPU only:** SVG timed transformations with `with_max_fps` (30 for the sway, 60 for the spin). A loop in a region view, or a hand-written frame loop for an icon, is a bug, and K4's render-count test catches it.
- **A moment never re-renders a region.** An icon that moves inside the sidebar, header or composer is its own `IconMoment` view, so the region stays cached.
- **One moment per icon at a time.** A trigger while a moment is playing is ignored. The chevron is the exception: it carries state, so it jumps to its end and turns from there.
- **Reduce motion:** GPUI draws a one-shot's end pose and a loop's `from` pose, so nothing moves without any extra code. The only kit work is the copy check's timer, which runs either way. No icon gets the reduced fade.

## 9. Component anatomy (key pieces)

| Component | Spec |
|---|---|
| **Button** | Height 32 (compact 28), padding 12 × 6, `radius.md`, Body strong 14. Variants: *primary* (`accent.solid`, `text.on-accent`, `shadow-button`; pressed = `shadow-pressed`), *secondary* (`bg.hover` fill, `text.primary`), *ghost* (transparent, hover `bg.hover`), *danger* (`danger.solid` fill, `text.on-danger`, only for irreversible actions; `danger` itself is too light for white text in dark themes). Pressed sinks 1 px. Disabled and loading as in §10: a loading button shows a 16-px spinner over its label (the width stays) and keeps focus. A *toggle* button (a pane's "Channel details") is `aria-pressed` and sits on `bg-selected` while on. Ghost is for buttons with an icon in headers and toolbars; a text-only action in content is secondary (or a link) |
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
| **Avatar** | Sizes 20 · 24 · 32 · 36 · 40 · 64 · 96, `radius.full`; fallback = initials (one below 28 px, else first and last word; SemiBold, 40 % of the size) in `text-on-avatar` on `avatar-1`–`avatar-8`, picked from the user ID (≥ 5:1; ≥ 8.5:1 in high contrast). Screen readers hear "name, presence" unless the name is already beside it |
| **Presence** | Badge on the avatar's bottom-right with a ring in the surface colour: 8 px (avatars ≤ 24), 10 px (≤ 40), 14 px (64), 18 px (96); ring 2 px (3 px on 64 and 96). Shape + colour: **online** filled circle · **idle** crescent · **do not disturb** circle with a bar · **offline** hollow ring |
| **Count badge** | Micro 11, min-width 18, height 18, `radius.full`; "99+" above 99 (screen readers hear the exact count). One component (`badge::count`) in two tones: `danger-solid` for mentions and direct messages (the rail, sidebar, lists), `accent-solid` for things waiting on you (agent approvals). Without a count: an 8-px `accent-solid` dot |
| **List item** | Every row of a list, listbox, tree or side navigation (`list_item`). Heights: *nav* 30 (sidebar, side navigation), *line* 36 (one line), *tall* (content height, 8 px above and below: two lines). `radius.md`, 8-px (nav) or 12-px padding and gap, Body. Selected = `bg-selected`; *current* (the keyboard's row while focus stays in a field) = `bg-hover`. Weight never changes with state, so text never shifts; unread rows are semibold by content, not by state |
| **Side navigation** | 224 px column on `bg-sidebar`, ruled off on the right, 8-px padding, 2-px gaps; nav list items; group labels in Caption semibold `text-muted` |
| **Card** | One thing (a post, a pinned message, a result, a link preview, an option): `bg-raised`, 1-px `border-subtle`, `radius.lg`, 12-px padding, 8-px gaps. Hover = border up to `border-strong` + the hover layer; pressed one step deeper; a card that is a radio option is `accent-subtle` with an `accent-solid` border while chosen. No shadow at rest; a caller's row layout overrides the card's column. A *panel* is the same block when it only contains (a *toned panel* outlines it in a tone over its tint: the one block that warns); a *table* is a panel of 48-px rows ruled off from each other; a *well* is a recessed `bg-sunken` box |
| **Chip** | 28 px (reactions 24), `radius.full`, Small. *Filter*: outlined in `border-subtle`, on = accent tint + `accent-solid` border + `accent-text`. *Removable* (a chosen recipient): accent tint, a 12-px ×, the whole chip removes it. *Reaction*: emoji + count on `bg-control`; yours on the accent tint with an accent border; the emoji hops (`spring-bouncy`, 4 px) when the count changes |
| **Link** | Accent (`accent-text`) or plain (keeps the text colour: an author's name, a quoted reply). Underlined on hover, dimmed while pressed, the focus ring on the keyboard (the link carries `space-1` of room inside it, given back by a negative margin, so the ring never touches the glyphs) |
| **Segmented control** | A `bg-control` track, 2-px inset; options 28 px, `radius.sm`; the chosen one raised on `bg-raised` with the button shadow, Body strong. A radio group |
| **Swatch** | A 20-px colour in a 28-px ring; the chosen one ringed in `text-primary` with a check |
| **Floating toolbar** | `bg-overlay`, `border-strong`, `radius.lg`, `shadow-3`, 2-px padding and gaps, 28-px icon tools; fades in (`duration-fast`). Its tools are not Tab stops: the keyboard acts through shortcuts named in their tooltips |
| **Badges** | One `Tone` (neutral, accent, good, warning, danger) for the app. *Tag*: 20-px soft pill in the tone's tint. *Label*: square-cornered Caption on `bg-control` (a role, a file kind). *Pill*: outlined in the tone, Caption semibold (a state that matters). *Status*: a 6-px dot and a word |
| **Text roles** | Features name what text is, never its size and colour: *strong* (Body strong primary), *secondary* (Small secondary), *muted* (Small muted), *caption* (Caption muted), *mono* (Code), *meta* (parts joined by " · "), *two lines* (strong over secondary), *quote*, *code block*, *key cap*. A row's *name* stands out by `Emphasis`: *unread* = semibold primary, *dimmed* = muted (muted channels, offline people). *Toned* = Caption in a tone with an optional 12-px icon (queued, failed, over a limit). Any role can be made a screen-reader Label with an id (`text::readable`) |
| **Headings** | *Page title* Title 2 (level 2) + an intro in Small muted; *section* Body strong (level 3) + an optional Small secondary line, as a named group; *group label* Caption semibold muted over a group, lined up with its column (over list rows, `row_heading` insets it like the rows' text); `heading::title` sets the level and size the outline needs. A pane's top bar is `screen::header` (48 px, Title 3, ruled off below), with an optional *count* (Small muted after the title, heard as "Members, 14"), a *subtitle* on the title's baseline (a topic) and a *leading* control |
| **Tile** | A 40-px `radius.lg` tile of initials or an icon (a workspace in the rail): at rest the hover layer, selected = `accent-solid` with `text-on-accent`. An *avatar button* is round, keeping `space-1` round its avatar so the focus ring (drawn inside) is never under the picture |
| **Field trigger** | A button drawn as a 32-px field (`bg-app`, `border-subtle`, `radius.md`): an icon, the placeholder in `text-muted`, a key cap. Hover raises the border to `border-strong`. It opens the real field (the quick switcher) |
| **Grid cell** | A checkbox cell filling its slot in a roving grid (permissions × roles); the grid keeps focus and its cursor cell shows `bg-hover` and the focus ring |
| **Icon tile / monogram** | An icon on a rounded square in a tone's tint (28–40 px, `radius.md`; 40+ `radius.lg`); letters on a colour (`radius.lg`, 48+ `radius.xl`) |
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
| Hover | The `bg-hover` state layer, fading in and out over `duration-instant` (from wherever it was, so a quick pass never flickers); a surface with its own fill keeps it (selected, chosen); cards and chips bring their border up to `border-strong`; an icon button's icon fades to `text.primary` with it |
| Pressed | One step deeper than hover: the `bg-pressed` layer (a translucent fill grows denser), at once; letting go fades back over `duration-instant`; buttons also sink 1 px (`shadow-pressed` on filled ones). Text links dim (and underline on hover) without fading. Every clickable thing has hover and pressed; they come from the kit (`press.rs`), never from a feature |
| Selected | `bg.selected` + `text.primary` (+ 2-px accent bar for the active channel) |
| Focus (keyboard) | `ring-focus`: 2-px ring over a 2-px halo, inside the control (never covered or clipped), appearing over `duration-instant`; keyboard focus only (`:focus-visible` semantics). Children paint above it, so a control whose child reaches its edge keeps `space-1` of padding, and what floats over a control (a message's toolbar) stays over its ring. In a list whose focus stays on the list (the message history), the keyboard's row takes the ring the same way, inside a row inset `space-2` from the left and clear of the scrollbar's 12-px track |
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
- Respects OS settings: reduce motion, increase contrast, and text size (the whole type ramp scales 90–130 %).
  - **Reduce motion:** animations show their end state (GPUI's `reduce_motion`, read from the OS at start and whenever a window becomes active).
  - **Increase contrast:** "Follow system" switches to the high-contrast theme; an explicit theme choice still wins.
  - **Text size:** type is set in rems, and the window's rem follows the OS size (where the OS has one for apps) or the person's own: **⌘+ / ⌘− / ⌘0** step 10 % between 90 % and 130 %. Spacing does not scale; rows grow with their text (minimum heights, never fixed ones).

### 11.2 Keyboard model

| Mechanism | Behaviour |
|---|---|
| **Regions** | **F6 / Shift-F6** cycle the panes: workspace rail → sidebar → message list → composer → right panel. Each pane remembers its last focused item |
| **Tab order** | Within a pane, Tab / Shift-Tab follow visual order. Composite widgets (lists, menus, rail, tabs, toolbars) are **one tab stop** with **roving focus** inside |
| **Roving focus** | Arrow keys move, Home/End jump, type-ahead letters find (channels, people, menu items), Enter/Space activate |
| **Message list** | One tab stop. ↑/↓ moves between messages (arriving starts at the newest one on screen), Page Up / Page Down by a screenful less one, Home / End to the oldest loaded and the newest; the view scrolls only when the message isn't wholly in view. Enter opens actions; R reply, T thread, E edit (own), + react, P pin, Delete (own, with confirmation). Esc returns to the composer |
| **Overlays** | Focus moves into the overlay and returns to its trigger on close. Esc always closes the topmost overlay. Only modals (dialogs, sheets) trap Tab and F6. While a menu, popover, dialog or sheet is open nothing behind it is hovered, clicked or scrolled; a click outside closes it (except alert dialogs). Stacking: menus, popovers, dialogs and sheets stack in the order they opened (a menu opened from a dialog sits over it); toasts over all of them; tooltips over everything. A closing overlay fades out (§7.3) but is closed at once: focus is already back, the window behind takes the pointer and the wheel again, nothing in it can be clicked, and Tab never lands in it (a popover that Tab reaches while it fades goes at once) |
| **Visible focus** | Always `ring-focus` for keyboard focus (`glow-focus` on the composer); never removed, never clipped, never colour-only |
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
   - **Headless, in every `cargo nextest` run** (no window): every Tab stop on every inventory screen has a name (`every_tab_stop_on_every_screen_has_a_name`, from the names the kit records as controls draw); every token pairing passes AA (7:1 in high contrast) in every theme, and so does every text colour at `opacity-pending` (`contrast.rs`).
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

- `client/ui-kit/src/tokens.rs`: the scales and semantic tokens above as Rust constants; a `Theme` struct (`light`, `dark`, `high_contrast`) holding semantic tokens only. A snapshot test (`client/ui-kit/tests/tokens_match_design.rs`) fails if any value differs from `docs/design/design-tokens.json` (v2: generated by `docs/design/tokens.py` from `docs/design/palette.json` and this document; in `docs/design/v2/` until P5), and `contrast.rs` re-runs the 129 WCAG checks in CI (translucent fills are composited over the surface they sit on before measuring).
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
- **Features compose; the kit draws.** Features and apps build screens from kit components only: `button`, `list_item` (rows, side navigation), `card` (cards, panels, tables, wells, list boxes), `chip`, `link`, `segmented` (and swatches), `toolbar`, `choice` (incl. `Select`), `badge`, `text`, `heading`, `media`, `status`, `form`, `layout`, `overlay`, `menu`. Every clickable component wires hover, pressed, the focus ring and disabled through one core (`ui-kit/src/press.rs`), so they cannot drift. `cargo xtask check-boundaries` fails when a feature or app spells a hover or pressed state, a pointer cursor or a shadow, or puts `on_click` on a raw `div()`; a real exception carries `// raw-ok: <why>` and is counted.
- The Gallery shows every component in every state ("Lists, cards and chips"; "Text, badges and boxes"), and a test clicks each one.
- Changes to this document come first; token changes then follow in code.
