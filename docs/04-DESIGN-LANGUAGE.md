# Kizuna: Design Language v2 (desktop)

> **Personality:** warm, unhurried, kind, crafted: **Washi** (和紙, hand-made paper), a well-kept notebook you share with the people you work and play with · **Accent:** tea-green teal (OKLCH hue 192) on warm paper neutrals (hue 72) · **Theme:** follows the OS: light and dark designed equally, each with a high-contrast version (four themes, one palette)
> **Implementation:** `client/ui-kit` v2 design tokens, generated from `docs/design/design-tokens.json` v2, which `docs/design/tokens.py` builds from `docs/design/palette.json` (colour, §2) and this document (`tokens.py --check` fails if the two differ; the contrast report and the reference page `design-language.html` come from the same run). v1's generator and outputs are archived, unbuilt, in `archive/ui-v1/docs-design/` (task P5). No view ever uses a raw colour, size or duration; it uses a token from this document. Identity chosen by the owner from three directions in [`docs/design/identity/`](design/identity/README.md) (Q1, 2026-12-08), with Sumi's compact spacing as the compact density and Matsuri's person-coloured names (an option) and reaction burst borrowed.
> **Status:** v2.0 draft, 2026-12-09: every section written (D1–D8, D10), emoji (D6, §8.8) included; owner sign-off (Q2) pending. (v1.9, the calm indigo language that desktop v1 was built with, is in git history.)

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
| `bg-control` | `#372b1d13` | `#f9f4ee14` | `#372b1d12` | `#f9f4ee1a` | Resting fill of soft buttons, chips, tags and inline code. |
| `bg-pressed` | `#372b1d1c` | `#f9f4ee1f` | `#372b1d29` | `#f9f4ee2e` | State layer: pressed, and hovered chips or soft buttons. |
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

- **Contrast (WCAG 2.2).** Text is at least 4.5:1, and UI parts (control outlines, the focus ring, solid fills, presence shapes, status dots) at least 3:1. The high-contrast themes ask for 7:1 and 4.5:1. Translucent tokens are checked laid over each surface they are drawn on. `palette.py` checks 256 pairs per theme (1,024 in all) and exits 1 if any fails; `text-disabled` and the decorative status borders are exempt.
- **Every surface a message sits on** is checked for `text-primary`, `text-secondary`, `text-muted`, `accent-text` and every `name-*`: `bg-app`, `bg-raised`, `bg-highlight`, `mention-bg`, `accent-subtle` and `danger-bg`, each plain and hovered (`bg-hover` over it). That covers the plain message, the hovered one, the one you jumped to, the one that mentions you, the thread pane on either `bg-app` or `bg-raised`, your message while it is pending or queued and a message that has just arrived (the fresh tint, `accent-subtle`), and your message that failed (`danger-bg`, where `danger-text` is checked on the hovered tint too).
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
| Emoji | In text: the OS emoji font, through fallback (§3.4). Standing on their own: **Noto**, drawn by the kit (§8.8) | Google (Noto); in text Apple, Microsoft or Google | — | Inside text, colour glyphs are what GPUI can draw on every OS. Where an emoji stands alone, Noto's art matches Washi and can animate (§8.8.1) |

**Fraunces is never used for running text, numbers that change, or anything a person types.** If a workspace or channel name has a character Fraunces doesn't cover (Greek, Cyrillic, CJK, Arabic and other non-Latin scripts), draw that whole title in Figtree 700 at the same size and line height, rather than mixing a serif with fallback glyphs inside one name. Check once per title string with the font's character map, and cache the result with the string.

**Emoji in text.** An emoji in a line of text takes the size of the role around it (15 px in `body`, 12.5 px in `caption`), sits on the same baseline, and never makes the line taller: the role's line height holds. Emoji in text come from the OS emoji font through the fallback chain (§3.4). Kizuna bundles no emoji font for text, because GPUI can't draw Noto's font formats on macOS and Windows (§8.8.1). An emoji that stands on its own (a reaction, a message that is only emoji, the picker, the composer's emoji menu) is drawn by the kit from Noto's art, at the sizes in §8.8.2.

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
| Emoji in text (§8.8.1: none bundled) | Apple Color Emoji | Segoe UI Emoji | Noto Color Emoji |

- **Han characters follow the reader's language,** not the writer's. A name in kanji is drawn with Japanese glyph shapes on a Japanese system and Chinese shapes on a Chinese one. That is what every native app does, and we can't know a name's language. macOS and Windows already work this way.
- **Linux needs one fix (K1).** cosmic-text picks the CJK font only when the locale is exactly `ja`, `ko`, `zh-TW` or `zh-HK`, but real locales are `ja-JP`, `ko-KR` and so on. Without a fix, kanji fall to Noto Sans CJK SC, while kana always go to JP. So on Linux the kit puts one family at the head of `FontFallbacks`, chosen from the locale's language: `ja*` → Noto Sans CJK JP, `ko*` → Noto Sans CJK KR, `zh-TW` or `zh-Hant*` → Noto Sans CJK TC, `zh-HK` → Noto Sans CJK HK, anything else → none.
- **What each OS must have.** All the macOS fonts above ship with macOS. On Windows 11, Segoe UI, Segoe UI Emoji, Segoe UI Symbol, Yu Gothic UI, Microsoft YaHei UI, Microsoft JhengHei UI and Malgun Gothic are in the default install; Meiryo UI and the other CJK families are optional Feature-on-Demand packs, so we don't rely on them. On Linux, the CJK fonts come from distribution packages (`fonts-noto-cjk` on Debian and Ubuntu, `noto-fonts-cjk` on Arch, the `google-noto-sans-cjk` fonts on Fedora). The Linux packages should list them as recommended dependencies, along with Noto Sans and Noto Color Emoji. Without them, CJK text may show as missing-glyph boxes.
- **Times.** Some OS time formats put a narrow no-break space (U+202F) before "AM"/"PM", and Figtree doesn't have that character. The formatter replaces it with U+00A0, so the gap comes from Figtree, not a fallback font.
- **To verify in K1** (Gallery, each OS): a test line `Figtree Ωμέγα Привет Tiếng Việt 日本語 中文 한국어 עברית العربية ⌘⌥⇧ 👍 🇯🇵` in `body`, `body-strong` and `title`. It checks that the fallback fonts above are the ones drawn, that the weight carries into fallback faces, and that right-to-left runs are ordered correctly. GPUI's bidirectional support hasn't been checked yet.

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

**Outside this total:** `Noto-COLRv1.ttf` (5.0 MB upstream) is in the binary too, but as image data for the emoji the kit draws, never as a text font or in `FontFallbacks`; it and the gzipped Lottie animations (about 5.3 MB) are listed in §8.8.1.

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

**Media in messages**

| Token | px | Use |
|---|---|---|
| `size-attachment-max` | 360 | The box every attachment, image and link card in a message fits within: at most 360 wide and 360 tall |

**Emoji** that the kit draws (reactions, jumbo messages, the picker, menus) have size tokens too: `size-emoji-reaction` … `size-emoji-picker-height`, in §8.8.2. Emoji inside text take their text role's size (§3.1).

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
| Typing line | `layout-typing-line` | 24 | fixed | Between the list and the composer; always reserved, so the list never moves |
| Status bar | `layout-statusbar` | 24 | fixed | Along the window's bottom, under every region: connection, round trip, sync, slow down (§9.5) |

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
| `size-emoji-reaction` | 18 | 16 |
| `size-emoji-jumbo` | 48 | 40 |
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

1. **Instant where it's frequent.** Hover, press, selection, focus, typing, scrolling, channel and workspace switches, resizing and theme changes have no animation at all. They change within one frame. The one exception follows a hover, it doesn't animate it: once the hover has changed (at once), an animated emoji under the pointer may play (rule 7, §8.8.3).
2. **Fade first, move little.** Opacity and colour do most of the work. Movement is kept apart from fades and stays short: at most 16 px. The exceptions travel their own size (panes, sheets, the connection banner, gaps closing, the tab underline), plus the reaction burst and an item being dragged (§7.2.4).
3. **Ease in, then settle.** Entrances start quickly and land softly (`ease-enter`). Panels and other things that can be interrupted use springs that barely overshoot. Only the reaction emoji overshoots visibly (`spring-lift`), and only by about 5 % of its size.
4. **Exits are shorter and stay put.** An exit takes about two thirds of its entrance and fades where it is. Panes and sheets go back the way they came. A leaving element takes no clicks and no focus.
5. **Reading never moves.** Rows in the message list never slide. A new message makes its room at once and fades in. Text never re-wraps during an animation: a pane that changes the main pane's width does so in one step (§7.3).
6. **Interruptible.** A spring retargets and keeps its velocity, so a toggle pressed twice reverses smoothly. A timed animation that is interrupted jumps to its end, and the next one starts from there.
7. **Loops only while something is in progress.** Typing dots, skeletons and spinners loop while their process runs and stop when it ends. The one other loop is an animated emoji under your pointer, which plays only while you hold it there and starts no new cycle after `emoji-hover-max` (§8.8.3). Keyboard focus never loops an emoji: it plays it once. Nothing loops, pulses or blinks for attention: not unread, not mentions, not errors.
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
| `delay-tooltip` | 500 ms | Pointer hover before a tooltip shows. Only the pointer waits: keyboard focus shows a tooltip at once, as in v1 |
| `delay-tooltip-swap` | 300 ms | For this long after a tooltip hides, the next one shows at once (moving along a toolbar) |
| `delay-pending` | 500 ms | A sending message waits this long before "Sending…" shows, so fast sends never flash it |
| `delay-content` | 60 ms | A pane's content starts fading in this long after its surface starts to open |
| `delay-toast` | 5000 ms | How long a toast stays before it leaves by itself. Errors stay until dismissed |
| `delay-toast-resume` | 2000 ms | How long a paused toast (hovered, or one of its buttons focused) stays after the pointer or focus leaves it |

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

GPUI skips `with_animation` entirely under reduce motion, so the kit drives the reduced fade itself: a small leaf requests about six frames with `request_animation_frame`, which is allowed because it only changes opacity and always ends. It is one of the kit's two hand-written frame loops; the other is the emoji clock (§8.8.3), a timer at `emoji-fps` that steps sprite frames. Every other kit animation must go through `with_animation`, `with_spring` or an SVG timed transformation.

| Under reduce motion | Becomes |
|---|---|
| Movement or size change of something entering (overlays, panes, sheets, toasts, the pill, messages) | The reduced fade, at the end position and size |
| Movement or size change of something leaving | The reduced fade out, where it is, then removed |
| Movement of something that stays (knob, underline, reorder gap, toast stack, scrolling) | Instant |
| Colour changes and cross-fades (chip colour, counts, failed tint) | Instant |
| A tint that carries meaning (a jumped-to message) | Shown at full strength for 1 s, then removed at once (a timer, not an animation) |
| A tint that only decorates (a sent or arrived message settling) | Not shown |
| `spring-lift` and the burst | None |
| Animated emoji (§8.8.3) | Never start: each shows its still, the rest frame chosen at build time, never a frame from the middle. A play running when reduce motion turns on jumps to its rest frame at once. The **Animate emoji** switch (§8.8.3) does the same for emoji only; the pop and burst follow reduce motion alone |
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
| 11 | Tooltip shows; hides | Tooltip | Pointer hover: after `delay-tooltip`. Keyboard focus: at once, with no delay (as in v1). Either way it fades in with no movement. Moving to a neighbour within `delay-tooltip-swap` swaps it at once | `duration-micro` in and exit | `with_animation`, Presence | Leaf | Instant |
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
| 61 | Animated emoji: a reaction or a jumbo message arriving live or added by you; the pointer resting on one, or keyboard focus reaching it; the picker's preview (§8.8.3) | The emoji's own fixed box, in a leaf view | Noto's animation plays from its rest frame round to the same frame: once at a moment or on keyboard focus, in a loop only while the pointer rests on it (no new cycle after `emoji-hover-max`). At most `emoji-max-playing` in a window; any more show their still. Never inside text | `emoji-fps` (the emoji clock) | The kit's `EmojiClock` notifies the `AnimatedEmoji` leaf views it holds; each paints one cell of a sprite sheet (`paint_image`). Not `img()`, not `with_animation` | Row in messages: a notify re-renders the leaf and its ancestors, with cached rows reused (0.62–0.68 ms a tick with ten rows notified, measured in R1; the emoji's own share ≤ 0.2 ms for 50, computed). Leaf for the picker's preview. One tick counts as one animation of its class, however many emoji play | The still (rest frame); never starts |
| **Loading** | | | | | | | |
| 62 | Skeleton | Skeleton bars, each a monochrome SVG rectangle sized by layout | A soft, synced pulse: alpha 100 % → 55 % → 100 %, all bars in phase app-wide. A pulse, not a sweep: a travelling highlight would need layout changes on divs every frame, or an SVG moving far from its start bounds, which GPUI clips | `duration-pulse`, `ease-settle` | SVG timed (alpha, `alternate()`, `EaseInOut`, `with_max_fps(30)`) | GPU | Static at full opacity |
| 63 | Spinner | Spinner icon (SVG) | Turns clockwise | `duration-spin`, `ease-linear` | SVG timed (`TimedTransformation::rotation`, `with_max_fps(60)`) | GPU | Static, with its text label |
| **Drag and drop** | | | | | | | |
| 64 | Pick up (reorder channels, categories, workspaces, pins) | Item, drag preview | The item in place dims to a placeholder at once; the preview, at the raised elevation, follows the pointer directly | `duration-instant` | none (GPUI drag preview) | None beyond GPUI's own redraw on each move while dragging | Same |
| 65 | Others make room | Placeholder gap | The gap moves to where the item would land; the rows after it shift | `spring-snug` | `with_spring` (placeholder height) | Region (the list; the window already redraws while dragging) | Instant |
| 66 | Drop | Item | The preview goes; the item is in its new place at once. The drop tint, `accent-subtle`, shows on its row and settles back to the row's resting fill, or to `bg-selected` if the row is the open channel. Rail tiles show no tint (they are already filled, §9.5) | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row or Region, once | No tint |
| 67 | Cancel (Esc, or dropped outside) | Gap, item | The gap closes back to the item's old place; the preview goes at once | `spring-snug` | `with_spring` | Region | Instant |
| **Later tasks** | | | | | | | |
| 68 | Icon micro-animations (bell, send, add reaction, chevron and others) | Icons | Designed in §8 (task D5): SVG transforms only, durations and curves from §7.2, one-shot at a moment or a loop only while in progress | §7.2 tokens | SVG (see §7.5 for one-shots) | GPU or Leaf | Defined per icon in §8; static or a short tint |
| **Launch** | | | | | | | |
| 69 | The app starts: the launch screen appears | The Kizuna mark (drawn by the kit, §8.1) | Fades in once, in place: no movement, no scale. Then it stays still for as long as the screen shows. It never "breathes", pulses or loops: waiting is shown only by the `loader` beside what is loading, after `delay-pending` (§9.5) | `duration-medium`, `ease-enter` | `with_animation` (opacity) in a leaf view holding the mark | Leaf, once per start | Reduced fade |

### 7.4 Rules and frame budget

- **Nothing loops for attention.** Loops are only the typing dots, the skeleton and the spinner, and only while their process runs, plus an animated emoji while the pointer rests on it, for at most `emoji-hover-max` (§8.8.3). Unread, mentions, errors, calls and presence never pulse, blink or ripple.
- **Delight only at moments.** `spring-lift` and the burst are the only overshoot and the only celebration, and they play only when you add a reaction. A new delight moment needs the owner's approval and a row in §7.3.
- **No animation on frequent actions:** hover, press, selection, focus, typing, scrolling, switching channels or workspaces, resizing. The hover or focus change itself is always instant; an animated emoji may then play while the pointer stays (a loop, bounded by `emoji-hover-max`) or once on keyboard focus (§8.8.3).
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
- **Animated emoji (D6, spike R1): designed in §8.8.** Only emoji that Noto animates, only where an emoji stands on its own (reactions, jumbo messages, the picker's preview), once at a moment or on keyboard focus, or in a loop while the pointer rests on it (bounded by `emoji-hover-max`), at most `emoji-max-playing` at once, on one `emoji-fps` clock, paused when hidden, unfocused or off screen, and a still under reduce motion. A tick in the message list is Row (the notified views and their ancestors re-render, cached rows reused); in the picker it is Leaf (§8.8.6). The reaction pop (row 52) changes the emoji's drawn size and works the same on a still or a playing emoji.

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
| **Not in the set** | Things the kit draws itself, never icons: presence marks (§2), the unread dot, badges, the checkbox box and radio dot, the switch, typing dots, skeleton bars, the reaction burst ring (§7.3 row 54) and the Kizuna mark on the launch screen. Emoji are §7.3 rows 51–61 and §8.8, not icons |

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

**87 icons in all:** 86 bundled outline glyphs plus `star`, which stays listed but unbundled, and two filled variants (`pin-filled`, `bookmark-filled`), so the kit bundles 88 SVG files. A row marked ◆ has a micro-animation (§8.5).

**Shell and navigation**

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `hash` | `hash` | `hash` | Channels in the sidebar, header, quick switcher, search results, inbox, create-channel modal, confirmations; admin channel pickers (moderation, retention) |
| `lock` | `lock` | `lock` | Private channels; the permission-denied state; legal holds; security; channel access |
| `dm` | `message-circle` | `message-square` | The DM tile on the rail, the DM list, the new-DM picker; forum posts; "posted" in agent activity; integration posts |
| `threads` | `messages` | `messages-square` | The Threads shortcut, a thread summary ("12 replies"), the thread panel, the threads inbox, the quick switcher; "created a thread" in agent activity |
| `forum` | `message-2` | new | Forum channels: their sidebar row, the channel header, the quick switcher, search results, the create-channel modal's Forum kind. Not `messages`, which is already `threads` and sits beside forum rows in the sidebar; `message-2` (one square bubble with two lines of text: a post) stays apart from `threads` (two bubbles) and `dm` (a round bubble) |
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
| `clock` | `clock` | `clock` | "Sending…" (pending), retention, waiting approvals, a member timeout, forum post times, the emoji picker's Frequently used tab |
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

**Emoji picker category tabs**, in the picker's order (§8.8.4): Frequently used, Smileys, People reuse `clock`, `smile` and `user`; then

| Our name | Tabler | v1 | Where used |
|---|---|---|---|
| `paw` | `paw` | new | Animals and nature |
| `food` | `tools-kitchen-2` | new | Food and drink |
| `car` | `car` | new | Travel and places |
| `ball` | `ball-football` | new | Activities |
| `bulb` | `bulb` | new | Objects |
| `heart` | `heart` | new | Symbols |
| `flag` | `flag` | new | Flags |

**Inventory check.** Every item of `docs/design/screen-inventory.md` is covered: each screen's icons are in the rows above, and screens with no icon of their own (day dividers, author grouping, code blocks, the presence picker's marks, badges) are drawn by the kit (§8.1). A new screen adds its glyphs here first.

### 8.5 How icons ship

- **Files.** `client/ui-kit/assets/icons/<our-name>.svg`, one per bundled icon (88 files), copied from `@tabler/icons` 3.56.0 with two changes only: the invisible bounding path (`<path stroke="none" d="M0 0h24v24H0z" fill="none"/>`) and the `class` attribute are removed. The stroke stays at Tabler's 2 in the file, so a diff against upstream stays clean. The folder keeps a `README.md` (our name → Tabler name, the version, how to add one) and Tabler's `LICENSE`.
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

### 8.8 Emoji

Washi's emoji are Google's **Noto** emoji: round, soft and friendly, the same family as Washi's icons in spirit. Emoji are people's words, not icons, so this section is separate from the icon set. An emoji is drawn in one of two ways:

- **Inside text** (message bodies, the composer, names, statuses in rows, previews, the Inbox, forum tags, notifications), it is a glyph of the OS emoji font, at the size of the text role around it (§3.1). GPUI's text has no inline elements, so text emoji never animate.
- **Standing on its own** (a reaction, a message that is only emoji, the picker, the composer's emoji menu), the kit draws it from Noto's art, at a size token, and the emoji Noto animates may play (§8.8.3).

| Where | Drawn as | Size (§8.8.2) | Animates |
|---|---|---|---|
| Inside text, everywhere | OS emoji font glyph | The text role's | Never |
| Inbox rows and the do-not-disturb summary ("Aiko reacted 🎉 to your message") | OS emoji font glyph, in the row's line | The text role's | Never |
| Forum tags, on post cards and as filter chips | OS emoji font glyph, first in the tag's text (§9.7) | The tag's text role | Never |
| Reaction chip | Kit, Noto | `size-emoji-reaction` | Yes (§8.8.3) |
| A reaction whose emoji the build doesn't know | Text, as above (§8.8.5) | `size-emoji-reaction` as a text size | Never |
| A message that is only emoji (jumbo) | Kit, Noto | `size-emoji-jumbo` | Yes |
| Picker grid | Kit, Noto still | `size-emoji-picker` in a `size-emoji-cell` | Never |
| Picker preview footer | Kit, Noto | `size-emoji-preview` | While the pointer rests on its cell; once when the keyboard reaches the cell |
| Emoji autocomplete, status suggestions, the custom status editor's emoji button, the skin-tone button | Kit, Noto still | `size-emoji-menu` | Never |
| Skin-tone choices | Kit, Noto still | `size-emoji-picker` in a `size-emoji-cell` | Never |
| OS notifications | The OS draws the text | The OS's | Never |

#### 8.8.1 The set and its licences

| What | Source (pinned: a commit, a release, or a committed snapshot with hashes) | Licence | In the binary | Used for |
|---|---|---|---|---|
| **Animations** | Noto Animated Emoji: `fonts.gstatic.com/s/e/notoemoji/latest/<codepoint>/lottie.json` for every emoji in `noto-emoji-animation/data/api.json` (881 files, skin-tone variants included). The path is `latest`, which moves, so the asset build fetches once and commits the gzipped files with a manifest (each file's URL, fetch date and SHA-256) and a copy of the licence statement from Google's FAQ page | **CC BY 4.0** (content, with attribution; see Attribution below) | About 5.3 MB as gzipped Lottie (computed in R1 from 0.60 MB per 100) | Reactions, jumbo messages, the picker's preview, and their stills (the rest frame) |
| **Stills** | Noto Color Emoji, `googlefonts/noto-emoji` `2D/fonts/Noto-COLRv1.ttf` and `2D/fonts/LICENSE` | SIL OFL 1.1 (fonts); Apache-2.0 (the repository's tools and images) | 5.0 MB upstream (K20 records the deflated size) | The still of every emoji that can't animate where it is shown (§8.8.3). Read as data and rasterised by the kit (below); never put in the font fallback list |
| **Picker data** | `googlefonts/emoji-metadata` `emoji_17_0_ordering.json` | Apache-2.0 | 0.72 MB upstream; the build keeps only the fields below | Categories and order (1,760 emoji in 9 groups), shortcodes, emoticons, skin-tone variants, which emoji animate |
| **Names and keywords** | Unicode CLDR annotations, English (`annotations/en.xml` and `annotationsDerived/en.xml`) | Unicode License v3 | Estimated 0.2–0.3 MB | Accessible names, the preview's name, search |
| **Emoji in text** | The OS: Apple Color Emoji, Segoe UI Emoji, Noto Color Emoji (Linux) | Not bundled | 0 | Every emoji inside text (§3.4) |

**Why the text emoji are the OS's, not a bundled Noto font.** Washi would look most even with Noto everywhere, but GPUI 0.3.16 can't draw a bundled Noto font on two of the three OSes (read in its source):
- `NotoColorEmoji.ttf` (10.7 MB) is CBDT colour bitmaps. CoreText doesn't draw CBDT (Noto's README: "On macOS, only Chrome supports it"), and GPUI's DirectWrite path asks only for COLR layers (`gpui-pre-windows` `direct_write.rs`: "todo: support formats other than COLR"). Only Linux (cosmic-text and swash) would draw it.
- `Noto-COLRv1.ttf` (5.0 MB) is COLR version 1 (paint graphs with gradients). swash reads only version 0 layers, and GPUI's DirectWrite path translates only COLR layers, not paint graphs. CoreText wasn't checked.
- So a bundled font would give Noto on Linux and boxes or plain outlines elsewhere. The OS fonts are complete, hinted for text, and cost nothing. The trade-offs:
  - On macOS and Windows an emoji in text (Apple's or Microsoft's art) looks different from the same emoji in a reaction (Noto's). Where an emoji is large or animated, Washi gets Noto.
  - **Windows has no flags in text:** Segoe UI Emoji has no regional-indicator flags, so a flag inside text (a message, the composer) shows as its two letters (🇯🇵 as "JP"). A flag in a reaction, a jumbo message or the picker is Noto's.
  - On Linux, text emoji need the distribution's Noto Color Emoji package, a recommended dependency of the Linux packages (§3.4). Bundling `NotoColorEmoji.ttf` for Linux alone would add 10.7 MB for a case the package already covers, so it isn't bundled.
- **Revisit** when GPUI's three text systems draw COLRv1: then `Noto-COLRv1.ttf` goes first in `FontFallbacks` on every OS and text emoji become Noto too. K20's Gallery page shows the test line of §3.4 (it includes a flag) so the gaps stay visible.

**How the kit draws a still.** The same `vello_cpu` 0.5 that draws the Lottie animations (R1) has a `text` feature whose glyph painter (`glifo` 0.6, Apache-2.0 OR MIT) draws COLR version 1 glyphs through `skrifa`. The kit rasterises Noto stills with it on the background executor, at the exact device size. This was read in the source, not run: K20 checks every still against Noto's PNGs in the Gallery. If it falls short, the fallback is still sheets made at build time from Noto's own PNGs (Apache-2.0; 4.95 MB for all 3,750 at 32 px, 11.7 MB at 72 px), which K20 then measures; the stills' notice then becomes Apache-2.0 plus the notice of the flag images Noto takes from `third_party/region-flags`.

**The rest frame.** An animation's first frame is not the still's pose (R1: 😀 starts on a slight smile). The build picks, for each animation, the frame closest to its Noto still (the smallest pixel difference at 64 px). That **rest frame** is the still of an animated emoji wherever it can play (reaction chips, jumbo messages, the preview), and every play starts and ends on it, so nothing jumps. Everywhere else (the grid, menus, the skin-tone choices, the status button) and for every emoji Noto doesn't animate, the still is the `Noto-COLRv1.ttf` glyph; since the rest frame is chosen to match it, the two differ very little.

**Attribution.** About → Open-source licences lists four bundled entries beside the crates. They go into `xtask/src/licences.rs`'s `BUNDLED` list for `kizuna-desktop` when v2's app is added back to its `BINARIES` (today the desktop is skipped and its `BUNDLED` entries are v1's). `BUNDLED` copies one licence file per entry into the notices, checks no licence and has no field for an attribution line, so each entry's file is a notice the asset build writes: the text below, then any copyright or credit line the sources carry (the font's name table, fields in `api.json` or the Lottie files), then the licence's full text. The animations are content, not software: like DB-IP's data (a `[[data]]` entry in `deploy/licence-register.toml`), they get an entry in that register naming the licence and the attribution, and K20 adds a check that every bundled entry's licence is OSI-approved or is this one CC BY 4.0 content entry. Cargo's `deny.toml` governs crates only and doesn't change.

| Entry | Licence | Text shown |
|---|---|---|
| Noto Animated Emoji (animations) | CC BY 4.0 | "Animated emoji by Google, from Noto Emoji (googlefonts.github.io/noto-emoji-animation), licensed under Creative Commons Attribution 4.0 International (creativecommons.org/licenses/by/4.0). Modified: Kizuna re-renders the animations as sprite frames at the sizes it shows. Provided as is, without warranties; see section 5 of the licence." Then any copyright notice supplied with the files (CC BY 4.0 §3(a)(1)(A)) |
| Noto Color Emoji (emoji images) | OFL 1.1 | The font's copyright line and the `LICENSE` file from `2D/fonts/` |
| Emoji metadata (picker order, shortcodes, skin tones) | Apache-2.0 | The repository's `LICENSE` |
| Unicode CLDR (emoji names and keywords) | Unicode License v3 | The licence text from the CLDR release |

#### 8.8.2 Sizes

Every emoji the kit draws has a size token. The kit rasterises each emoji at the exact device size of its box (logical px × the window's scale, rounded to a whole pixel), so an emoji is drawn one to one, never resampled. Boxes are whole logical pixels, so GPUI's bounds snapping keeps them on device pixels. The one exception is the reaction pop (§7.3 row 52), which draws the 100 % raster smaller (and at the top of its overshoot, 5 % larger) until the spring settles, about half a second. Kit emoji don't scale with the text-size setting, as icons don't (§4); text emoji do, with their role.

| Token | px | Device px at 1× / 2× | Where | Animated |
|---|---|---|---|---|
| `size-emoji-reaction` | 18 **D** | 18 / 36 (compact 16 / 32) | Emoji in a reaction chip (`size-reaction`, 28 **D**), in a fixed box | Yes |
| `size-emoji-jumbo` | 48 **D** | 48 / 96 (compact 40 / 80) | A message that is only emoji | Yes |
| `size-emoji-menu` | 20 | 20 / 40 | Menu rows: emoji autocomplete, status suggestions; the skin-tone button; the custom status editor's emoji button | No |
| `size-emoji-picker` | 24 | 24 / 48 | The picker's grid, the skin-tone choices | No |
| `size-emoji-cell` | 36 | 36 / 72 | A grid cell (the emoji centred, 6 px each side) | n/a |
| `size-emoji-preview` | 32 | 32 / 64 | The picker's preview footer | Yes |
| `size-emoji-picker-width` | 348 | n/a | 9 cells (324) and `space-3` each side; the right side holds the scrollbar's track | n/a |
| `size-emoji-picker-height` | 420 | n/a | The whole picker; the grid gets what is left (about seven rows). Short windows: the window's height less 16 | n/a |

- **Emoji in text:** no token. The glyph takes the role's size (15 in `body`, 14 in `body-compact`, 12.5 in `caption`), sits on its baseline and never makes the line taller (§3.1). The composer is text, so emoji typed or picked into it are `body` glyphs.
- **Jumbo:** a message whose body is only emoji and spaces, with 1 to 10 emoji (counted as grapheme clusters), shows them at `size-emoji-jumbo`, `space-1` apart, wrapping. Only emoji the build knows count (sequences in the picker data, looked up in their fully-qualified form). Eleven or more, an emoji the build doesn't know, or any other character (a word, a mention, a link), and they stay text. A jumbo body is still text underneath: selection, copy and the accessible name are the emoji characters. Edits re-check the rule.
- **Reaction emoji:** 18 in a 28 chip leaves 5 px above and below; compact 16 in 24 leaves 4.

#### 8.8.3 Still and animated

**Which emoji animate:** only those Noto animates (`animated` in the picker data and a Lottie file in the build): 634 of the 1,760, mostly smileys (237 of 250), animals (125) and activities (60), and their skin-tone variants. The rest are always stills. These counts follow the picker data's groups; R1's 881 files are counted by `api.json`'s own categories (502 smileys, 118 animals and nature, skin-tone variants included), which group differently. The asset build prints the counts per group, and this table and §8.8.4's are corrected from it.

**Where:** only where an emoji stands on its own: reaction chips, jumbo messages and the picker's preview. Never inside text, in the picker's grid, in menus, in the sidebar or in notifications.

**When:**

| Moment | Plays | Notes |
|---|---|---|
| You add a reaction (from the picker or by pressing a chip) | Once, together with the pop and the burst (§7.3 rows 52–54) | Only when the reaction is newly yours |
| Someone else's reaction arrives live and adds a **new** chip on a message on screen | Once, as the chip fades in (row 55) | A count going up on an existing chip doesn't play. If another emoji started playing for someone else's action within the last second, this one shows its still and doesn't play (row 30's rule), so a busy channel stays calm |
| A jumbo message arrives live while you are at the bottom, or you send one | Once, after its fade-in starts (rows 25, 30) | The same one-second rule for others' messages. Loading history, switching channels and scrolling back never play (§7.1 rule 9) |
| The pointer rests on a reaction chip or a jumbo emoji | In a loop while it stays; no new cycle starts once it has rested `emoji-hover-max`, and the emoji then rests until the pointer leaves and comes back | Starts at once: the hover itself is instant. When the pointer leaves, the emoji finishes the cycle it is in (at most one, 4.25 s at the longest) and rests; that cycle still holds its place in the cap |
| Keyboard focus reaches a reaction chip (§8.8.5) | Once | Focus staying doesn't replay; moving away and back plays it again |
| The pointer rests on a cell of the picker | The preview loops, bounded by `emoji-hover-max` as above | The grid's cells never play |
| The keyboard moves to a cell of the picker | The preview plays once | |

- **One play is one full cycle** from the rest frame round to it (wrapping past the file's last frame), so the emoji never jumps. Noto's animations run 1.0–4.25 s (median 2.33 s, R1).
- **Not a celebration.** An emoji's animation is the emoji as its artist drew it, so it plays only at the moments above, all of them caused by a person. It never plays for attention, never repeats by itself, and nothing else in the UI moves with it. The only celebration is still the pop and burst (§7.4).
- **At most `emoji-max-playing` (8) at once in a window.** This is the emoji clock's own cap, apart from §7.4's limits: in those the clock counts as one animation of its class (§8.8.6), however many emoji it steps, so the pop, the burst, the typing dots and the rest never lose their place to emoji. When a ninth would start: one under the pointer, the keyboard's, or your own new reaction takes the place of the oldest play started by someone else's action, which goes to its rest frame at once; any other ninth shows its still and doesn't play later.
- **One clock.** A single `EmojiClock` steps every playing emoji at `emoji-fps` (30 fps; Noto's Lottie is 60 fps, drawn at every other frame). It runs only while some emoji is playing and visible, so a still screen has no timer.
- **Paused when it can't be seen.** The clock stops while the window is minimised or hidden (`observe_window_visibility`) and while it isn't focused. A covered window is detected only on macOS: Windows, and Linux without `suspended`, give no occlusion signal, so there a covered window pauses only once it loses focus. A row scrolled out of the virtual list, or a hidden pane, isn't painted, so its emoji isn't stepped. An emoji clipped by a non-virtual scroll area is still painted, so it registers with the clock only when its bounds meet the content mask at paint.
- **Stopping always shows the rest frame.** Whenever the clock pauses, a play is cut off (scrolled away, or its place taken at the cap), or reduce motion or the Animate emoji switch turns on, every affected emoji is painted at its rest frame at once, never left on a frame from the middle. A play-once that was cut off is dropped: nothing catches up later (§8.7). A hover loop paused while the pointer stays starts again from its rest frame when the clock resumes, with `emoji-hover-max` counted afresh.
- **Played once per message.** Playback state is owned by the caller and keyed by message and emoji (§7.1 rule 9), so a virtualised row that scrolls back doesn't replay.
- **Reduce motion** (§7.2.5): nothing plays and the clock never starts. Each animated emoji shows its rest frame, never a frame from the middle. The pop and burst don't play either (rows 52, 54).
- **The Animate emoji switch** (Settings → Accessibility, on by default) stops emoji animation only: off, nothing plays and the clock never starts, as under reduce motion, but the pop and burst still play unless reduce motion is on. Accessibility settings sync to every device, so it is a synced preference beside `reduce_motion`. That needs a new field of `Preferences` in `contracts/catalog.toml` and its server slice first (contract-first); until both exist the switch isn't shown. Whether v2 has the switch at all is the owner's decision (Q2).

**Emoji motion values** (theme tokens beside §7's and §8.6's; tests zero `emoji-fps`, which stops every play):

| Token | Value | Used by |
|---|---|---|
| `emoji-fps` | 30 fps | The emoji clock: frames a second for every playing animated emoji |
| `emoji-max-playing` | 8 | Animated emoji playing at once in a window: the clock's own cap, apart from §7.4's limits; the ninth shows its still |
| `emoji-hover-max` | 5000 ms | A hover loop starts no new cycle once the pointer has rested this long; the emoji then rests until the pointer leaves and comes back |

#### 8.8.4 The picker

The picker's frame (surface, tabs, grid, preview, skin-tone button) is in §9.9. It opens from the composer's `smile` button, from `add-reaction` (the hover toolbar, the add chip, the message's More menu), with + on the keyboard's message (§11.2), and from the custom status editor's emoji button. It anchors to its trigger like any popover and flips when there is no room. For a reaction it is named "Add a reaction"; from the composer, "Choose an emoji"; from the status editor, "Choose a status emoji", where picking sets the button's emoji and closes the picker (it counts in Frequently used like any pick).

**Categories and their order.** The grid shows every category in one scrolling list, in this order, each under its heading; a tab jumps the grid to its heading at once (row 59) and the underline follows the heading in view (row 44). The groups and the order inside each come from the picker data (Emoji 17.0), unchanged.

| # | Tab (§8.4) | Heading | Emoji | Animated |
|---|---|---|---|---|
| 1 | `clock` | Frequently used | Up to 16 | As theirs |
| 2 | `smile` | Smileys and emotion | 250 | 237 |
| 3 | `user` | People | 116 | 3 |
| 4 | `paw` | Animals and nature | 225 | 125 |
| 5 | `food` | Food and drink | 132 | 68 |
| 6 | `car` | Travel and places | 122 | 31 |
| 7 | `ball` | Activities | 118 | 60 |
| 8 | `bulb` | Objects | 267 | 51 |
| 9 | `heart` | Symbols | 260 | 55 |
| 10 | `flag` | Flags | 270 | 4 |

**Which Emoji version.** The build pins Emoji 17.0, the version the pinned Noto font and animations cover, and fails if any sequence in its table has no glyph in the pinned `Noto-COLRv1.ttf`. Emoji newer than the reader's OS font still show as Noto wherever the kit draws them (reactions, jumbo messages, the picker), but inside text they may draw as a box until the OS catches up. The build moves to a newer ordering file only when Noto's font and animations cover that version.

**Search** filters the local list as you type, with no delay and no sway (§9.3). It matches the start of any word of an emoji's CLDR name and keywords, any of its shortcodes (with or without colons) and its emoticons (`:)` finds 🙂); every word typed must match, ignoring case. Results are ranked: an exact shortcode, then a name that starts with the query, then a word of the name, then a keyword or shortcode; within a rank, frequently used first, then the picker's order. They replace the grid under one heading, "Results", and no tab is selected. None: "No emoji match "xyz"." in `small`, `text-muted`, centred in the grid. The result count goes to the live region politely ("12 emoji").

**Shortcodes** are the picker data's (Google's): `:party-popper:`, `:thumbs-up:` and `:+1:`, `:red-heart:`. The first is the one shown in the preview and the reaction tooltip. Common names from other apps (`:tada:`) are CLDR keywords, so search and autocomplete find them. In the composer, `:` opens the emoji menu (§9.3) with the best 8 matches when it starts a word (at the start of a line, or after a space or opening punctuation) and is followed by two characters, the first not a digit, so `10:30` and `http://` never open it. ↑ ↓ move, Enter or Tab inserts the emoji, Esc closes it, and typing the closing `:` of an exact shortcode inserts it at once. Emoticons are never replaced as you type. The app always sends the emoji character, never a shortcode; a status set elsewhere as `:shortcode:` (`identity.set_status` accepts either) is shown as its emoji, or as the text if the shortcode is unknown.

**Frequently used** is the first section, kept in `EmojiPrefs` on this device (catalog `[[local]]`, up to 16 emoji and the skin tone). Each entry keeps a use count and when it was last used; the section is ordered by count, then by the latest use. Picking an emoji (or a variant) counts one use. When the list is full, a new emoji replaces the least used one (the oldest on a tie). When any count reaches 50, every count is halved (rounded up), so old favourites fade. Until the first use it shows 👍 ❤️ 😂 🎉 😮 😢 🙏 👀. The catalog's purpose for `EmojiPrefs` still says "recently used emoji"; K20 changes that catalog line to "frequently used emoji (up to 16, with use counts and last use) and the skin tone" before building it (contract-first).

**Skin tones.**
- Six choices: the default (yellow), then light, medium-light, medium, medium-dark and dark (CLDR's names). The skin-tone button at the footer's end shows ✋ in your tone; it opens a popover of the six (row 60), a radio group. The chosen one has `accent-subtle`, a 2-px `text-primary` ring inside the cell's edge and a `check` at `size-icon-xs` in its lower corner, as a chosen swatch has (§9.2), so it never relies on colour; `ring-focus` when focused. The choices are named "Default skin tone", "Light skin tone" and so on, the chosen one checked.
- The tone you choose applies to all 160 emoji that take one, in the grid, search results and autocomplete. It is stored in `EmojiPrefs` on this device. Emoji showing two people take the same tone for both.
- **One emoji, another variant:** right-click a cell, or press ⌥Enter or Shift+F10 on it. A popover lists every variant the picker data gives (6; 18 with genders; 26 for two people; 36 with directions), in its order. Picking one inserts that variant and counts it in Frequently used; the default tone stays.

**Keyboard** (§11.2's composite widgets):

| Key | In the picker |
|---|---|
| (opening) | Focus goes to the search field |
| Typing | Goes to the search field from anywhere in the picker |
| ↓ from the field | Into the grid, on its first cell (or first result) |
| Enter in the field | Picks the first result when there is a search and a result; otherwise nothing |
| Tab, Shift-Tab | Search field → category tabs → grid → skin-tone button; each is one Tab stop |
| ← → ↑ ↓ in the grid | Move one cell, in reading order across rows and headings; the grid scrolls to keep the cell in view |
| Home, End | First or last cell of the row |
| Page Up, Page Down | By the rows in view |
| ⌘↑, ⌘↓ (Ctrl+Home, Ctrl+End elsewhere) | First or last emoji |
| ← → on the tabs | Select the category and jump the grid to it |
| Enter or Space | Pick and close |
| Shift+Enter | Pick and stay open (several emoji into the composer, or several reactions) |
| ⌥Enter, Shift+F10 | That emoji's variants |
| Esc | Clears the search when it has text; otherwise closes; focus returns to the trigger |

**Where focus goes after a pick that closes the picker.** From the composer: the composer, with the caret after the inserted emoji. From the status editor: its emoji button. For a reaction opened from the keyboard (+, the More menu, the add chip): the message's new or changed chip (§8.8.5). For a reaction opened with the pointer from the hover toolbar: back where focus was before the picker opened (usually the composer). Never a hidden or disabled control: if the trigger has gone (the hover toolbar) or is now disabled (the 20th reaction disables the add chip), the new chip takes focus instead.

**Accessible names** (§11.3):
- The popover is a dialog named "Add a reaction", "Choose an emoji" or "Choose a status emoji". The field is "Search emoji". The tab list is "Categories", each tab named by its heading.
- The grid is a grid named "Emoji". Each heading is a row group named by it. Each cell is a button named by its CLDR name with its tone ("waving hand: medium skin tone") and its position in its group. Shortcodes aren't spoken (a screen reader would read every colon and hyphen); the preview shows them.
- The preview footer is hidden from the tree (the focused cell already says it). The skin-tone button is "Skin tone: medium", with expanded state.

**Custom workspace emoji: none in v2.** The screen inventory and the catalog have none. The server takes any short string that isn't plain ASCII as a reaction (`messaging.add_reaction`: 1 to 16 characters, no spaces or control characters, at least one outside ASCII, else `NOT_AN_EMOJI`) and keeps `c:<id>` for later (docs/02, docs/03). When custom emoji come, they get a tab after Frequently used and are drawn as stills at these sizes; nothing here changes.

#### 8.8.5 Reactions

The chip's anatomy, colours and states are in §9.6 (reactions bar and reaction chip) and §10; its motion is §7.3 rows 51–56 and 61.

**Adding a reaction:**
1. **Open the picker** from the hover toolbar's `add-reaction`, the add chip (last in the bar once a message has reactions), the message's More menu, or + on the keyboard's message.
2. **Pick.** The picker closes at once (row 57). The chip changes at once, before the server answers: a new chip fades in, or an existing one turns "yours" (row 51); the count cross-fades (row 53). The app sends the emoji fully qualified (the picker data's form, with U+FE0F where Unicode gives one), so ❤ and ❤️ never become two chips that look alike.
3. **Pop and burst,** only for your own new reaction (rows 52–54): the emoji grows from 60 % with `spring-lift` and the eight-dot burst plays once. If Noto animates the emoji, it plays once too, inside the growing box. Never for others' reactions, never on replay, never under reduce motion.
4. **If the server refuses,** the chip goes back as it was and a toast says "Couldn't add the reaction. Try again." (or, for `TOO_MANY_REACTIONS`, "Couldn't add the reaction: this message already has 20."). A refused removal is the same the other way: your reaction comes back as it was, with "Couldn't remove the reaction. Try again.".
5. **Picking an emoji you already reacted with** changes nothing and plays nothing (the server takes it twice as once). Pressing your own chip removes your reaction (row 56).
6. **Offline:** adding and removing work as when online, and the command waits in the outbox (catalog `Outbox`) like a queued message, replayed when the connection is back. If it is too old to replay or is refused then, step 4's rollback and toast follow.

**From the keyboard.** On the keyboard's message, → moves into its reactions bar, a toolbar with roving focus (§11.2): ← → move between the chips and the add chip, Home and End jump to the first and last, Enter or Space toggles a chip (adds you, or removes your reaction) or opens the picker from the add chip, and Esc, or ← on the first chip, goes back to the message. A chip reached this way shows its tooltip at once and plays its emoji once (§8.8.3).

**Counts.** `caption`, tabular. Exact up to 999, then "1k", "1.2k", "12k" (one decimal under 10k). Screen readers hear the exact number ("party popper, 1,204, you reacted").

**Who reacted: the tooltip** (§9.9 tooltip timing: after `delay-tooltip` on hover, at once on keyboard focus).
- The first time a chip's tooltip opens, the app asks `messaging.fetch_reactions` for that message and emoji (the first page, 25 people) and keeps the answer until that emoji's count changes.
- `fetch_reactions` gives people's ids, not names (`Reactors {principal_ids, more}`, in id order). The app names them from its people cache, asking the directory for any it lacks; anyone it can't name (someone who has left) is counted in "others". So the people named are the first by id, not the first to react.
- Until the answer arrives: "12 people reacted with :party-popper:". Then it names up to six, you last: "Aiko, Mateo and you reacted with :party-popper:", or "Aiko, Mateo, Kenji, Mei, Sora, Ren and 6 others reacted with :party-popper:".
- The same sentence, with the emoji's CLDR name in place of the shortcode ("Aiko, Mateo and you reacted with party popper"), is the chip's accessible description, fetched when the chip gets keyboard focus as the tooltip is.
- v2 has no full list of who reacted (the inventory has none); `fetch_reactions` pages through everyone when one is added.

**An emoji the build doesn't know.** Another client may react with any string the server takes: an emoji newer than the build's data, a sequence that isn't standard, even a letter such as "é". Such a chip draws the string as text (the OS emoji font, through fallback) at `size-emoji-reaction` as a text size, in the same fixed box, and never animates. Its tooltip quotes the characters where a shortcode would go ("Aiko reacted with "é""), and its accessible name is the characters themselves. It toggles like any chip.

**The limit per message: 20 different emoji** (`messaging.add_reaction`, `TOO_MANY_REACTIONS`; any number of people per emoji). With 20, every way to add a new emoji is disabled and says why, "A message can have up to 20 different reactions.": the add chip and the hover toolbar's `add-reaction` in their tooltips, the More menu's Add reaction as its second line (§9.9), and all three in their accessible descriptions. The disabled add chip stays reachable by ← → in the reactions bar, as a disabled menu item does (§10.3). + on the keyboard's message doesn't open the picker; it announces the same sentence politely. Adding yourself to one of the 20 still works. In a channel where you can't react (`CANNOT_REACT`), there is no add chip or `add-reaction`, others' chips aren't toggles, and your own chip still removes your reaction (removing needs only see).

**Forum votes.** In a forum, a vote is a 👍 on the post's first message (the catalog's forum posts: no separate vote store). Toggling 👍 on that message is voting, and the post card shows the count (§9.8).

#### 8.8.6 Cost

Each moment against §7.4's classes. Numbers are R1's, on an Apple M1, headless, with a 30 fps clock, under heavy machine load (medians are stable; tails are inflated), and each is marked as R1 marks it: **measured**, **computed** (arithmetic on measured data) or **estimated**.

| Moment | §7.4 class | Cost per frame | At once |
|---|---|---|---|
| A clock tick in the message list: each playing emoji steps one sprite-sheet cell. Each `AnimatedEmoji` is its own leaf view, but a notify re-renders the view and every view above it (R1), so the row holding it and the list's frame re-render, with the other rows reused from their cache (K7) | **Row**, counted as one Row animation per tick however many emoji it steps | 0.62–0.68 ms with ten cached rows notified (measured); of that, the emoji's own share is 0.0–0.2 ms for 50 changing every tick (computed: each mode minus the static baseline) | `emoji-max-playing` (8) emoji, in one Row place |
| A clock tick in the picker (the preview) | Leaf (the popover is its own overlay view) | One emoji | One |
| The pop (row 52) | Row, as in §7.3 | A spring on one box | Counts against the Row limit (4) |
| The burst (row 54) | Leaf | About 24 frames | Counts against the Leaf limit (8); emoji never take its place |
| Hover starts or stops a loop | None (the hover redraw, row 39) | n/a | n/a |
| First upload of a sprite sheet to GPUI's atlas (main thread) | Counted in the frame's 8 ms | 0.1 ms a sheet at 32 px, about 0.9 ms at 96 px (computed: opening the window with sheets minus the static baseline) | At most 2 new sheets a frame (estimated from 0.9 ms a 96 px sheet); others show the still until theirs lands |
| Stills: the grid's and menus' `Noto-COLRv1.ttf` glyphs, and rest frames | Rasterised on a background thread; the upload is counted in the frame's 8 ms | Not measured. A still is one cell, far smaller than a 32 px sheet of about 70 cells (0.1 ms, computed); K20 measures the time per still | Visible rows first, then the rest as the grid scrolls; a cap of new stills per frame that K20 sets from its measurement. A cell stays empty until its still lands, with no fade |
| Rasterising (Lottie parse, frames, rest frames) | Background thread | Parse 1.6–2.0 ms, frames about 4 ms at 32 px and 11 ms at 96 px per emoji (measured) | Deduped while in flight |

**Fifty animated emoji on screen** (ten messages with five reactions each, R1's bench) stay within budget, with room to spare:
- **Only 8 can play.** The other 42 are stills: one cell each, painted only when their row repaints, at no cost per tick.
- **Even with no cap,** all 50 changing frame every tick in one flat view measured **0.80 ms** median per tick (p90 0.92, p99 1.20) with sheets at 32 → 16 px, and **0.65 ms** (p99 0.97) at 96 → 48 px. Every tick is under the Row budget (2 ms), even at p99, and far under the 8 ms frame.
- **What a tick costs is the views it re-renders, not the emoji.** Notifying ten cached rows measured 0.62–0.68 ms. So the clock notifies only the views holding playing emoji, the rows around them must be cached views (K7), and it must never notify the message list itself (that would make every tick Region) or the window. Thinner leaf views might cost less again (estimated, not measured; `bench-emoji` checks it).
- **Sheets, not frames.** Separate 96 px frames for 50 emoji came to 107 MB, over GPUI's 64 MB budget for inactive atlas tiles, and were re-uploaded every tick (1.30 ms median, twice the sheets' cost). Sheets are painted every tick, so they stay active and never churn.
- **Memory:** a sheet is about 305 KB at 32 px and 2.7 MB at 96 px (measured). Up to 8 sheets are in use at once (while 8 play, about 3 MB for reactions or 22 MB for jumbo emoji); the LRU keeps others cached, up to 32 MB for each size, so replaying a recent emoji needs no new raster. Stills are one cell each (about 5 KB at 36 px).
- **Not GPUI's `img()`:** it decodes Noto's 512 px files at full size (62 MB each, measured) and re-renders its view at the display's rate (60–120 Hz), not 30.

#### 8.8.7 What the kit builds (K20)

The spike's write-up, [docs/design/spikes/r1-animated-emoji.md](design/spikes/r1-animated-emoji.md), has the measured details. K20 follows its "What the kit must build" list with this section's policy, which replaces three of its points: the static path (its item 4) is the OS emoji font for text and `Noto-COLRv1.ttf` glyphs drawn with `vello_cpu` for stills (rest frames where an emoji can play), not the Noto Color Emoji font; composer suggestions are stills and never animate; and `PlayMode` has no `Loop(n)` (hover loops are bounded by `emoji-hover-max`, keyboard focus plays once).

1. **The asset build** (an `xtask` step, run once and committed with the pinned sources of §8.8.1): fetch the 881 Lottie files once into a committed, gzipped snapshot with its manifest (URL, fetch date and SHA-256 for each) and the licence statement; keep `Noto-COLRv1.ttf`; trim the picker data and CLDR names into one compact table (sequence → group, order, name, keywords, shortcodes, emoticons, tone variants, animation index), failing if a sequence has no glyph in the pinned font; pick each animation's rest frame; print the counts per group (§8.8.3, §8.8.4); write the four notices, with any copyright or credit lines the sources carry.
2. **`EmojiAssets`:** rasterise on the background executor with `velato` (no default features) and `vello_cpu` (features chosen explicitly, `text` for the stills) into one sheet per emoji and device size, with a 1–2 px gutter per cell and the BGRA swap. In-flight dedupe, an LRU budget of 32 MB per size, `window.drop_image` on eviction, at most 2 new sheets uploaded a frame, and a cap on new stills a frame. Stills come from the same rasteriser.
3. **`EmojiClock`** (a global): one timer at `emoji-fps`; runs only while an emoji is playing and visible, the window is visible and focused, and neither reduce motion nor the Animate emoji switch says no; enforces `emoji-max-playing` per window with §8.8.3's priority (a newcomer under the pointer, the keyboard's, or your own reaction takes the place of the oldest play from someone else's action) and `emoji-hover-max`; each tick notifies only the views registered in the last paint; on a pause, a play cut off, or reduce motion turning on, paints the emoji affected at their rest frames.
4. **`AnimatedEmoji`** (an element in its own leaf view): a fixed box at a size token; draws the still (rest frame) or the current cell with `paint_image`; `PlayMode::{Once, WhileHovered}`; playback state owned by the caller and keyed by message and emoji; registers only when its bounds meet the content mask.
5. **The picker** (§9.9 frame, §8.8.4 behaviour): the search index, Frequently used and the tone in `EmojiPrefs`, the variants popover, the keyboard, focus after a pick and accessible names. Also the composer's emoji menu rows, the reactions bar's keyboard route and the chip for an emoji the build doesn't know (§8.8.5).
6. **Tests and checks:** a tick re-renders only the registered views and their ancestors, never a sibling row (render count, cached rows reused); reduce motion and the switch start no timer and show the rest frame; pausing while hovered (the window losing focus), reduce motion turned on mid-play and a play cut off at the cap each leave the rest frame, never a frame from the middle; clipped or scrolled-off emoji don't register; a ninth emoji shows its still, or takes the oldest place by §8.8.3's priority; a hover loop starts no cycle after `emoji-hover-max`; a row that scrolls back doesn't replay; search ranking, shortcodes, emoticons and tone variants; the picker's keyboard map and accessibility snapshot; `bench-emoji`, judged against the Row budget (≤ 2 ms a tick) with 8 playing and 50 visible, and at ≤ 1 ms for the emoji's own share (R1's rule); a Gallery page with every size at both densities, the stills beside Noto's PNGs, and §3.4's test line.

## 9. Component anatomy

Every component of the v2 kit, by family. Each entry gives its parts and the tokens of each part; the line under it gives its **elevation** (§4.1), **density** (§6), **motion** (§7.3 row numbers and §8.6 icon moments) and **icons** (§8.4). The states every interactive component shares (hover, pressed, focus, disabled and the rest) are in §10; an entry lists a state only where it differs. The kit task that builds each family is in its heading (the K lane in `docs/CLIENT-WORKLIST.md`).

### 9.0 Rules for every component

- **Tokens only.** Every size, space, radius, colour, shadow and duration below is a token from §2–§8. A value the kit lacks becomes a token first (kit rule 1).
- **Sizes, not density.** A component that comes in sizes takes one `Size` (Default or Small, K2). Density changes only the **D** tokens, through the theme (§6); no component has a compact flag of its own.
- **High contrast is applied once.** Entries name the light and dark tokens. In both high-contrast themes every raised edge turns `border-strong`, levels 3 and 4 gain the outer outline, and no shadow or rim is drawn (§4.1). The kit's surface builder does this, so no component repeats it.
- **Text.** Buttons, badges, timestamps and error or status messages never truncate (§3.5). Everything else truncates by §3.5's rules, and the full text stays the accessible name and shows in a tooltip.
- **Targets.** Every pointer target is at least 24 × 24 (§4). A smaller drawing (a chip's ×, a presence badge, a section's chevron) belongs to a larger target or gets an invisible 24 × 24 hit area centred on it.
- **Concentric corners and per-corner radii** follow §4 wherever a child sits within 8 px of its container's edge.
- **Copied, not borrowed** (ADR 024, amended 2026-12-09). Kizuna doesn't depend on gpui-component. The slider, date and time picker, table, chart, colour picker and code highlighter are kit components like any other. Where gpui-base already has the behaviour (the calendar's date logic, the slider, tree, time field and colour picker), the kit copies it into `ui-kit/src/vendored/` under its Apache-2.0 notice and fixes what R2 found missing. The data table is built on our virtual list (K21). Their entries end with **Wrapper sets:**, read as what our component must do to look and behave like the rest of the kit.
- **Coming soon.** A feature whose server part isn't built yet is shown in place, never hidden: disabled (§10), with a neutral "Coming soon" tag (9.7) after its label and a tooltip saying what it will do.
- **Motion** comes only from §7.3 and §8.6. A component animates only where its entry names a row.
- **Every component** joins the kit with a Gallery page (every state, in all four themes, at both densities), an accessibility test, shots and a registry entry (kit rule 2).

### 9.1 Actions (K12)

#### Button

| Part | Tokens |
|---|---|
| Box | Height `size-control` (Default) or `size-control-sm` (Small). Side padding `space-button-x` (Default) or `space-3` (Small). `radius-sm`. A 1-px edge in every style, so a style change never changes the size |
| Label | `body` at weight 600 (§3.2). Never truncates or wraps: the button sizes to its label |
| Icon (optional, before or after the label) | `size-icon-md`, `space-2` from the label, in the label's colour |
| Spinner (loading) | `loader` at `size-icon-md`, centred where the label was |

| Style | Fill | Edge | Label and icon | Shadow | Hover | Pressed | Use |
|---|---|---|---|---|---|---|---|
| **Primary** | `accent-solid` | `accent-solid` | `text-on-accent` | `shadow-button` | Fill and edge `accent-solid-hover` | As hover; `shadow-pressed` | The one main action of a screen, dialog or card. At most one per view |
| **Secondary** | `bg-raised` | `border-strong` | `text-primary` | `shadow-button` | `bg-hover` layer | `bg-pressed` layer; `shadow-pressed` | Every other action beside a primary, and actions that stand alone in content. Washi's paper button |
| **Soft** | `bg-control` | none (transparent) | `text-primary` | none | `bg-pressed` | `bg-pressed` with `bg-hover` over it | Small actions inside a toned or raised surface: banners, toasts, callouts, cards, the composer's context bar, "Try again" under a failed message |
| **Ghost** | none | none | `text-secondary` | none | `bg-hover` layer; label `text-primary` | `bg-pressed` layer | Text actions in headers, toolbars and footers where a filled button would be loud |
| **Danger** | `danger-solid` | `danger-solid` | `text-on-danger` | `shadow-button` | Fill and edge `danger-solid-hover` | As hover; `shadow-pressed` | Only the confirming button of an irreversible action, usually in an alert dialog ("Delete channel") |

- **Toggle button** (`aria-pressed`, such as a pane's button in the header): a ghost or secondary button; while on, its fill is `bg-selected` and its label and icon `accent-text`.
- **Joined buttons** in a group share their inner edges and round only their outer corners (§4).
- **Loading:** the label stays laid out but invisible, so the width holds. The button is busy (announced), keeps focus and ignores presses at once; the spinner appears only after `delay-pending`, so quick actions never flash it.
- **No movement.** Pressing never moves the button (v1 sank 1 px); the shadow flattens and the fill deepens instead (§4.1).

Elevation: primary, secondary and danger rest at `shadow-button`; soft and ghost have none. Density: `size-control`, `size-control-sm` and `space-button-x` are **D**. Motion: rows 39–41; `loader` row 63. Icons: any §8.4 glyph; `loader`.

#### Icon button

| Part | Tokens |
|---|---|
| Box | Square: `size-icon-button` (headers, panes, toasts, dialogs), `size-control-sm` (composer tools), `size-tool` (floating and selection toolbars). `radius-sm`. No fill or edge at rest |
| Icon | `size-icon-control` in `size-icon-button` and `size-control-sm` boxes; `size-icon-md` in `size-tool` boxes. `text-muted` at rest, `text-primary` on hover (§8.3) |
| Tooltip | Always: the button's name and its shortcut (9.9) |

- **Toggle on** (the open pane's button, pinned, saved): fill `bg-selected`, icon `accent-text`, and the filled glyph where §8.1 allows (`pin-filled`, `bookmark-filled`).
- **Send** is the one filled icon button: a primary button (fill `accent-solid`, icon `text-on-accent`, `shadow-button`), square at `size-control-sm`, `radius-sm`, `send` at `size-icon-control`.

Elevation: none (send: `shadow-button`). Density: the box and `size-icon-control` are **D**. Motion: rows 39–41; §8.6 `send`, `bell`, `copy`, `pin` and `bookmark`. Icons: per use.

#### Link

| Part | Tokens |
|---|---|
| Text | The surrounding type role. **Accent link:** `accent-text`. **Plain link** (an author's name, a reply quote, a thread summary's time): the surrounding text colour |
| Underline | 1 px. Links inside message text and paragraphs are always underlined, so they never rely on colour alone (WCAG 1.4.1). Links that stand alone (a "View full profile" line) underline on hover and while pressed |
| External mark | `external-link` at `size-icon-sm` after the text, when the link opens the browser |
| Focus gutter | `space-1` of padding round the text, given back by a negative margin, so `ring-focus` never touches the glyphs (v1, as built) |

Pressed: a `bg-pressed` layer behind the text, `radius-xs`. No visited colour. Elevation: none. Density: none. Motion: rows 39–41. Icons: `external-link`.

#### Hover toolbar (on a message) and floating toolbar

| Part | Tokens |
|---|---|
| Surface | `bg-raised`, 1-px `border-strong`, `radius-lg`, `shadow-2`, padding `space-0-5` |
| Tools | Icon buttons at `size-tool`, `space-0-5` apart, `radius-sm`, icons `size-icon-md` in `text-muted` |
| Place (hover toolbar) | Over the message plate's top edge, centred on it, its right edge `space-4` in from the plate's right edge |

- **Hover toolbar tools,** in order: `add-reaction`, `reply`, `threads`, `pencil` (your own messages), `dots` (more).
- It appears at once when the row is hovered or is the keyboard's place (§7 row 39: hover is instant), and goes at once.
- Its tools are not Tab stops: the keyboard uses the message's shortcuts (+ react, R reply, T thread, E edit, Enter for the actions menu), which their tooltips name (v1, as built).

Elevation: level 2. Density: none (`size-tool` is fixed). Motion: rows 39–41. Icons: `add-reaction`, `reply`, `threads`, `pencil`, `dots`.

#### Action bar

The foot of a pane, page or sheet: a 1-px `border-subtle` rule above, padding `space-3` × `space-4`, optional text on the left (`small`, `text-muted`), then buttons right-aligned `space-2` apart. It wraps when narrow. Elevation: none. Motion: none.

### 9.2 Choices (K13; select K15; slider and colour picker K21)

#### Checkbox

| Part | Tokens |
|---|---|
| Box | `size-check`, `radius-xs`, 1-px `border-control`, fill `bg-sunken` |
| Checked | Fill and edge `accent-solid`; `check` at `size-icon-xs` in `text-on-accent` |
| Mixed | As checked, with `minus` instead of `check` ("select all" over a partly chosen list; a click turns everything on) |
| Label | `body`, `text-primary`, `space-2` after the box; part of the target. The row is at least 24 tall |
| Hint or error under it | Lined up with the label: indent `size-check` + `space-2` (§5) |

Hover: an unchecked box takes the `bg-hover` layer; a checked one `accent-solid-hover`. Pressed: `bg-pressed`, or `accent-solid-hover`. Elevation: none. Density: `size-check` is **D**. Motion: row 43; §8.6 `check`. Icons: `check`, `minus`.

#### Radio group

| Part | Tokens |
|---|---|
| Circle | `size-check`, `radius-full`, 1-px `border-control`, fill `bg-sunken` |
| Chosen | Fill and edge `accent-solid`; a centred dot of `size-dot` in `text-on-accent` |
| Label | As the checkbox's |
| Group | Options `space-2` apart in a column, or `space-4` apart in a row; the group's label in `small` above, `space-1-5` from the first option |

Hover and pressed as the checkbox. One Tab stop; arrow keys move and choose, wrapping (§11.2). Elevation: none. Density: `size-check` is **D**. Motion: row 43 (the dot grows like the check). Icons: none (the dot is drawn by the kit).

#### Switch

| Part | Tokens |
|---|---|
| Track | `size-switch` (36 × 22), `radius-full`, 1-px edge |
| Knob | 16 px, `radius-full`, 3 px inside the track (§4) |
| Off | Track `bg-sunken` with a `border-control` edge; knob `border-control` |
| On | Track and edge `accent-solid`; knob `text-on-accent` |
| Label | In a setting row, on the left with the switch at the row's end; elsewhere `body` after the switch, `space-2` apart |

Hover: an off track takes the `bg-hover` layer; an on track turns `accent-solid-hover`. A switch is only for a setting that applies at once; anything that waits for a Save is a checkbox. Elevation: none. Density: none (`size-switch` is fixed). Motion: row 42. Icons: none.

#### Segmented control

| Part | Tokens |
|---|---|
| Track | Height `size-control`, fill `bg-control`, `radius-md`, inset `space-0-5` |
| Option | Equal widths, the track's height less the insets, `radius-sm`, padding `space-3`. Label `body` at 600 in `text-secondary`; optional icon `size-icon-md` before it, `space-2` apart |
| Chosen | A `bg-raised` plate under the option with `shadow-button`; label `text-primary` |

Hover on an unchosen option: the `bg-hover` layer. It is a radio group to assistive technology. Used for theme (`sun`, `moon`, `device-desktop`), density and text size (five steps, 90–130 %). Elevation: the plate at `shadow-button`. Density: `size-control` is **D**. Motion: row 44 (the plate moves to the chosen option, `spring-snug`). Icons: per option.

#### Tabs

| Part | Tokens |
|---|---|
| Bar | Height `size-tab`, a 1-px `border-subtle` rule along its bottom across the whole width |
| Tab | Padding `space-3`, tabs `space-1` apart. Label `body` at 600: `text-secondary`, `text-primary` when selected. Optional icon `size-icon-md` or count (`caption`, tabular) |
| Selected bar | 2-px `accent-solid` along the selected tab's bottom edge, as wide as the tab less its padding |

Every tab has the same weight, so selecting one never shifts the others; colour and the bar carry the choice. Hover: label `text-primary` and the `bg-hover` layer (`radius-sm`). One Tab stop; ← → move and select (§11.2). Elevation: none. Density: none (`size-tab` is fixed). Motion: row 44. Icons: per tab.

#### Select

| Part | Tokens |
|---|---|
| Trigger | A secondary button (9.1): height `size-control`, `bg-raised`, 1-px `border-strong`, `shadow-button`, `radius-sm`, padding `space-3` |
| Value | `body` (400, it is data, not an action), `text-primary`, left-aligned, truncates; placeholder `text-muted` |
| Chevron | `chevron` at `size-icon-md`, `text-muted`, at the end, `space-2` from the value |
| List | A menu (9.9) under the trigger, at least as wide as it, the current choice marked with `check` |

Named "Label: value" for screen readers. Elevation: `shadow-button`; the list level 3. Density: `size-control` is **D**. Motion: row 10. Icons: `chevron`, `check`.

#### Slider (borrowed, later)

No v2 screen needs a slider yet: text size is a segmented control. The first is a later call-volume setting.

| Part | Tokens |
|---|---|
| Track | `size-progress` tall, `radius-full`, `bg-control`; the filled part `accent-solid` |
| Thumb | `size-check` round, `bg-raised`, 1-px `border-control`, `shadow-button` |
| Row | Height `size-control`; the value after the track in `caption` (tabular), `text-muted` |

**Wrapper sets:** the colours and sizes above from our theme; `ring-focus` on the thumb; the accessible name and value text ("Volume, 60 %"); keys ← → one step, Page Up and Page Down ten, Home and End the ends; no animation (the thumb follows the pointer and the keys at once). Elevation: the thumb at `shadow-button`. Density: `size-control` and `size-check` are **D**. Motion: none.

#### Swatch and colour picker

A swatch is a 20-px colour disc (`size-icon-lg`) centred in a round 28-px target (`size-tool`). The chosen one has a 2-px `text-primary` ring outside the disc and a `check` at `size-icon-xs` in `text-on-avatar` on it. A row of swatches is a radio group; each is named by its colour ("Moss"). The colours offered are the six person hues, `avatar-1` to `avatar-6` (role colours, slice 10.1). A full colour picker (gpui-base's, copied) replaces the row only if a later slice needs custom colours; **Wrapper sets:** the same six colours as its presets, our popover surface (9.9) and `ring-focus`. Motion: row 43. Icons: `check`.

### 9.3 Text entry (K14; editor K8a and K8b; date picker K21)

#### Form field

| Part | Tokens |
|---|---|
| Label | `small`, `text-primary`. Above the field with `space-1-5` between (dialogs, compact windows), or in the label column (§5) |
| Control | A text field, select, switch, checkbox or radio group |
| Hint | `small`, `text-muted`, `space-1-5` under the control |
| Error | Under the hint: `alert-circle` at `size-icon-sm` and `small` text, both `danger-text`, `space-1-5` apart. It is the field's description and is announced when it appears; once shown, it updates as the person types and clears when the value is fixed (v1, as built) |

#### Text field

| Part | Tokens |
|---|---|
| Box | Height `size-control`, `bg-sunken`, 1-px `border-control`, `radius-sm`, padding `space-3` |
| Text | `body`, `text-primary`; placeholder `text-muted`; numbers in tabular figures when the field holds a number or a time |
| Caret and selection | 2-px caret in `text-primary`; selection `text-selection` (when the field loses focus: `bg-control`) |
| Leading icon (optional) | `size-icon-md`, `text-muted`, `space-2` before the text |
| Trailing (optional) | A clear `x` (an icon button with a 24 × 24 hit area), a unit in `small` `text-muted`, or for secret fields a show or hide toggle (`eye`, `eye-off`) |
| Multi-line | Grows from three lines to its cap, then scrolls inside, keeping the caret in view |

- **Search field:** a text field with a leading `search` icon. When a search has waited on the server longer than `delay-pending`, the icon sways (§8.6 `search`) and "Searching…" goes to the field's live region; it stops when results arrive. It sways in the search overlay, the member list's filter, the DM list's filter, the new-DM picker and the admin members search. Fields that filter only what is already loaded (the emoji picker, the quick switcher's first results) never sway. Esc clears the field, and a second Esc closes what it is in.
- **Copy field:** a read-only text field (§10) holding something to copy (an invite link, a code), followed `space-2` later by a Small secondary button "Copy" with `copy`, which swaps to `check` in `success-text` (§8.6 `copy`) and says "Copied" to the live region. Codes use the `code` role.
- **Rules checklist:** under a field, a list of `small` lines `space-1` apart, each with `check` in `success-text` (met) or `minus` in `text-muted` (not met yet) at `size-icon-sm`, `space-1-5` before the text; it ticks as people type and reads "6 to 8 digits: met" (v1, as built). Used by the username step.

Elevation: none (level 0, sunken). Density: `size-control` is **D**. Motion: rows 39–41; §8.6 `search`, `copy`. Icons: `search`, `x`, `eye`, `eye-off`, `copy`, `check`, `minus`, `alert-circle`.

#### Field trigger

A button drawn as a field, which opens the real one (the search overlay, the quick switcher):

| Part | Tokens |
|---|---|
| Box | `bg-sunken`, 1-px `border-subtle`, `radius-sm`, padding `space-2-5`. Height `size-row-nav` in the sidebar, `size-control-sm` in the title bar (centred, up to `size-field-max` wide), `size-control` in pages |
| Content | `search` at `size-icon-md` in `text-muted`, `space-2` before the placeholder ("Search", `label`, `text-muted`); a key cap at the end ("⌘F", 9.7) |

Hover: edge `border-strong`. Elevation: none. Density: the heights are **D**. Motion: rows 39–41. Icons: `search`.

#### Composer

| Part | Tokens |
|---|---|
| Frame | `bg-raised`, 1-px `border-control`, `radius-lg`, `shadow-2`. `space-composer-edge` from the pane's sides and bottom. Grows with its text to 40 % of the pane (30 % in short windows, §5.1), then scrolls inside |
| Context bar (reply and edit modes) | At the frame's top: `reply` or `pencil` at `size-icon-sm` in `text-muted`; "Replying to **Aiko Tanaka**" or "Editing message" in `small`, `text-secondary` (the name `text-primary`); an `x` icon button (`size-tool`) at the end. Padding `space-1-5` × `space-3`; a 1-px `border-subtle` rule under it |
| Attachment tray | Upload tiles (below) in a wrapping row, `space-2` apart, padding `space-2` × `space-3`, between the context bar and the field |
| Field | The rich editor (below). Padding `space-composer-field`. Text `body` in both densities (only message text in the list changes size, §6). Placeholder "Message #design" in `text-muted` |
| Tool row | Padding `space-1` above, `space-1-5` at the sides and below. Icon buttons at `size-control-sm`, `space-0-5` apart: `plus`; a 1-px `border-subtle` divider `size-icon-md` tall with `space-1` either side; `at`, `smile`, `paperclip`. Then status text, then send at the end |
| Status text | `caption`, `text-muted`, with an icon at `size-icon-sm`. **Slow mode:** `hourglass` and the countdown ("12 s", tabular). **Offline:** `cloud-off` and "Will send when you're back online" |
| Send | The send icon button (9.1). Disabled while the field is empty or slow mode counts down. In edit mode it becomes a Small primary button "Save" with `check`; Esc cancels |

- **Focus:** `ring-focus` and the edge turns `focus-ring`; the shadow stays `shadow-2` (Washi has no glow).
- **Read-only** (you may read the channel but not post): the frame is replaced by a strip with the same edge distances and radius: `bg-sunken`, 1-px `border-subtle`, no shadow, `eye` at `size-icon-md` and "You can read #deploys but not post." in `small`, `text-muted`. It is text, not a Tab stop.

Elevation: level 2. Density: `space-composer-edge`, `space-composer-field`, `size-control-sm` and `size-icon-control` are **D**. Motion: row 24 (the draft clears at once); §8.6 `send`; rows 25–29 belong to the new message. Icons: `plus`, `at`, `smile`, `paperclip`, `send`, `reply`, `pencil`, `x`, `hourglass`, `cloud-off`, `check`, `eye`.

#### Upload tile (in the composer)

| Part | Tokens |
|---|---|
| Tile | `bg-sunken`, 1-px `border-subtle`, `radius-md`, padding `space-2`, `space-2` between its parts |
| Preview | An icon tile (9.7) at `size-control-sm`: `file` or `photo` in `info-text` on `info-bg`; or the image itself, `radius-sm` |
| Name and size | Name in `small`, `text-primary`, middle-truncated (§3.5). Under it "1.2 of 4.8 MB" or "PDF · 2.4 MB" in `caption`, `text-muted` (tabular) |
| Progress | A progress bar (9.8) along the tile's bottom, inset `space-2`, while uploading |
| Remove | An `x` icon button (`size-tool`): cancels an upload or removes the file |
| Failed | `alert-circle` and "Couldn't upload. Try again." in `caption`, `danger-text`; the bar's fill `danger-solid`; "Try again" is a link |

Elevation: none. Density: `size-control-sm` is **D**. Motion: row 46. Icons: `file`, `photo`, `x`, `alert-circle`.

#### Rich text (the editor, and message bodies)

The same rendering in the composer, an edited message and message bodies in the list (9.6). No markdown markers are shown.

| Part | Tokens |
|---|---|
| Bold, italic | Figtree 700; Figtree Italic (§3.2) |
| Strikethrough | 1-px line through the text, in the text's colour |
| Inline code | DM Mono at the `code` role's size (§3.2) on `code-bg`, `radius-xs`, padding `space-1` at the sides |
| Link | `accent-text`, always underlined |
| Mention | A pill: `mention-pill-text` on `mention-pill-bg`, `radius-xs`, padding `space-1` at the sides, the surrounding role at weight 600. It is one atomic piece while editing. Channel links (`#design`) use the same pill |
| Spoiler | Hidden text on a `bg-pressed` fill, `radius-xs`, until clicked; the author always reads it |
| Lists | Markers in `text-secondary` in a `space-6` gutter per level (• ◦ ▪; numbers count per level, tabular) |
| Quote | A 3-px `border-strong` bar, text inset `space-3-5`, in `text-secondary` |
| Code block | As 9.6's code block |
| Input method | Text being composed is underlined (1 px, `text-primary`) |
| Emoji | In text, a glyph of the OS emoji font at the role's size, on its baseline, never taller than the line (§3.1). A message that is only emoji is jumbo (9.6, §8.8.2) |

#### Pickers in the editor

The `/` menu, the mention picker and emoji autocomplete are menus (9.9) anchored at the caret and opening above the composer. Mention rows: `size-avatar-20`, the name in `label`, the username in `small` `text-muted`. Emoji rows (after `:` and two characters, §8.8.4): the emoji at `size-emoji-menu` (still), its shortcode in `label`, its name in `small` `text-muted`. Command rows: an icon, the command in `label`, its description in `small` `text-muted`. Group headings in `caption`, `text-muted`. Motion: row 10. Icons: per command; `at`, `smile`.

#### Selection toolbar

| Part | Tokens |
|---|---|
| Surface | `bg-overlay`, 1-px `border-strong`, `radius-lg`, `shadow-3`, padding `space-1` |
| Tools | `size-tool` buttons, `space-0-5` apart, `radius-sm`; glyphs drawn in their own style (**B**, *I*, ~~S~~, `mono`) and `link` for a link. A format that is on: `bg-selected` and `accent-text` |
| Place | `space-1` above the selection, below it when there is no room |

Reachable by keyboard as v1 built it (K8b). Elevation: level 3. Motion: row 10, fade only (it doesn't move). Icons: `link`.

#### Block handle

⠿ (a character, not an icon) in `small`, `text-muted`, in a `space-6` gutter left of the rich editor's text, one line tall. `bg-hover` on hover and an open-hand cursor. While dragging, a 2-px `accent-solid` drop line shows where the block lands (§4). Blocks also move by keyboard (v1, as built). Motion: rows 64–67.

#### Link dialog

A popover (9.9) opened by ⌘⇧U: the address field, an error line in `small` `danger-text`, then "Remove link" (ghost, label `danger-text`) and "Apply" (primary), right-aligned `space-2` apart. Motion: row 9. Icons: `link`.

#### Date and time picker (borrowed)

| Part | Tokens |
|---|---|
| Trigger | A text field (above) holding the date in the person's locale, tabular figures, with `calendar` as its trailing icon button |
| Popup | A popover surface (9.9): `bg-overlay`, `radius-lg`, `shadow-3`, padding `space-3` |
| Month header | Month and year in `heading`; `chevron-left` and `chevron-right` icon buttons (`size-tool`) |
| Weekdays | `caption`, `text-muted` |
| Day cell | Square, `size-row-menu`, `radius-full`; the day in `small`, tabular, `text-primary`; days outside the month `text-muted` |
| Today | 1-px `accent-border` ring, day in `accent-text` |
| Chosen | `accent-solid` with `text-on-accent` |
| Unavailable | `text-disabled` |
| Time field | Hour and minute segments in a text field, `body`, tabular |

Hover: `bg-hover` on a day. **Wrapper sets:** the colours, radii, sizes and fonts above from our theme; our popover placement, `Presence` and focus return (K6); `ring-focus` on the focused day; the first weekday and formats from the locale; accessible names ("Choose a date, 12 December 2026") and the grid's arrow, Page and Home/End keys; no animation except the popup's (a month change is instant). Used by the DND schedule, member timeouts, consent expiry, legal holds, eDiscovery ranges and, later, scheduled messages. Elevation: level 3. Density: `size-control` and `size-row-menu` are **D**. Motion: row 9. Icons: `calendar`, `chevron-left`, `chevron-right`.

### 9.4 Rows and lists (K17; table K21)

#### List item

One component for every row of a list, list box, tree or navigation (v1's `list_item`), in four kinds:

| Kind | Height | Padding at the sides | Leading | Text | Radius | Used by |
|---|---|---|---|---|---|---|
| **Nav** | `size-row-nav` | `space-row-x` | Icon `size-icon-md`, or avatar `size-avatar-row`; `space-row-icon` to the text | `label` | `radius-sm` | The sidebar, settings navigation, the sidebar's shortcuts |
| **Menu** | `size-row-menu` | `space-row-x` | Icon `size-icon-md`; `space-row-icon` to the text | `label` | `radius-sm` | Menus, list boxes, pickers |
| **Line** | `size-row-line` | `space-row-x` | Avatar `size-avatar-row` or icon `size-icon-md`; `space-row-icon` to the text | `label`, then optional detail in `small` `text-muted` on the same line | `radius-sm` | Members, people, the DM list, search's people results, the quick switcher, the server picker |
| **Tall** | Its content, with `space-2` above and below | `space-3` | Avatar `size-avatar-32` or an icon tile (9.7) | `label` over `small` `text-muted`, at most two lines | `radius-md` | The inbox, the threads inbox, sessions, agent activity, approvals |

| Part | Tokens |
|---|---|
| End slot | A count badge, unread dot, `bell-off`, a time (`caption`, `text-muted`) or row actions (icon buttons, shown on hover and when the row has focus). Right-aligned, so a weight change in the label never moves it |
| Gaps | Nav rows `space-row-gap` apart; menu, line and tall rows touch |
| Text colour | Nav rows rest in `text-secondary`; the others in `text-primary`. Icons take their text's colour (§8.3) |

Row states (§10): hover `bg-hover` (nav text turns `text-primary`); pressed `bg-pressed`; selected `bg-selected` with `text-primary`; **current** (the keyboard's row while focus stays in a field, as in a list box or the quick switcher) `bg-hover`; nav rows only: unread `text-primary` at 700 and selected at 600 (§3.2), dimmed (muted channels, offline people) `text-muted`. Selected and current are separate states and never look alike (v1, as built). Elevation: none. Density: the heights, `space-row-x`, `space-row-icon`, `space-row-gap` and `size-avatar-row` are **D**. Motion: rows 39–41, 47–49, 64–67. Icons: per row.

**Compact sidebar rows.** Compact density keeps `label` (14.5 / 20) in a 26-px row: 3 px above and below the line, a 16-px icon with 5 px either side, a 20-px avatar with 3, and an 18-px badge with 4. Everything fits on whole pixels, and a larger text size grows the row (rows have minimum heights, §4). No compact text role is needed.

#### Section header

| Part | Tokens |
|---|---|
| Row | 24 tall (`caption`'s 16-px line with `space-1` above and below), padding `space-row-x`, `space-section` above it, `space-0-5` below |
| Chevron | `chevron` at `size-icon-xs`, turned to `icon-turn` while collapsed (§8.6); `space-1` before the label |
| Label | `caption`, `text-muted`; on hover the label and chevron turn `text-secondary` |
| Add (optional) | A `plus` icon button at `size-icon-sm` with a 24 × 24 hit area at the end, shown on hover and focus ("Create a channel in Product") |

The header is a button with an expanded state; collapsed categories are saved (and synced). A **group label** (the member list's "Admins, 3") is the same row with no chevron and no button. Elevation: none. Density: `space-row-x` and `space-section` are **D**. Motion: row 45; §8.6 `chevron`. Icons: `chevron`, `plus`.

#### Side navigation (settings)

A column `layout-sidebar` wide on `bg-sidebar`, with a 1-px `border-subtle` edge on its right and padding `space-sidebar-inset`: a "Back" nav row first (`chevron-left`, Esc), then nav rows under group labels. The selected page is a selected nav row. Elevation: none. Density: as nav rows. Icons: `chevron-left`, and an icon per page (`user`, `device-desktop`, `bell`, `sun`, `accessible`, `keyboard`, `shield`; admin: `settings`, `shield`, `lock`, `users`, `mail`, `ban`, `history`, `clock`, `download`, `plug`, `robot`).

#### Setting row

| Part | Tokens |
|---|---|
| Row | Padding `space-3` × `space-4`, at least `size-control` tall inside; rows in a panel (9.8) are split by 1-px `border-subtle` rules |
| Text | The setting's name in `body`, `text-primary`; a line about it under it in `small`, `text-muted` |
| Control | At the row's end (a switch, select, segmented control or button), top-aligned with the name's line. In the label-column layouts of §5 the text takes the label column; in compact windows the control drops under the text |
| Locked | When a policy or a role decides it: the control disabled, then `lock` at `size-icon-sm` and "Set by your admin" in `small`, `text-muted` |

Elevation: none (inside a level-1 panel). Density: `size-control` is **D**. Icons: `lock`.

#### Expandable row

A tall row with `chevron` at its end, turned while collapsed (§8.6). Expanded, its details show under it in a well (9.8) inset `space-row-x`. It is a button with an expanded state. Used by the audit log, agent activity and the launch screen's details. Motion: row 45; §8.6 `chevron`. Icons: `chevron`, `chevron-up` (the launch screen's "Fewer details").

#### Table (borrowed)

| Part | Tokens |
|---|---|
| Container | A panel (9.8), or the full pane for long tables |
| Header row | `size-row-line` tall, `caption` in `text-muted`, a 1-px `border-subtle` rule under it; stays on top while the body scrolls |
| Sort | `sort` at `size-icon-sm` after a sortable column's name: `text-muted`, `text-primary` on the sorted column; the header says "sorted ascending" |
| Body row | `size-row-table` tall, split by 1-px `border-subtle` rules; cell padding `space-3` |
| Cells | Text `small`, `text-primary`; numbers and dates `caption`, tabular, right-aligned; a person as an avatar at `size-avatar-row` and the name in `label` |
| Row actions | A `dots` icon button in the last column |
| Resize handle | Shows a 1-px `border-strong` line on hover, `focus-ring` while dragged |

Hover: `bg-hover`; selected: `bg-selected`. **Wrapper sets:** the colours, rules, fonts (Figtree roles, tabular figures) and row heights above; our scrollbar's look (9.5) where the widget lets us; `ring-focus` on the focused cell; AccessKit names for the table, its columns and cells and the sort state; grid keys (arrows, Home/End, Page Up/Down); no animation. G1 measures it with 100,000 rows. Used by the audit log, workspace members, bans and timeouts, invites and legal holds. Elevation: inside a level-1 panel. Density: none (`size-row-table` is fixed). Motion: rows 39–41. Icons: `sort`, `dots`.

#### Permission matrix (grid of cells)

Roles across the top (`caption`, `text-muted`), permissions down the side (`small`, `text-primary`), each cell a checkbox filling a `size-row-table` cell. The grid is one Tab stop; its cursor cell shows `bg-hover` and `ring-focus`, and Space toggles it (v1, as built). A column you may not change carries `lock` in its header. Icons: `lock`, `check`.

#### Reordering

Rail tiles, sidebar channels and categories, pins and role hierarchy rows reorder by dragging (§7.3 rows 64–67). Every one also has "Move up" and "Move down" in its menu, so no reorder needs a drag (WCAG 2.5.7). On the rail, ⌥⇧↑ and ⌥⇧↓ move the focused tile too (v1, as built); elsewhere those keys keep their app-wide meaning (previous or next unread).

### 9.5 Shell (K9; rail tile K17 and K18)

#### Title bar

A band `layout-titlebar` tall across the window on `bg-rail`, with a 1-px `border-subtle` rule under it. On macOS the native traffic lights sit at its left. A field trigger (9.3) for search is centred in it. Elevation: none. Density: none.

#### Workspace rail

| Part | Tokens |
|---|---|
| Rail | `layout-rail` wide, `bg-rail`; tiles centred, `space-3` from the top, `space-rail-gap` apart |
| Tile | `size-rail-tile`, `radius-full`: the workspace's picture, or two initials in Figtree 700 at a third of the tile in `text-on-avatar` on the workspace's colour (`avatar-1` to `avatar-6`, by a stable hash of its ID) |
| Selected | A tile of initials turns `accent-solid` with `text-on-accent` (§8.3); a picture stays as it is. In both, the active pill |
| Active pill | A 4-px `accent-solid` bar on the rail's left edge, 62 % of the tile tall, right corners rounded (§5) |
| Unread pill | The same bar, 8 px tall, in `unread-dot` |
| Mention badge | A count badge (9.7) over the tile's bottom-right corner, with a 3-px ring in `bg-rail` |
| Direct messages tile | At the top: `dm` at `size-icon-lg` in `text-secondary` on no fill, with a 1-px `border-strong` edge; a count badge for unread DMs |
| Separator | A 1-px `border-strong` line half a tile wide, `space-0-5` above and below |
| Add tile | No fill, a 1-px dashed `border-strong` edge (§4), `plus` at `size-icon-lg` in `text-secondary` |
| Discover tile | As the DM tile, with `compass` |

Hover: the `bg-hover` layer on the tile, and a tooltip to its right with the workspace's name and unread state. Focus: `ring-focus` inside the tile. One Tab stop with roving focus (↑ ↓). Dropping a reordered tile shows no tint (a tile is already filled); the gap and the tile's new place are the feedback. Elevation: none. Density: `layout-rail`, `size-rail-tile` and `space-rail-gap` are **D**. Motion: row 19 (switching is instant), rows 47–49, 64–67. Icons: `dm`, `plus`, `compass`.

#### Sidebar

| Part | Tokens |
|---|---|
| Column | `layout-sidebar` wide (220–360), `bg-sidebar`; its right edge is the splitter |
| Header | `layout-header` tall, padding `space-4`, a 1-px `border-subtle` rule under it. The workspace's name in `title` (Fraunces, or Figtree 700 when the name has characters Fraunces lacks, §3.1), truncated; `chevron` at `size-icon-md` in `text-muted` after it. The whole header is a menu button for the workspace menu (9.9) |
| Search | A field trigger at `size-row-nav`, inset `space-sidebar-inset`, `space-2` above the shortcuts |
| Shortcuts | Nav rows: `inbox` Inbox, with its count at the end (`caption`, `text-muted`, tabular); `threads` Threads; `bookmark` Saved |
| Sections | A section header (9.4) per category, then "Direct messages" |
| Channel rows | Nav rows; `hash` (a text channel), `forum` (a forum channel) or `lock` (private); states below |
| DM rows | Nav rows with the person's avatar at `size-avatar-row` and presence (its ring takes the row's current fill); a group DM shows a stack of two faces |
| Account strip | At the foot, a 1-px `border-subtle` rule above it, padding `space-2-5` × `space-3-5`: your avatar (`size-avatar-32`, with presence) and, `space-2-5` later, your name in `label` at 600 over your status in `small`, `text-muted`. It is an avatar button that opens the presence picker (9.9). When the sidebar is collapsed, your avatar moves to the foot of the rail |

Inset: rows sit `space-sidebar-inset` from the column's edges. Elevation: none (level 3 with `bg-overlay` and `shadow-3` when it opens over the main pane in a compact window, §5.1). Density: `layout-sidebar`, `layout-header`, `space-sidebar-inset` and the row tokens are **D**. Motion: rows 3–4, 18, 45, 47–49, 64–67; §8.6 `inbox`, `chevron`. Icons: `inbox`, `threads`, `bookmark`, `hash`, `forum`, `lock`, `bell-off`, `chevron`, `search`, `plus`.

**Channel row states**

| State | Fill | Label | Icon | End slot |
|---|---|---|---|---|
| Read | none | `text-secondary`, 400 | `text-secondary` | none |
| Unread | none | `text-primary`, 700 | `text-primary` | none: the weight is the mark (§2.3) |
| Mentioned | none | `text-primary`, 700 | `text-primary` | A count badge |
| Selected | `bg-selected` | `text-primary`, 600 | `text-primary` | A badge if any |
| Muted | none | `text-muted`, 400 | `text-muted` | `bell-off` at `size-icon-sm`; a badge only if you were mentioned |
| Forum | as above | as above | `forum` instead of `hash` | as above |
| Private | as above | as above | `lock` instead of `hash` | as above |

**The bell and the inbox (§8.6).** The `bell` icon appears in two places only: the channel header's notification button and the "Notifications" item of a channel row's menu. A muted row shows `bell-off` at its end and never a bell. When you turn a channel's notifications back on, the bell swings only in that channel's header, and only if the header is on screen; the menu closes at once and doesn't animate. A new mention of you, or a reply to you, dips the **Inbox** shortcut's `inbox` icon; the icon is its own `IconMoment` view (§8.7), so the sidebar stays cached, and the count after it cross-fades (row 49).

#### Pane header (and the channel header)

| Part | Tokens |
|---|---|
| Bar | `layout-header` tall (always the compact 44 in short windows, §5.1), padding `space-5` on the left and `space-3` on the right, a 1-px `border-subtle` rule under it |
| Leading (optional) | A back button (`chevron-left` icon button), or the pane's icon at `size-icon-control` in `text-muted`, `space-2` before the title |
| Title | `title` when it names a place (a channel, a workspace, a settings page); `heading` when it names a pane ("Thread", "Members", "Pinned messages", "Files", "Details"). Truncates |
| Count (optional) | `small`, `text-muted`, `space-2` after the title; heard with it ("Members, 14") |
| Subtitle (optional) | `small`, `text-muted`, after a 1-px `border-subtle` divider with `space-2-5` on its left: a channel's topic, or "#design" for a thread. Truncates; the full text is in its tooltip and the channel's details |
| Actions | Icon buttons at the end, `space-0-5` apart; in the right panel, `x` (close) is last |

**The channel header** is a pane header with: `hash`, `forum` or `lock` before the name (`title`); the topic as its subtitle; then the actions:
- **Members:** a ghost button holding three faces (`size-avatar-20`, a stack, 9.7) and the count in `caption` (`text-secondary`, tabular), named "Members, 12".
- **Pins:** `pin`, a toggle for the pins pane.
- **Notifications:** `bell` (`bell-off` while muted), opening the level menu; it swings on unmute (§8.6).
- **Call:** `phone`, disabled, "Coming soon" in its tooltip.
- **Details:** `info-circle`, a toggle for the details pane (⌘.).

A toggle that is on is `bg-selected` with its icon in `accent-text`. Elevation: none. Density: `layout-header`, `size-icon-button` and `size-icon-control` are **D**. Motion: row 18; §8.6 `bell`. Icons: `hash`, `forum`, `lock`, `pin`, `bell`, `bell-off`, `phone`, `info-circle`, `x`, `chevron-left`.

#### Right panel

`layout-panel` wide (320–520). Beside the main pane it is `bg-app` with the splitter on its left edge; over the main pane (medium and compact windows) it is level 3: `bg-overlay`, `shadow-3`. It holds a pane header and one of the thread, members, details, pins, files or full profile. Motion: rows 1–3. Density: none.

#### Splitter

A 1-px `border-subtle` line with an 8-px grab area (`space-2`) and the resize cursor; `border-strong` on hover; 2-px `focus-ring` while focused or dragged. It is a focusable separator with its value (keys in §5). Dragging follows the pointer with no animation (row 4). Motion: rows 1–4.

#### Scrollbar

| Part | Tokens |
|---|---|
| Track | `space-3` wide along the right edge (the bottom edge for sideways scrolling); no fill |
| Thumb | `size-scrollbar` wide (6, 8 while hovered or dragged), `space-0-5` in from the edge, `radius-full`, at least `space-8` long, sized to how much is visible. `border-strong` at rest; `text-muted` while hovered or dragged |

It shows only while the content overflows, and has no fade. Drag the thumb, press the track to jump, or use the wheel over it. Pointer-only: keyboard and screen-reader users scroll by moving focus (v1, as built). Elevation: none. Density: none. Motion: none.

#### Status bar

| Part | Tokens |
|---|---|
| Bar | Along the window's bottom, `layout-statusbar` tall (`caption`'s 16-px line with `space-1` above and below), `bg-rail`, a 1-px `border-subtle` rule above, padding `space-3` at the sides; items `space-4` apart |
| Item | An icon at `size-icon-sm` and words in `caption`, `text-muted`, `space-1` apart |
| Connection | A status dot (9.7): `success-solid` "Connected", `warning-solid` "Reconnecting…", `danger-solid` with `wifi-off` "Offline" |
| Round trip | `activity` and "42 ms" (tabular) |
| Sync | `refresh` and "Synced" at rest; `loader` and "Syncing…" while syncing, after `delay-pending` |
| Slow down | `hourglass` and "Slow down" in `warning-text`, while the server is limiting you |

It is a `Status` region: changes are announced politely. Elevation: none. Density: none. Motion: row 63 (`loader`). Icons: `wifi-off`, `activity`, `refresh`, `loader`, `hourglass`.

#### Connection banner

A banner (9.8) under the title bar, across the main area, at most 40 tall (§7 row 14): the warning colours, `wifi-off`, "You're offline. Messages will send when you're back." and a Small soft button "Reconnect now" with `refresh`. While reconnecting, `loader` and "Reconnecting…". Content below stays readable and is pushed down, never covered. Motion: row 14. Icons: `wifi-off`, `refresh`, `loader`.

#### Drop zone

While files are dragged over the window, a panel covers the main pane (or the thread pane, whichever is under the pointer), inset `space-4`: `bg-overlay`, a 2-px dashed `accent-solid` edge, `radius-xl`. In its centre: `paperclip` at `size-icon-empty` in `accent-text`, "Drop to share in #design" in `heading`, and the size limit in `small`, `text-muted`. Elevation: none (it covers the pane, not the window). Motion: row 15. Icons: `paperclip`.

#### Launch screen

The Kizuna mark (drawn by the kit, §8.1) centred on `bg-app`; under it, `space-6` apart, what it is loading in `small` `text-muted` with a `loader` at `size-icon-md`. After a while: "Taking longer than usual." with "Try again" (secondary, `refresh`) and "Work offline" (ghost), and an expandable "Details" row whose well lists what happened in `code`. **The mark** fades in once and then stays still (§7.3 row 69): no breathing, pulse or loop. Waiting is shown only by the `loader`, after `delay-pending`. Motion: rows 21, 63, 69. Icons: `loader`, `refresh`, `chevron`, `chevron-up`.

### 9.6 Messages (K7 for the list; the rows are built from kit parts)

#### Message list

| Part | Tokens |
|---|---|
| List | `bg-app`. Content capped at `layout-reading-max` and centred in wide windows. Newest at the bottom; only rows on screen (plus about 800 px either side) are laid out |
| Ends | At the bottom it stays there as messages arrive; scrolled up, nothing moves and the jump pill counts what arrived. Older history loads a page at a time as the reader nears the oldest loaded message, and what is on screen doesn't move (v1, as built) |
| Keyboard place | The plate of the keyboard's message shows `bg-hover` and `ring-focus` inside it, so the text never shifts |
| Typing line | Its `layout-typing-line` is reserved under the list (§5), so the list never moves when someone starts typing |

Elevation: none. Density: through its rows. Motion: rows 22–23, 30–35. Icons: through its parts.

#### Message row

| Part | Tokens |
|---|---|
| Plate | `radius-md`, inset `space-message-plate` from the list's edges, padding `space-message-x` at the sides and `space-message-y` above and below. No fill at rest |
| Run | Messages by one author within 5 minutes form a run (§6). The first of a run gets `space-message-group` more above it |
| Avatar | `size-avatar-message`, top-aligned with the first line, `space-avatar-gap` from the text column. Yours is `avatar-self` when it is initials |
| Name | `body-strong`, `text-primary`; `name-1` to `name-6` (yours `name-self`) when **Colour names by person** is on (§2.3). A plain link that opens the profile popover |
| Marks after the name | An agent: `robot` at `size-icon-sm` and an "Agent" tag; a role tag where the workspace shows one. `space-1-5` apart |
| Time | `caption`, `text-muted`, tabular, `space-2` after the name on the same baseline; its tooltip gives the full date |
| Marks after the time | Your message, once the server has it: `check` at `size-icon-sm` in `text-muted`. Pinned: `pin-filled`; saved by you: `bookmark-filled` (both `size-icon-sm`, `text-muted`). Edited: "(edited)" in `caption`, `text-muted`, whose tooltip gives the time. `space-1-5` apart |
| Reply quote (optional) | Above the body (below) |
| Body | `body` (`body-compact` in compact density), `text-primary`; rich text as 9.3. `space-0-5` under the name line. A body of only emoji (1 to 10, with spaces) is **jumbo**: each at `size-emoji-jumbo`, `space-1` apart, wrapping, drawn by the kit (§8.8.2) |
| After the body | Attachments, link cards, the reactions bar, then the thread summary, each `space-1-5` under what is above it |
| Continuation | A later message in a run: no avatar and no name line. Its avatar column holds the time on hover or at the keyboard's place only: `micro` at 400, `text-muted`, tabular, right-aligned on the first line |

**Comfortable and compact.** The parts and their order are the same; the **D** tokens change (§6): the avatar 38 → 28, the plate inset 8 → 4, its padding 14 → 12, the space round a message 6 → 4, the run gap 8 → 4, the avatar gap 14 → 10, the text `body` → `body-compact`. The compact row keeps its avatar column (§6).

**Row variants and states**

| Variant | Plate | What else shows | §7.3 |
|---|---|---|---|
| Rest | none | | |
| Hovered | `bg-hover` | The hover toolbar (9.1); a continuation's time | 39 |
| Keyboard place | `bg-hover` and `ring-focus` inside the plate | The hover toolbar | 41 |
| Mentions you | `mention-bg`, with a 3-px `accent-solid` bar on the plate's left edge (right corners rounded, §4); hovered, `bg-hover` over it | | |
| Jumped to (a link, search result, pin, reply) | `bg-highlight`, settling back to the plate's resting fill | | 22 |
| Yours, pending | `accent-subtle` (the fresh tint) while pending | After `delay-pending`: `clock` at `size-icon-sm` and "Sending…" in `caption`, `text-muted`, under the body | 25–26 |
| Yours, sent | The tint settles to the resting fill | The sent check grows in (§8.6 `check`) | 27 |
| Yours, failed | `danger-bg` | `alert-circle` at `size-icon-sm` and "Couldn't send." in `small`, `danger-text`, then the links "Try again" and "Delete" | 28–29 |
| Yours, queued offline | `accent-subtle` | `cloud-off` and "Will send when you're back online" in `caption`, `text-muted` | 25 |
| Arrived from someone else, at the bottom | `accent-subtle`, settling; no tint if another arrived within the last second | | 30 |
| Deleted while on screen | Fades out; the gap closes at once | | 35 |
| Deleted, in history | A tombstone in the body's place: `trash` at `size-icon-sm` and "Message deleted" in `small`, `text-muted`; no reactions and no hover toolbar | | |
| Edited while on screen | Text and "(edited)" change at once | | 36 |
| Only emoji (jumbo) | As its kind (rest, yours, arrived) | The emoji at `size-emoji-jumbo`; those Noto animates play once when the message arrives live or you send it, and loop while hovered (§8.8.3) | 61 |
| System message (joins, pins, renames, channel events) | As a continuation's plate, with no name line | The event's icon at `size-icon-md` in `text-muted`, right-aligned in the avatar column (`user-plus`, `pin`, `pencil`, otherwise `info-circle`); the sentence in `small`, `text-secondary`, people's names in `text-primary`; the time in `caption`, `text-muted` | |

Elevation: none (no shadow on anything repeated in a list, §4.1). Density: as above. Motion: rows 22, 25–30, 35–36, 39–41, 61; §8.6 `check`, `pin` and `bookmark`. Icons: `robot`, `check`, `pin-filled`, `bookmark-filled`, `clock`, `alert-circle`, `cloud-off`, `trash`, `user-plus`, `pin`, `pencil`, `info-circle`.

#### Day divider and "New messages" divider

| Part | Tokens |
|---|---|
| Rules | 1-px `border-subtle` on either side of the label |
| Label | A `radius-full` paper chip: `bg-raised`, 1-px `border-subtle`, padding `space-3` at the sides. Text `caption`, `text-muted`, with line height 20 (§3.2) |
| Space | `space-day` above and below; the rules line up with the plate's content (`space-message-plate` + `space-message-x` from the list's edges) |
| New messages | The same shape: label "New messages" in `text-primary`, rules `border-strong`. Unread is ink, not the accent (§2.3), so no colour is added |

Elevation: none. Density: `space-day`, `space-message-plate` and `space-message-x` are **D**. Motion: none (it is placed with the rows). Icons: none.

#### Jump pill ("N new messages", "Jump to present")

| Part | Tokens |
|---|---|
| Pill | A Small button: `size-control-sm` tall, `radius-full`, `shadow-2` instead of `shadow-button`. Centred, `space-4` above the list's bottom edge |
| Style | "12 new messages" is primary (it needs you); "Jump to present" (far up with nothing new) is secondary |
| Content | `arrow-down` at `size-icon-md`, then the label in `body` at 600 with tabular figures for the count (§3.3) |
| Up | When the first unread is above the screen: `arrow-up` and "Jump to first unread", `space-4` under the list's top edge |

Elevation: level 2. Density: `size-control-sm` is **D**. Motion: rows 23, 32–34. Icons: `arrow-down`, `arrow-up`.

#### Reply quote

One line above the body: `reply` at `size-icon-sm` in `text-muted`, the original author's name in `small`, `text-secondary`, then the excerpt in `small`, `text-muted`, clamped to one line (§3.5); `space-1-5` between the parts and `space-1` under the line. The whole line is a plain link that jumps to the original (row 22). If the original was deleted: "Original message deleted" in `small`, `text-muted`. Icons: `reply`.

#### Thread summary

| Part | Tokens |
|---|---|
| Row | A link-button at least 24 tall, `space-1-5` under what is above it; parts `space-1-5` apart |
| Faces | Up to three repliers in a stack (9.7) at `size-avatar-20` |
| Count | `threads` at `size-icon-sm` and "3 replies" in `small`, both `accent-text`; underlined on hover |
| Last reply | "Last reply 2 h ago" in `small`, `text-muted` |

Opens the thread pane (T, too). Motion: rows 1, 39–41. Icons: `threads`.

#### Reactions bar and reaction chip

| Part | Tokens |
|---|---|
| Bar | Chips in a wrapping row, `space-1-5` apart, `space-1-5` under the body |
| Chip | `size-reaction` tall, `radius-full`, padding `space-2` at the sides, a 1-px edge |
| Emoji | `size-emoji-reaction`, in a fixed box of that size, so the pop (row 52) moves nothing around it. Noto's art drawn by the kit; animated per §8.8.3 |
| Count | `caption`, tabular, `space-1` after the emoji. Exact up to 999, then "1k", "1.2k" (§8.8.5) |
| Others' reaction | Fill `bg-raised`, edge `border-subtle`, count `text-secondary` |
| Yours | Fill `accent-subtle`, edge `accent-border`, count `accent-text` |
| Add chip | The same chip holding `add-reaction` at `size-icon-md` in `text-muted`, last in the bar when the message has reactions (otherwise the hover toolbar has it) |
| Burst | Eight `accent-solid` dots on a ring, drawn above the chip (row 54) |

Hover: the edge turns `border-strong` (yours: `accent-solid`), and a tooltip names who reacted ("Aiko, Mateo and you reacted with :party-popper:", §8.8.5); the same sentence, with the emoji's name, is the chip's accessible description. Pressed: the `bg-pressed` layer. A chip is a toggle button, pressed when the reaction is yours. The bar is a toolbar with roving focus, entered with → from the keyboard's message (§8.8.5, §11.2). A message takes at most 20 different emoji; at 20 the add chip, the hover toolbar's `add-reaction` and the More menu's Add reaction are disabled, each saying why (§8.8.5). An emoji the build doesn't know is drawn as text in the same box (§8.8.5). Elevation: none. Density: `size-reaction` and `size-emoji-reaction` are **D**. Motion: rows 51–56, 61. Icons: `add-reaction`.

#### Attachments

| Part | Tokens |
|---|---|
| File card | `bg-raised`, 1-px `border-subtle`, `radius-md`, `shadow-1`, padding `space-2-5` (`space-3` on the left), parts `space-3` apart, at most `size-attachment-max` wide |
| File icon | An icon tile (9.7) at `size-control`: `file` in `info-text` on `info-bg` |
| File name and details | Name in `small`, `text-primary`, middle-truncated; "PDF · 2.4 MB" in `caption`, `text-muted`, tabular |
| Download | A `download` icon button at the end |
| Image | Its own aspect ratio, within `size-attachment-max` × `size-attachment-max`, `radius-md`, a 1-px `border-subtle` hairline. While it loads: a skeleton block (9.8) at its final size; if it fails: a well with `photo`, "Couldn't load the image." and "Try again" |
| Several images | A grid of two columns, `space-1` apart; only the grid's outer corners are rounded (`radius-md`, §4) |

Hover on a card or image: level 2 and `border-strong` (§4.1). The keyboard's chosen attachment is level 2 too. Images are decoded and scaled off the main thread (K22). Elevation: level 1. Density: `size-control` is **D**. Motion: rows 39–41. Icons: `file`, `photo`, `download`.

#### Link card

| Part | Tokens |
|---|---|
| Card | `bg-raised`, 1-px `border-subtle`, `radius-md`, `shadow-1`, padding `space-3`, at most `size-attachment-max` wide |
| Site | The site's icon at `size-icon-md` (or `link` at `size-icon-sm`) and its domain in `caption`, `text-muted` |
| Title | `body-strong` in `accent-text`, a link that opens the browser, clamped to two lines |
| Description | `small`, `text-secondary`, clamped to two lines |
| Image | Under the text, the card's full inner width, `radius-sm`; or, for a small image, `size-control` square at the card's right |
| Remove | For the message's author, an `x` icon button at the card's top-right on hover and focus |

Hover: level 2 and `border-strong`. Elevation: level 1. Motion: rows 39–41. Icons: `link`, `external-link`, `x`.

#### Code block

| Part | Tokens |
|---|---|
| Block | `code-bg`, 1-px `border-subtle`, `radius-md`, padding `space-2-5` × `space-3` |
| Text | `code` (DM Mono 13 / 21), `text-primary`; `code-keyword`, `code-string` and `code-comment` for syntax. No wrapping: the block scrolls sideways with its own scrollbar (9.5) |
| Language | `caption`, `text-muted`, at the top right, shown with the copy button |
| Copy | A `copy` icon button (`size-tool`) at the top right, shown on hover and focus; swaps to `check` (§8.6 `copy`) |

**Highlighter (borrowed `highlighter`, if G1 approves it). Wrapper sets:** its scopes mapped to `code-keyword`, `code-string` and `code-comment`, everything else `text-primary`; no other colours. Elevation: none. Motion: §8.6 `copy`. Icons: `copy`, `check`.

#### Typing indicator

A line `layout-typing-line` tall (§5) between the list and the composer, starting where the plate's content starts: three dots, each 4 px across (`space-1`), `space-0-5` apart, in `text-muted`; then `space-2` later "**Aiko** and **Mateo** are typing…" in `small`, `text-muted`, with the names in `text-secondary`. It is exposed as text but not announced (it would interrupt). Motion: rows 37–38. Icons: none (the dots are drawn by the kit).

### 9.7 People, marks and labels (K18; dot and pill K17)

#### Avatar

| Part | Tokens |
|---|---|
| Shape | `radius-full` at every size: `size-avatar-16` to `size-avatar-96` |
| Picture | Decoded and scaled off the main thread (K22). While it loads: a `bg-control` disc; if it fails: initials |
| Initials | One initial below 28 px, otherwise the first and last words' initials. Figtree 700 at 0.38 × the size (§3.2), `text-on-avatar`, on `avatar-1` to `avatar-6` (a stable hash of the account ID) or `avatar-self` for you |

| Size | Where |
|---|---|
| `size-avatar-20` | Stacks in the channel header and thread summaries, chosen-people chips, the mention picker, search results |
| `size-avatar-row` (24, compact 20) | Sidebar DM rows, line rows, table cells |
| `size-avatar-32` | The account strip, tall rows |
| `size-avatar-message` (38, compact 28) | Messages |
| `size-avatar-64` | The profile popover |
| `size-avatar-96` | The full profile, profile settings |

Screen readers hear "name, presence" unless the name is already beside the avatar. Elevation: none. Density: `size-avatar-row` and `size-avatar-message` are **D**. Motion: none. Icons: none.

#### Presence

A mark at the avatar's bottom-right, sized by §4's table (8, 12, 14 or 18 px) with a ring (2 or 3 px) in the colour of the surface behind it, composited with the row's state layer so a hovered or selected row keeps a clean cut.

| Presence | Shape | Colour |
|---|---|---|
| Online | Filled circle | `presence-online` |
| Idle ("Away") | Crescent | `presence-idle` |
| Do not disturb | Circle with a bar across it (the bar in the ring's colour) | `presence-dnd` |
| Offline | Hollow ring | `presence-offline` |

Drawn by the kit, not icons (§8.1). Never colour alone: the shape differs, and the person's accessible name includes it ("Mei Chen, online"). Motion: row 50 (instant). The presence picker uses the same marks at 12 px.

#### Avatar stack

Faces at `size-avatar-20` (or `size-avatar-row`), each overlapping the one before by a quarter of its size, each with a 2-px ring in the surface colour. Up to three faces; more are counted beside the stack in `caption`, `text-secondary`. Decorative: the control holding it is named instead ("Members, 12").

#### Avatar button

A round button with `space-1` of gutter round its avatar, so `ring-focus` (drawn inside) sits in the gutter, never on the picture (v1, as built). Hover: the `bg-hover` layer on the gutter disc.

#### Count badge and unread marks

| Mark | Tokens |
|---|---|
| Count badge | Height and minimum width `size-badge`, padding `space-1-5` at the sides, `radius-full`. `micro` (tabular) in `text-on-accent` on `accent-solid`. "99+" above 99; screen readers hear the exact count. Over a tile or avatar, a 3-px ring in the surface colour |
| Unread dot | `size-dot`, `radius-full`, `unread-dot` (a badge without a count) |
| Rail unread pill | §5: a 4 × 8 `unread-dot` bar on the rail's edge |
| Plain count | Where a number is information, not a call (the Inbox shortcut, a tab's total): `caption`, `text-muted`, tabular, no pill |

One badge tone: counts of mentions, DMs and things waiting on you (agent approvals) are all `accent-solid` (§2.3). Motion: rows 47–49. Icons: none.

#### Tag and status

| Mark | Tokens |
|---|---|
| Tag | Height `size-badge`, padding `space-1-5` at the sides, `radius-xs`, `micro`. Neutral: `text-secondary` on `bg-pressed`. Toned: a status's `-text` on its `-bg` (success, warning, danger, info). Used for "Agent", "Bot", "Owner", "Admin", "Private", "Coming soon", "Expired", file kinds, forum tags |
| Forum tag | A neutral tag; its emoji, when it has one, comes first in its text, `space-1` before the name, as an OS emoji glyph at the tag's text size (§8.8). A tag's emoji is free text up to 32 characters, so whatever it holds is drawn as text. Forum tag filters are filter chips (9.7 Chips) with the emoji the same way |
| Status | A `size-dot` dot in a status's `-solid`, then a word in `small`, `text-secondary`, `space-1-5` apart: "Active", "Paused", "Revoked" |

Tags never truncate. Motion: none. Icons: none.

#### Key cap

Minimum width and height `size-badge`, padding `space-1` at the sides, `radius-xs`, `bg-control` with a 1-px `border-subtle` edge; `micro` in `text-secondary`. Keys are written the way each OS writes them (§11.2) and spoken as words ("Command K"). Used in tooltips, the shortcut sheet, field triggers and the quick switcher's footer.

#### Chips

| Part | Tokens |
|---|---|
| Chip | Height `size-chip`, `radius-full`, padding `space-3` at the sides, a 1-px edge; text `small`; an icon or face `space-1-5` before the text |
| Filter chip, off | `bg-control`, edge `border-subtle`, text `text-secondary` |
| Filter chip, on | `accent-subtle`, edge `accent-border`, text `accent-text`, and `check` at `size-icon-xs` before the text (colour and shape) |
| Removable chip (a chosen person, a chosen role) | `bg-control`, edge `border-subtle`, text `text-primary`, a face at `size-avatar-20` first; `x` at `size-icon-xs` at the end. The whole chip is the target that removes it; Backspace in the field before it removes the last |

Hover: `bg-pressed` and edge `border-strong` (§2.2, §4). A filter chip is a toggle button. Used by the search overlay's filters, forum tag filters, the inbox's filters and the new-DM picker. Elevation: none. Density: `size-chip` is **D**. Motion: rows 39–41. Icons: `check`, `x`, `filter`, `paperclip`, `calendar`, `at`, `reply`, `add-reaction`.

#### Icon tile and monogram

An **icon tile** is an icon centred on a rounded square: a status's `-text` on its `-bg`, or `text-secondary` on `bg-control` when neutral. Sizes `size-control-sm` or `size-control` (icon `size-icon-md`, `radius-sm`), 40 and up (icon `size-icon-lg`, `radius-md`), per §4. A **monogram** is letters on a colour (an integration or an agent with no picture): the avatar's initials on a rounded square, `radius-md`. Elevation: none.

### 9.8 Surfaces and feedback (K11, K19)

#### Card, panel and well

| Surface | Fill | Edge | Radius | Shadow | Padding | Use |
|---|---|---|---|---|---|---|
| **Card** | `bg-raised` | `border-subtle` | `radius-md` | `shadow-1` | `space-3`, parts `space-3` apart | One thing you can open or act on: a forum post, a pinned message, a thread in the threads inbox, an integration, an approval |
| **Choice card** | As a card; chosen: `accent-subtle` | Chosen: `accent-solid` | `radius-md` | `shadow-1` | `space-3` | A radio option drawn as a card: first run's "Create" or "Join", a channel's kind, a theme |
| **Panel** | `bg-raised` | `border-subtle` | `radius-md` | `shadow-1` | `space-3` × `space-4` | A block that only holds others: setting rows, a table, a profile section |
| **Well** | `bg-sunken` | `border-subtle` | `radius-md` | none | `space-3` | Recessed: details under an expandable row, logs, read-only text |
| **Toned panel** (callout) | A status's `-bg` | Its `-border`, and a 3-px left bar in its `-solid` | `radius-md` | none | `space-3` | The one block that warns or informs inside content: the kill switch, a legal hold, "Messages here are kept for 30 days" |

- **Clickable cards:** hover lifts to `shadow-2` with a `border-strong` edge (§4.1); pressed adds the `bg-pressed` layer and drops back to `shadow-1`; focus draws `ring-focus` inside. An image at a card's top takes the card's top corners (§4).
- **A card's header** (optional): `heading`, an optional line in `small` `text-muted`, and a 1-px `border-subtle` rule under it.
- **Toned panel parts:** an icon at `size-icon-md` in the `-text` colour (`info-circle`, `circle-check`, `alert-triangle`, `alert-circle`), the text in `small`, `text-primary`, and optional Small soft buttons.
- **A forum post card:** the title in `body-strong`, an excerpt in `small` `text-secondary` clamped to two lines, its tags, and a meta line in `caption` `text-muted` ("👍 14 · 12 replies · 3 h ago": the votes, a 👍 on the first message, §8.8.5, then replies and time); `pin-filled` when pinned.

Elevation: cards and panels level 1, hovered cards level 2, wells and toned panels level 0. Density: none. Motion: rows 39–41. Icons: per use.

#### Stat tile and chart

A **stat tile** is a card holding a label in `small` `text-muted`, the value in `heading` with tabular figures (numbers are never in Fraunces, §3.3), and an optional change in `caption`, `success-text` or `danger-text`, with `arrow-up` or `arrow-down` at `size-icon-sm`. **Charts** (borrowed `chart`, workspace overview). **Wrapper sets:** one series in `accent-solid` and a comparison in `border-strong` (people and status colours are not decoration, §2.3); grid lines `border-subtle`; axis labels `caption` `text-muted`, tabular; no animation; and a table of the same numbers for screen readers. Elevation: level 1.

#### Banner

| Part | Tokens |
|---|---|
| Bar | The full width of its pane or window, at least `size-control` tall, padding `space-1` × `space-4`. Fill a status's `-bg` (neutral: `bg-sunken`), a 1-px rule in its `-border` (neutral: `border-subtle`) under it, and above it when it isn't under the title bar |
| Icon | `size-icon-md`, the status's `-text` |
| Message | `small`, `text-primary`, `space-2` after the icon; wraps. In short windows (§5.1) it keeps one line, and the full message is its accessible name and tooltip |
| Action (optional) | A Small soft button at the end |

Announced when it appears: politely, or assertively for danger. Elevation: none. Density: `size-control` and `size-control-sm` are **D**. Motion: row 14 (the connection banner). Icons: `info-circle`, `circle-check`, `alert-triangle`, `alert-circle`, `wifi-off`.

#### Empty state

| Part | Tokens |
|---|---|
| Frame | Centred, at most `size-field-max` wide, with `space-10` round it (`space-12` for a whole window, onboarding) |
| Icon | `size-icon-empty`, `text-muted` (§8.3) |
| Headline | `display` when the state fills a main pane or window; `heading` inside a panel, card or the right panel. `space-3` under the icon |
| Sentence | One, `body`, `text-secondary`, `space-3` under the headline |
| Action | One primary button `space-6` under the sentence; optionally a ghost button beside it |

Inside a list or card that is otherwise empty, an **inline empty** line is enough: `small`, `text-muted`, with `space-4` round it. Elevation: none. Motion: none. Icons: per screen (`inbox`, `threads`, `bookmark`, `search`, `users`, `history`, `robot`, …).

#### Error states

| Kind | Tokens |
|---|---|
| **Inline** (next to what failed) | `alert-circle` at `size-icon-sm` and what happened and what to do in `small`, both `danger-text`, `space-1-5` apart; then a Small soft "Try again" with `refresh` when a retry can work. Announced assertively |
| **Screen** (a pane couldn't load) | The empty state's frame: `alert-circle` at `size-icon-empty` in `text-muted`; the headline says what happened, the sentence what to do; "Try again" is the primary action; an expandable "Details" row holds the error ID in `code` (§12) |
| **Permission denied** | The same frame with `lock`: "You don't have access to #design", and who to ask in the sentence |

Icons: `alert-circle`, `refresh`, `lock`, `chevron`.

#### Screen-state frame

Every screen draws the same seven states (inventory): **loading** (skeletons shaped like its content), **empty** (an empty state), **populated**, **error** (a screen error), **offline** (content from the cache, the connection banner, and actions that need the server disabled with "You're offline" in their tooltips), **reconnecting** (the same, with the banner's "Reconnecting…") and **permission denied**. The kit takes the state as a value (K19); it keeps no app-wide state. Motion: row 20 (content replacing a skeleton).

#### Skeleton

| Part | Tokens |
|---|---|
| Block | A monochrome SVG rectangle sized by layout, `bg-control`, `radius-xs`; `radius-full` where it stands for an avatar |
| Shape | Like what it stands for: a message is a disc at `size-avatar-message`, a name bar and two text bars at 60–90 % of the line; a bar is as tall as its role's font size, centred in the role's line height |
| Group | A container named for what is loading ("Loading messages"), marked busy |

It appears only if loading takes longer than `delay-pending`, so fast loads go straight to content. The `shimmer` token is **not used**: skeletons pulse, they never sweep (§7.3 row 62). Elevation: none. Motion: row 62. Icons: none.

#### Spinner

`loader` (§8.6): `size-icon-md` in buttons, rows, fields and the status bar; `size-icon-xl` when it stands alone, always with a text label beside or under it (`small`, `text-muted`). Its colour is the text colour where it sits (`text-muted` alone). It appears only after `delay-pending`, and is never full-screen. Motion: row 63. Icons: `loader`.

#### Progress bar

| Part | Tokens |
|---|---|
| Track | `size-progress` tall, `radius-full`, `bg-control` |
| Fill | `accent-solid`, `radius-full`; `danger-solid` when it failed |
| Value (optional) | `caption`, `text-muted`, tabular ("45 %") |

Named, with its value as a percentage. Determinate only: when the length is unknown, use the spinner (v1's sweeping bar is gone). Elevation: none. Motion: row 46.

#### Live line

One line saying what just happened ("Changes saved."), in `small` in a status's `-text` with its icon at `size-icon-sm`; it is a `Status` region, announced politely. Motion: none. Icons: `circle-check`, `alert-circle`.

#### Divider

A 1-px `border-subtle` rule across its container. A labelled divider centres a chip label between two rules (as 9.6's day divider).

#### Coming soon

The control is disabled (§10), a neutral tag "Coming soon" follows its label (`space-1-5` after it), and its tooltip says what it will do ("Voice calls are coming soon"). On a choice card the tag sits at the card's top right. Never hidden (owner's rule).

### 9.9 Overlays (K16; menus K15; shortcut sheet K23; emoji picker K20)

| Overlay | Surface | Edge | Radius | Shadow | Padding | Width (§5) | §7.3 |
|---|---|---|---|---|---|---|---|
| Menu | `bg-overlay` | `border-subtle` | `radius-lg` | `shadow-3` | `space-2` | 220–320 (lists 280), up to 320 tall | 10 |
| Popover | `bg-overlay` | `border-subtle` | `radius-lg` | `shadow-3` | `space-3` | 220–360 | 9 |
| Tooltip | `bg-overlay` | `border-subtle` | `radius-xs` | `shadow-3` | `space-2` × `space-1` | up to 280 | 11 |
| Toast | `bg-overlay`, or a status's `-bg` | `border-subtle`, or its `-border` | `radius-lg` | `shadow-3` | `space-3` × `space-4` | 360 | 12–13 |
| Dialog | `bg-overlay` over `scrim` | `border-subtle` | `radius-xl` | `shadow-4` | `space-6` | `size-dialog-sm`, `size-dialog-md`, `size-dialog-lg` | 6–7 |
| Sheet | `bg-overlay` over `scrim` | `border-subtle` on its inner edge | `radius-xl` on its inner corners | `shadow-4` | `space-6` | `size-sheet` | 5 |
| Quick switcher | `bg-overlay` over `scrim` | `border-subtle` | `radius-xl` | `shadow-4` | none (its parts pad themselves) | `size-dialog-lg` | 8 |

**Shared behaviour** (`ui-kit::overlay`, as built in v1 and moved onto `Presence`, K6): placed against their anchor and flipped when there is no room, staying 8 px inside the window (toasts `space-4`); focus moves in and returns to the trigger on close; Esc closes the topmost; nothing behind is hovered or scrolled while one is open; a closing overlay is closed at once (inert, out of the Tab order) while it fades (§11.2). In compact windows (§5.1) dialogs go full width less `space-4` each side and sheets come from the bottom.

#### Menu (context menu, dropdown, list box)

| Part | Tokens |
|---|---|
| Rows | Menu rows (9.4): `label` in `text-primary`; icons in the same colour, in a `size-icon-md` column (kept empty when a row has no icon, so labels line up) |
| Chosen | `check` in the icon column |
| Second line (optional) | `small`, `text-muted` (the row becomes tall) |
| Shortcut | At the row's end in `caption`, `text-muted` (plain text, not key caps) |
| Submenu | `chevron-right` at `size-icon-sm` in `text-muted` at the end; it opens beside its row and fades without moving |
| Destructive row | Label and icon `danger-text` |
| Separator | A 1-px `border-subtle` rule with `space-1` above and below, as wide as the rows |
| Group heading | `caption`, `text-muted`, inset `space-row-x` |
| Highlighted row | `bg-hover`; ↑ ↓ keep it in view while the menu scrolls itself |

A **list box** has the same rows with focus staying in its field; its current row is `bg-hover`. Menus in v2: the workspace menu, a channel row's menu (its "Notifications" submenu shows `bell`), a message's "More" menu, member actions (`user-x`, `ban`, `clock`), the presence picker, sort and select lists. Elevation: level 3. Density: `size-row-menu`, `space-row-x` and `space-row-icon` are **D**. Motion: row 10. Icons: `check`, `chevron-right`, and per item.

**Presence picker** (your menu): rows for Online, Away, Do not disturb and Appear offline, each with its presence mark (9.7) at 12 px centred in the icon column and a second line saying what it does; then "Set a status…" (`smile`), "Do not disturb schedule…" (`calendar`), a separator, "Settings" (`settings`) and "Sign out" (`logout`).

#### Popover

| Part | Tokens |
|---|---|
| Surface | As the table. `space-1` from its trigger (it opens with §7.2.4's 4-px move), flipping when there is no room; scrolls itself when taller than 85 % of the window |
| Focus | Goes to its first control; Tab past either end, Esc or a click outside closes it |

The **profile popover**: an avatar at `size-avatar-64` with presence; the name in `heading`; the username in `small` `text-muted`; the status (emoji and text) in `small`; title and local time in `small` `text-secondary`; then "Message" (Small primary) and a `dots` button; "View full profile" as a link. The link dialog and the date picker's popup are popovers too. Elevation: level 3. Motion: row 9. Icons: `dots`.

#### Tooltip

| Part | Tokens |
|---|---|
| Text | `small`, `text-primary`, wraps within its width |
| Shortcut | Key caps (9.7), `space-2` after the text |
| Place | `space-1` below its control, centred; above it at the window's bottom |

On pointer hover it shows after `delay-tooltip`; on keyboard focus it shows at once, with no delay (as in v1; §7 row 11). Moving to a neighbour within `delay-tooltip-swap` swaps it at once. Esc hides one; it never holds controls. Every icon-only button has one, and every truncated label's tooltip is its full text. Elevation: level 3. Motion: row 11.

#### Dialog and alert dialog

| Part | Tokens |
|---|---|
| Header | Title in `title`; an `x` icon button (`size-icon-button`) at its end (not on alert dialogs) |
| Body | `body`, `text-secondary`; fields per 9.3; sections `space-6` apart. It scrolls between a fixed header and footer, with a 1-px `border-subtle` rule under the header and over the footer only while it scrolls |
| Footer | Buttons right-aligned, `space-2` apart, the primary last |
| Width | `size-dialog-sm` (a question), `size-dialog-md` (a form or a setting), `size-dialog-lg` (pickers, invites); up to 85 % of the window tall |

- Focus starts on the first field, or on the safe choice (Cancel) when the dialog asks a question.
- An **alert dialog** asks one question: `size-dialog-sm`, no ×, a click on the scrim doesn't close it, and a destructive confirmation is a danger button named with its verb ("Leave workspace").
- A busy action keeps the dialog open until it finishes (the loading button, 9.1).
- Dialogs in v2: invite people (a copy field, a people search, invites by email with `mail`), create a channel or category (the name with a `hash` prefix, kinds as choice cards, Forum and Announcement "Coming soon", a Private switch), confirmations, the custom status editor (an emoji button, a text field, a "Clear after" select, suggestions as menu rows), the search overlay (below).

Elevation: level 4. Density: none. Motion: rows 6–7. Icons: `x`, `hash`, `lock`, `mail`, `copy`, `user-plus`.

#### Sheet

| Part | Tokens |
|---|---|
| Panel | `size-sheet` wide, full height, from the window's right edge; in compact windows from the bottom, full width and 85 % tall, its top corners `radius-xl` |
| Header | The title in `title`, an `x` icon button, a 1-px `border-subtle` rule under it |
| Content | Scrolls between the header and an optional action bar (9.1) |

The **shortcut sheet** (⌘/) is a sheet: a filter field at the top, groups under `caption` `text-muted` headings, each row the action in `label` and its keys as key caps at the end (`space-1` apart; chords joined by "then" in `caption`); the foot links to Settings → Keybindings. Elevation: level 4. Motion: row 5. Icons: `x`, `search`, `keyboard`.

#### Toast

| Part | Tokens |
|---|---|
| Toast | As the table. Bottom right, `space-4` from the window's edges; a stack, `space-2` apart, newest at the bottom |
| Tone (optional) | Fill a status's `-bg`, edge its `-border`, and a 3-px left bar in its `-solid` (§4); its icon at `size-icon-md` in its `-text`. A neutral toast has no bar and no icon |
| Message | `body`, `text-primary`; wraps |
| Action (optional) | A Small soft button ("Undo", "View") |
| Close | An `x` icon button (`size-tool`) |

Timing (v1, as built): it leaves after `delay-toast`, paused while hovered or while one of its buttons has focus (and `delay-toast-resume` more after), and errors stay until dismissed; at most three, the oldest giving way. It never takes focus; its buttons come last in the Tab order. Announced politely (errors assertively). Elevation: level 3. Motion: rows 12–13. Icons: `x`, `circle-check`, `alert-triangle`, `alert-circle`, `info-circle`.

#### Quick switcher

| Part | Tokens |
|---|---|
| Place | A fifth of the window's height from its top, centred |
| Field | `search` at `size-icon-control` in `text-muted`, then the input in `body` with no box of its own (the surface is the field); padding `space-3` × `space-4`; a 1-px `border-subtle` rule under it |
| Results | Line rows (9.4) with padding `space-2` round the list: `hash`, `forum`, `lock` or a face, the name in `label`, the workspace in `small` `text-muted`, an unread dot or count badge at the end. Groups ("Recent", "Channels", "People") under `caption` `text-muted` headings. The current row is `bg-hover` |
| Footer | Hints in `caption` `text-muted` with key caps ("↑ ↓ to move · ↵ to open · esc to close"), padding `space-2` × `space-4`, a 1-px `border-subtle` rule above |

Choosing a result closes it at once (row 8). Elevation: level 4. Density: `size-row-line` is **D**. Motion: row 8. Icons: `search`, `hash`, `forum`, `lock`.

#### Search overlay

A dialog at `size-dialog-lg`, up to 85 % of the window tall:
- **Field:** a search field (9.3) whose icon sways while it waits.
- **Filters:** a row of filter chips under it, `space-2` apart: "From" (`user`), "In" (`hash`), "Has a file" (`paperclip`), "Date" (`calendar`), "Mentions me" (`at`); `filter` opens the rest.
- **Results:** grouped by channel under a heading row (`hash` and the channel in `label`, the date in `caption` `text-muted`). Each result is a tall row: a face at `size-avatar-20`, the author in `small`, the time in `caption` `text-muted`, and the excerpt in `small` clamped to two lines, with matched words marked on `bg-highlight` (`radius-xs`). The current result is `bg-hover`.
- **Opening a result** jumps to the message in context (the list scrolls there and the row shows `bg-highlight`, row 22) and closes the overlay.
- **No results:** an inline empty line ("No results for "rail spacing". Try fewer words.").

Elevation: level 4. Motion: rows 6–7, 22; §8.6 `search`. Icons: `search`, `filter`, `user`, `hash`, `paperclip`, `calendar`, `at`.

#### Emoji picker

A popover (row 9), `size-emoji-picker-width` wide and `size-emoji-picker-height` tall (in short windows, the window's height less 16), padding `space-3`, holding, top to bottom:
- **a search field** (no sway: it filters a local list), focused when the picker opens;
- **category tabs:** icon tabs at `size-tool`, `space-0-5` apart (`clock`, `smile`, `user`, `paw`, `food`, `car`, `ball`, `bulb`, `heart`, `flag`, §8.8.4) with the selected bar of 9.2's tabs (row 44); each tab's tooltip and accessible name is its category;
- **the grid:** 9 columns of `size-emoji-cell` cells, each emoji at `size-emoji-picker` (stills), under a heading per category (`caption`, `text-muted`, `space-2` above and `space-1` below). Hover and the keyboard's cell: `bg-hover`, `radius-sm`, at once (row 58); the keyboard's cell also shows `ring-focus`. It fills the height left and scrolls;
- **a preview footer:** a 1-px `border-subtle` rule above, padding `space-2`; the hovered or keyboard emoji at `size-emoji-preview` (looping while the pointer rests on its cell, or playing once when the keyboard reaches it, §8.8.3), its name in `small` and its shortcode in `caption` `text-muted`; with nothing hovered, the first emoji of the grid;
- **the skin-tone button** at the footer's end: a `size-tool` button holding ✋ in your tone at `size-emoji-menu`, which opens a small popover of six `size-emoji-cell` choices (row 60); the chosen one is marked with a ring and a check, not by colour alone (§8.8.4).

Openers, behaviour, search, frequently used, skin tones, the keyboard, focus after a pick and accessible names are in §8.8.4. Picking an emoji closes the picker at once; the reaction is the feedback (row 57). Elevation: level 3. Motion: rows 9, 44, 57–61. Icons: the tab glyphs above, `search`.

### 9.10 Text, headings and pages (K11)

#### Text roles

Features name what text is, never its size and colour (v1's rule):

| Role in the kit | Type (§3.2) and colour |
|---|---|
| Strong | `body-strong`, `text-primary` |
| Secondary | `small`, `text-secondary` |
| Muted | `small`, `text-muted` |
| Caption | `caption`, `text-muted` |
| Mono | `code`, `text-primary` |
| Meta | Parts joined by " · ", as muted text that truncates |
| Two lines | Strong over secondary |
| Toned | `caption` in a status's `-text`, with an optional icon at `size-icon-sm` (queued, failed, over a limit) |
| Name emphasis | Unread: `text-primary` at 700 (nav rows). Dimmed: `text-muted` (muted channels, offline people) |

Any role can be made a screen-reader label with an ID (`text::readable`). Quote, code block and key cap are 9.3, 9.6 and 9.7.

#### Headings

| Heading | Type and colour | Level |
|---|---|---|
| Page title | `title`, `text-primary`; an intro under it in `small` `text-muted`, `space-1-5` apart | 1 |
| Section | `heading`, `text-primary`; an optional line in `small` `text-secondary`; the section is a named group | 2 |
| Group label | `caption`, `text-muted`, lined up with its column (over list rows, inset like the rows' text) | none (it names its group) |
| Onboarding headline | `display`, `text-primary` | 1 |

#### Pages

- **A settings page:** at most `layout-content-max` wide and centred, with `space-8` above and `space-6` at the sides; form sections `space-6` apart and page sections `space-8` (§5).
- **Onboarding screens** (server picker, sign in, username, join by invite, first run, update required): a centred column `size-dialog-md` wide on `bg-app`, `space-12` from the top (`space-16` in tall windows). A `display` headline; one or two `body` sentences in `text-secondary`; then the primary action, full width.
- **Waiting for the browser** (sign in): a `loader` with "Waiting for your browser…" in `small` `text-muted`, plus "Open the browser again" (secondary) and "Cancel" (ghost).

Motion: row 21 between screens.

### 9.11 Inventory map

Every item of `docs/design/screen-inventory.md`, and what draws it:

| Inventory | Components |
|---|---|
| Launch screen: mark, what it is loading, taking longer (retry or work offline), details | Launch screen (9.5), spinner, buttons, expandable row, well |
| Update required: get the update, quit | Onboarding page (9.10), empty-state frame, primary (`download`) and ghost buttons |
| Server picker | Onboarding page, line rows (`server`), text field, inline empty |
| Sign in: browser, create an account, cancelled and failed | Onboarding page, primary button (`external-link`), spinner, callout, inline error |
| Choose your username | Onboarding page, form field, text field (`at`), rules checklist |
| Join by invite: accept; sign in then join | Onboarding page, card with a workspace tile, buttons |
| First run: create or join | Onboarding page, choice cards (`plus`, `user-plus`, `compass`) |
| Workspace rail: icons, unread dot, mention badge, drag to reorder, add or join | Rail (9.5), tile, unread pill, count badge, reordering (9.4) |
| Sidebar: header menu, search trigger, shortcuts, categories, channels, DMs with presence | Sidebar (9.5), menu, field trigger, nav rows, section header, count badge, avatar, presence, account strip |
| Main pane | Message list, pane header |
| Right panel: thread, members, details, pins, files, profile | Right panel (9.5), pane header, message rows, line rows, group labels, cards, file cards, panels, avatar |
| Status bar: connection pill, RTT, sync state, slow down | Status bar (9.5), status dot, spinner |
| Channel header: name, topic, members count, pins, call (later), details | Channel header (9.5), avatar stack, icon buttons, coming soon |
| Message list: day dividers, "New messages", grouping, hover toolbar, edited, deleted, system messages, reply quote, thread summary, reactions, attachments, link cards, code blocks, mentions, jump to present | 9.6: every entry; hover toolbar (9.1); rich text (9.3) |
| Typing indicator | Typing indicator (9.6) |
| Composer: rich text, mentions, emoji, attachments with progress, edit and reply modes, slow mode, no permission, offline queued | Composer, rich text, pickers, upload tile, progress bar (9.3, 9.8) |
| Thread panel; threads inbox | Right panel, message rows; cards or tall rows, tabs |
| DM list; new DM or group DM picker | Line rows, search field; dialog, removable chips, list box |
| Forum channel: posts, tags, sort | Cards (forum post), tags, filter chips, select (`sort`) |
| Member list: grouped by role, lazy | Line rows in a fixed-height list, group labels, presence |
| Profile popover; full profile | Popover; right panel, avatar 96, panels, buttons |
| Custom status editor; presence picker | Dialog, emoji button, text field, select; menu (9.9) |
| Quick switcher | Quick switcher (9.9), key caps |
| Search overlay with filters and results in context | Search overlay (9.9) |
| Emoji picker | Emoji picker (9.9, §8.8.4) |
| Invite modal; create channel or category; confirmations | Dialogs, copy field, choice cards, coming soon, switch; alert dialog |
| Inbox: mentions, replies, reactions | Pane header, filter chips (`at`, `reply`, `add-reaction`), tall rows, plain count, empty state |
| OS notification | Drawn by the OS; the in-app preview is a toast |
| DND schedule | Settings page, setting rows, switch, time fields, segmented control (days) |
| Settings, user: profile, sessions (revoke), notifications, appearance (theme, density, font size), accessibility, keybindings, privacy (export, delete, consents), security activity | Side navigation, pages, panels, setting rows, switches, selects, segmented controls, avatar, tall rows (`device-desktop`, `device-mobile`, `world`), key caps, alert dialogs, danger buttons, expandable rows |
| Settings, workspace: overview, roles (editor, hierarchy drag, permission matrix), channel access, members (search, roles, kick, ban, timeout), invites, moderation (slow mode, bans), audit log, retention, legal holds, eDiscovery export, integrations, agents | Stat tiles and charts; line rows, reordering, swatches, permission matrix; tables; search field; menus; date pickers; selects; toned panels; cards; progress bar |
| Agents: connect, consent (scopes, expiry), activity feed, pending approvals, kill switch | Form fields, checkboxes, date picker; expandable rows; cards with approve and deny buttons; danger toned panel, switch and alert dialog |

## 10. States

Every interactive component gets its states from the kit's press core (K2); a feature never spells a state. Hover and press are **instant**: they change within one frame, with no fade and no movement (§7.1, rows 39–41).

### 10.1 How states combine

Layers are painted in this order, and K2's tests pin it:

1. **The style:** the component's own fill, edge and shadow (9.x).
2. **The value state:** selected, on, chosen, error, or a message's tint (pending, failed, jumped to, mentioned).
3. **The state layer:** hover (`bg-hover`), or pressed (`bg-pressed`), which replaces hover while the pointer is down. Translucent, so it works on every fill, and a chip inside a hovered row stays a step apart from the row (§2.2).
4. **The content:** text and icons.
5. **The focus ring:** `ring-focus`, inset, when focus came from the keyboard.
6. **Disabled,** last: it removes 3 and 5 and replaces the colours of 1, 2 and 4.

Rules that hold for every state:
- A state never changes a border's width (§4) or a text's weight. The only weight changes are §3.2's: selected and unread nav rows.
- A state never moves anything. Pressed flattens the shadow; it doesn't sink.
- While a menu, popover, dialog or sheet is open, nothing behind it shows hover.
- Children paint above the ring, so a control whose child reaches its edge keeps `space-1` of padding (v1, as built); a floating toolbar over a message stays above the message's ring.

### 10.2 The matrix

| State | When | Tokens | Motion |
|---|---|---|---|
| **Rest** | Nothing is happening | The style (9.x) | |
| **Hover** | The pointer is over it | `bg-hover` layer; icon buttons' and ghost buttons' content turns `text-primary`; cards and chips take a `border-strong` edge, cards lift to `shadow-2`; filled buttons swap to their `-hover` fill | Row 39: instant |
| **Pressed** | The pointer is down on it, or Space or Enter is held | `bg-pressed` layer; `shadow-pressed` on buttons with a shadow; filled buttons keep their `-hover` fill | Row 40: instant |
| **Focus-visible** | Focus came from the keyboard | `ring-focus`: a 2-px `focus-ring` over a 2-px `bg-app` halo, inside the control; a bordered control's edge turns `focus-ring` too. Never shown for a pointer click | Row 41: instant |
| **Selected** | The current item of a set (the open channel, a chosen row) | `bg-selected` with `text-primary`; nav rows at 600 | Instant (row 18) |
| **On, chosen, checked** | A toggle's or choice's value | Checkbox, radio, switch: `accent-solid` with `text-on-accent`. Toggle buttons: `bg-selected` with `accent-text`. Filter chips, your reaction, choice cards: `accent-subtle` with `accent-border` (choice cards `accent-solid`) and `accent-text`. Segmented: the raised plate. Tabs: the bar | Rows 42–44, 51 |
| **Current** | The keyboard's row in a list whose focus stays in a field | `bg-hover`, never `bg-selected` | Instant |
| **Disabled** | It can't be used now | Text and icons `text-disabled`; edges `border-subtle`; primary and danger fills fall back to `bg-control` (the other styles keep their fill); no shadow, no hover, no ring; the not-allowed cursor | Instant |
| **Loading** | Its action or content is on its way | Controls: busy, the label hidden (width kept), `loader` after `delay-pending`, presses ignored, focus kept. Content: skeletons after `delay-pending`. Search fields: the sway | Rows 62–63; §8.6 `search`, `loader` |
| **Error** | Its value or action failed | Fields: edge `danger-solid`, the error line (9.3). A failed message: `danger-bg` tint. A failed upload: `danger-solid` fill. Inline errors in `danger-text` with `alert-circle` | Row 28 |
| **Read-only** | It can be read and copied but not changed | Fields keep `bg-sunken` with a `border-subtle` edge (not `border-control`, which says "editable"); text `text-primary`, selectable; still a Tab stop; a copy button where copying helps. The composer becomes its read-only strip (9.3) | None |
| **Dragging** | An item is being moved | In its place: a placeholder, `bg-control` in the item's shape and radius, its content hidden. The preview under the pointer: the item drawn on `bg-overlay` with a `border-subtle` edge at `shadow-4`, no scale. Where it will land: the gap opens (lists) or a 2-px `accent-solid` drop line (editor blocks). A group it would join (a category) shows the `bg-hover` layer | Rows 64–65, 67 |
| **Dropped** | The item has landed | **The drop tint:** `accent-subtle` on the item's row, settling back to its resting fill (or `bg-selected` when it is the open channel). Rail tiles show no tint (they are filled) | Row 66 |

### 10.3 Per family

What each state looks like in each family. "Layer" means the `bg-hover` or `bg-pressed` state layer; "ring" means `ring-focus`.

| Family | Hover | Pressed | Focus | Selected or on | Disabled | Loading | Error | Read-only |
|---|---|---|---|---|---|---|---|---|
| Primary and danger buttons | `accent-solid-hover` / `danger-solid-hover` | Same fill; `shadow-pressed` | Ring | n/a | `bg-control`, `text-disabled`, no shadow | Label hidden; `loader` in `text-on-accent` / `text-on-danger` | n/a | n/a |
| Secondary button, select | Layer | Layer; `shadow-pressed` | Ring | Toggle: `bg-selected`, `accent-text` | `bg-raised`, edge `border-subtle`, `text-disabled`, no shadow | As above; `loader` in `text-primary` | Select: edge `danger-solid` | n/a |
| Soft and ghost buttons, icon buttons | Layer; content `text-primary` | Layer | Ring | Toggle: `bg-selected`, `accent-text` | `text-disabled`, no layer | As above | n/a | n/a |
| Links | Underline | `bg-pressed` behind the text | Ring in the `space-1` gutter | n/a | `text-disabled`, no underline | n/a | n/a | n/a |
| Text fields, field triggers | None (the I-beam cursor); triggers: edge `border-strong` | None | Ring; edge `focus-ring` | n/a | `bg-sunken`, edge `border-subtle`, text `text-disabled` | Search sway | Edge `danger-solid`; error line | Edge `border-subtle`; selectable |
| Composer | None | None | Ring; edge `focus-ring`; stays `shadow-2` | n/a | Send only (empty, slow mode) | Upload tiles' bars | Upload tile errors | The read-only strip |
| Checkbox, radio | Layer on the box; checked `accent-solid-hover` | `bg-pressed` / `accent-solid-hover` | Ring round the box | `accent-solid`, mark `text-on-accent` | Box edge `border-subtle`, fill `bg-control`, mark and label `text-disabled` | n/a | Box edge `danger-solid`; error line | Shown as text ("On") instead |
| Switch | Off: layer on the track; on: `accent-solid-hover` | As hover | Ring round the track | Track `accent-solid`, knob `text-on-accent` | Track `bg-control`, edge `border-subtle`, knob `text-disabled` | n/a | n/a | Shown as text instead |
| Segmented control, tabs | Layer; tab label `text-primary` | Layer | Ring on the option or tab | Raised plate / the bar, `text-primary` | `text-disabled` | n/a | n/a | n/a |
| Rows (nav, menu, line, tall, table) | Layer; nav text `text-primary` | Layer | Ring inside the row | `bg-selected`, `text-primary`; current `bg-hover` | `text-disabled`; in menus still reachable by arrows | Skeleton rows | Toned text in the row | n/a |
| Message plate | `bg-hover`; hover toolbar | n/a (the plate isn't a button) | `bg-hover` and the ring (keyboard place) | n/a | n/a | "Sending…" | `danger-bg` tint | The tombstone |
| Cards | `shadow-2`, edge `border-strong` | Layer; `shadow-1` | Ring | Choice card: `accent-subtle`, edge `accent-solid` | `text-disabled` content, no shadow change, "Coming soon" tag | Skeleton card | Toned panel inside | n/a |
| Chips and reaction chips | `bg-pressed` (filter chips) / layer (reactions); edge `border-strong` | `bg-pressed` with the layer | Ring | `accent-subtle`, `accent-border`, `accent-text` | `text-disabled` | n/a | n/a | n/a |
| Rail tiles | Layer on the tile | `bg-pressed` layer | Ring inside the tile | `accent-solid` (initials) and the active pill | n/a | n/a | n/a | n/a |

- **Disabled controls** are skipped by Tab and ignore the pointer, but screen readers list them as unavailable, and a tooltip on hover says why when permissions or a missing server part are the reason (v1, as built). Inside menus, list boxes and tabs, a disabled item stays reachable by the arrow keys so it can be read, but does nothing.
- **Loading** never blocks the whole window: there is no full-screen spinner.
- **Errors** are announced assertively, and always say what happened and what to do (§12).

### 10.4 Screen states

The seven states every screen draws (loading, empty, populated, error, offline, reconnecting, permission denied) are 9.8's screen-state frame. Offline and reconnecting keep the content readable from the cache, with the connection banner (9.5) above it.

## 11. Accessibility and keyboard

Accessibility is a requirement, not a polish pass: every component is keyboard-operable and named for screen readers **when it is built**, and the checks below prove it (focus-order walks and accessibility-tree checks through GPUI's AccessKit integration). The rules marked "as built" were learned building v1 and stay.

### 11.1 Standards

- **WCAG 2.2 AA everywhere.** Both high-contrast themes meet 7:1 for text and 4.5:1 for UI shapes (checked by `palette.py`, §2.3).
- **Targets** are at least 24 × 24 px (WCAG 2.5.8) in both densities and every window size. Controls are `size-control` (38, compact 30) and rows at least 26; anything drawn smaller gets a 24 × 24 hit area (§4).
- **Colour is never the only signal:** presence has shapes, unread has weight and the dot, mentions have the bar and the pill, errors have an icon and words, links in text are underlined, a filter chip that is on has a check.
- **Dragging is never the only way** (WCAG 2.5.7): every reorder has keys and menu items (9.4), splitters have keys (§5), and uploads have the attach button.
- **The OS settings are followed:**
  - **Reduce motion:** §7.2.5. Read from the OS at start and whenever a window becomes active. The **Animate emoji** switch (§8.8.3) adds a choice for emoji alone: off, no emoji plays, whatever the OS says.
  - **Increase contrast:** "Follow the system" switches to high-contrast light or high-contrast dark, following the appearance; an explicit theme choice still wins.
  - **Text size:** the whole type ramp scales from 90 % to 130 % (§3.2), following the OS size where the OS has one for apps, or the person's own choice: **⌘+ / ⌘− / ⌘0** step 10 %. Spacing doesn't scale; rows grow with their text (minimum heights, never fixed ones).
  - **Reduce transparency** is not read: Kizuna has no window vibrancy and nothing see-through to reduce (owner, 2026-12-08).
- **Person-coloured names** (an option, off by default) are checked for contrast on every message surface like any other text (§2.3), and colour is never their only difference: the name is always written.

### 11.2 Keyboard model

| Mechanism | Behaviour |
|---|---|
| **Regions** | **F6 / Shift-F6** cycle the panes: workspace rail → sidebar → message list → composer → right panel. Each pane remembers its last focused item. A collapsed sidebar or a sheet is still reachable with F6 (§5.1) |
| **Tab order** | Within a pane, Tab and Shift-Tab follow visual order. Composite widgets (lists, menus, the rail, tabs, segmented controls, radio groups, toolbars, grids) are **one Tab stop** with **roving focus** inside |
| **Roving focus** | Arrow keys move, Home and End jump, type-ahead letters find (channels, people, menu items), Enter and Space activate |
| **Message list** | One Tab stop. ↑ ↓ move between messages (arriving starts at the newest on screen); Page Up and Page Down by a screenful less one; Home and End to the oldest loaded and the newest; the view scrolls only when the message isn't wholly in view. Enter opens its actions; R reply, T thread, E edit (yours), + react (at 20 different reactions it announces the limit instead, §8.8.5), → into its reactions bar (a toolbar: ← → move, Enter or Space toggle, Esc back to the message), P pin, Delete (yours, with a confirmation). Esc returns to the composer (as built) |
| **Overlays** | Focus moves into the overlay and returns to its trigger on close. Esc always closes the topmost. Only modals (dialogs, sheets, the quick switcher) trap Tab and F6. While a menu, popover, dialog or sheet is open, nothing behind it is hovered, clicked or scrolled; a click outside closes it (except an alert dialog). Overlays stack in the order they opened (a menu opened from a dialog sits over it); toasts sit over them all, tooltips over everything. A closing overlay fades out (§7.3) but is closed at once: focus is already back, the window behind takes the pointer and the wheel again, and Tab never lands in it (as built) |
| **Visible focus** | Always `ring-focus` for keyboard focus, the composer included; never removed, never clipped, never colour alone (it is a shape). Pointer clicks show no ring |
| **No traps** | Outside modals, focus can always leave a widget with Tab, F6 or Esc |
| **Shortcuts** | One registry: every shortcut is rebindable (Settings → Keybindings), conflict-checked, shown in tooltips and menus, and listed on the **⌘/** sheet. Core set: ⌘K quick switcher · ⌘F search · ⌥↑ ↓ previous or next channel · ⌥⇧↑ ↓ previous or next unread · ⌘⇧A threads · ⌘⇧I inbox · ⌘⇧K all direct messages · ⌘N new message · ⌘. right panel · ⌘⇧D sidebar · ⌘, settings · ⌘/ shortcuts · ↑ in an empty composer edits your last message · Esc marks read or closes |
| **Reordering** | Every item that can be dragged (a rail tile, a channel, a category, a pin, a role) has "Move up" and "Move down" in its menu. On the rail, ⌥⇧↑ ↓ also move the focused tile (as built) |
| **Rebinding rules** | A new binding is refused when it collides with another shortcut in the same key context, isn't a real key, or is a plain character without ⌘, Ctrl or ⌥ (it would swallow typing). `secondary-` means ⌘ on macOS and Ctrl elsewhere; key caps follow each OS (`⌘/` against `ctrl-/`) |
| **Lost focus** | When a pane disappears with focus inside (the sidebar collapsing in a narrow window), focus moves to the main pane, never to nowhere |
| **Windows** | The ⌘/ sheet and other modals open inside the window that asked for them. The shortcut registry and the theme are app-wide; focus, F6 regions and open overlays belong to each window, so several windows work independently |

### 11.3 Screen readers (VoiceOver, Narrator and NVDA, Orca)

| Part of the UI | Exposed as |
|---|---|
| Workspace rail | A list of workspaces; each item its name and unread state ("Rust Tokyo, 3 mentions") |
| Sidebar | A tree: sections (expanded or collapsed) → channels with their name, privacy, unread state, mention count and muted state ("launch-plan, private, 2 mentions") |
| Message list | A list with **position in set** ("message 3,412 of 100,000", without materialising every row: only rows on screen are in the tree, each with its position in the whole channel). The keyboard's message is the list's **active descendant**, read as focused while focus stays on the list. Each item: author, time, content, edited, its state ("sending", "couldn't send"), a reactions summary ("3 reactions: party popper 12, you reacted; red heart 4; eyes 1") and the thread summary |
| Reactions | The bar is a toolbar named "Reactions". Each chip is a toggle button: "party popper, 2, you reacted" (pressed when yours), with who reacted as its description ("Aiko and you reacted with party popper", §8.8.5). An emoji the build doesn't know is named by its characters. The add chip is "Add reaction"; at 20 reactions it is unavailable, with the reason as its description |
| Composer | A multi-line text field with its value, caret and selection (synthetic text-run children), placeholder, and its slow-mode or permission state |
| Presence | Part of the person's name ("Mei Chen, online"), never a colour alone |
| Buttons and icon buttons | Role button, its name and its shortcut (`keyshortcuts`); toggles report pressed |
| Menus, dialogs, toasts | Proper roles; dialogs are modal. Toasts and new messages are announced **politely** (they never interrupt typing); errors are announced assertively |
| Live regions | "Copied", "Searching…", "Saved", the connection's state and slow mode are announced politely. Icon moments are never announced (§8.3): their words are |
| Not announced | The typing line (it would interrupt; it is readable as text), the inbox dip, the reaction burst, person colours |
| Headings and landmarks | Screen titles are headings (level 1, sections levels 2 and 3); panes are landmarks (`Navigation`, `Main`, `Complementary`) with names |
| Text | Plain strings are **not** in the tree. Text that is not already the name of its container is exposed with `a11y::text` (a `Label`). Groups of facts are lists whose items are named by what they say. Symbols are spoken as words ("✓" → "ok", keys as "Command slash") |
| Status lines | The `Status` role, so changes are announced politely (the status bar, "Opened #design") |

### 11.4 How it's verified

1. **Every `cargo nextest` run (headless, no window):**
   - every Tab stop on every Gallery page and inventory screen has a name (`every_tab_stop_on_every_screen_has_a_name`, from the names the kit records as controls draw);
   - every token pairing passes AA, and 7:1 in high contrast, in all four themes, including every text colour on every message surface: plain, hovered, jumped to, mentioned, pending (`accent-subtle`) and failed (`danger-bg`) (`contrast.rs`);
   - focus-order walks and keyboard-only drives of every component in the Gallery (T2).
2. **Accessibility-tree snapshots** from real macOS windows (`apps/kizuna-desktop/tests/a11y/*.txt`): they fail on a control or named container without a name, a focusable element with no role, a Tab stop missing from the tree, or any unreviewed change to roles, names and states. They open windows, so the owner runs them (`just a11y`); agents never do.
3. **The accessibility inspector** (Gallery → Accessibility, ⌘⌥I) shows the same tree live, with the focused node highlighted, the problems above, the OS settings in effect and text-size controls. GPUI builds the tree only while assistive technology asks for it; the app turns it on the way VoiceOver does (macOS), so the inspector and the snapshots see what a screen reader gets.
4. **Each phase:** a manual VoiceOver pass on macOS with a short scripted checklist (send a message, reply in a thread, react, switch channel, open settings), keyboard only.
5. **At V3 and V4.6** (macOS first, owner 2026-12-08): NVDA on Windows and Orca on Linux, plus a review against the WCAG 2.2 AA checklist.

## 12. Voice and tone

Washi's voice is a friend who is good at this: **warm, calm and plain**. It says what happened and what to do, in everyday words, and then gets out of the way. It never rushes, scolds or celebrates for you.

### 12.1 Rules

- **Plain and short.** Short sentences and everyday words; no jargon, codes or internal names. "Couldn't send. Try again." not "Message delivery failed (error 503)".
- **Talk to the person.** "You" and "your"; the app doesn't call itself "we" or "Kizuna" in running text. Contractions are fine ("couldn't", "you're").
- **Sentence case everywhere:** buttons, menus, headings, tabs. No ALL CAPS, no Title Case.
- **Name the action.** Buttons say what happens ("Delete channel", "Send invite"), never "OK" or "Yes". The confirming button of a question repeats its verb.
- **Confirmations state the consequence** plainly: "Delete #launch-plan? Its 1,204 messages will be gone for everyone."
- **Errors:** what happened, then what to do; never blame. "This file is over 100 MB. Try a smaller one." Technical detail (error and trace IDs) goes behind "Details", never in the headline.
- **Waiting** uses an ellipsis and the present tense: "Sending…", "Searching…", "Reconnecting…". If it runs long, say so kindly: "Taking longer than usual."
- **Success is quiet.** Most successes need no words: the result is the feedback (the message appears, the switch moves). When words help, one or two: "Saved", "Copied", "Invite sent".
- **No exclamation marks** in system text. Emoji only in friendly empty states and first-run welcomes, never in errors, warnings or confirmations.
- **Names over roles.** Say who: "Aiko reacted", "Ask an admin of Kizuna Core", not "a user" or "the administrator".
- **Numbers** are numerals with their noun: "3 replies", "12 new messages", "1 reply"; times are relative when recent ("2 h ago"), exact in tooltips.
- **Coming soon** is honest and brief: "Voice calls are coming soon." No dates and no promises.

### 12.2 By moment

| Moment | Tone | Example |
|---|---|---|
| Empty | An invitation, warm | "No messages yet. Say hello 👋" · "Nothing in your inbox. Mentions and replies will land here." |
| Waiting | Calm, present tense | "Sending…" · "Waiting for your browser…" · "Taking longer than usual." |
| Success | Quiet, often silent | "Saved" · "Copied" |
| Error | Plain, kind, with a way out | "Couldn't send. Try again." · "Couldn't load this channel. Check your connection and try again." |
| Offline | Reassuring: nothing is lost | "You're offline. Messages will send when you're back." |
| Permission | Clear about who can help | "You can read #deploys but not post. Ask an admin of Kizuna Core." |
| Destructive question | Direct, with the cost | "Leave Kizuna Core? You'll need a new invite to come back." |
| Limits | Factual, with the next step | "Slow mode is on. You can send again in 12 s." |

## 13. From language to code

This document is the source; code follows it. A change lands here first, then in the generators, then in the kit. The kit is `client/ui-kit` v2, rebuilt from scratch: its plan is V1.K in `docs/CLIENT-WORK.md` and its tasks are the K lane in `docs/CLIENT-WORKLIST.md`. "Planned" names the task that builds a part; nothing marked planned exists yet.

| Part | How this document becomes code | Status |
|---|---|---|
| **Generated tokens** | `docs/design/palette.py` (colour, §2) and `docs/design/tokens.py` (type, space, size, radius, layout, density, depth, motion and icon motion, §3–§8) write `docs/design/design-tokens.json` v2, `contrast-report.txt` and `design-language.html`. `tokens.py --check` fails when this document and the generated values differ | Built (D1–D7, D10) |
| **Tokens in Rust** | The kit's tokens (`ui-kit/src/tokens`) are generated from `design-tokens.json`. A snapshot test fails if any value differs from `docs/design/design-tokens.json`, and the §2.3 contrast checks run again in Rust for all four themes | Planned (K1) |
| **Four themes** | Light, dark, high-contrast light and high-contrast dark, each a `Theme` holding the §2 semantic tokens only (never a scale step). The theme follows the OS appearance and its increase-contrast setting, and an explicit choice in Settings → Appearance wins. A change swaps at once in one redraw (§7 row 17). The theme carries the density, so every **D** token resolves through it (§6) | Planned (K1) |
| **Motion tokens on the theme** | Every duration, delay, easing and spring of §7.2, and §8.6's icon values, are fields of `Theme`, so tests set them to zero and every animation draws its end state (§7.4). Springs, `Presence`, caller-owned transition state, the reduced fade and loops are the kit's motion module | Planned (K1 tokens, K4 module) |
| **Shadows** | Each level's `Vec<BoxShadow>` (§4.1) is built once per theme and handed out by reference; no view builds a shadow while drawing. The high-contrast themes get their edges and outlines from the same builder | Planned (K1) |
| **Icons** | The `Icon` enum: one variant per file in `ui-kit/assets/icons/`, with `ALL`, `name()` and `path(size)`, which picks the stroke band (§8.2) from the size token. The asset source serves each icon at `icons/<band>/<name>.svg`, rewriting the stroke once per icon, band and size (§8.5). Micro-animations run in `IconMoment` (§8.6) | Planned (K1 enum, K10 moments) |
| **Components** | Every §9 entry, built to the kit rules (V1.K): from tokens only, with the §10 states from one press core, and joining the kit with a Gallery page, an accessibility test, shots and a registry entry. Code copied from gpui-base sits in `ui-kit/src/vendored/` under its Apache-2.0 notice | Planned (K2, K11–K23; copied widgets K21) |
| **Boundary checks** | `cargo xtask check-boundaries` fails, outside the kit, on raw sizes, colours and durations, and on `with_animation`; `deny.toml` bans gpui-component and gpui-base everywhere; v2 files stay at 500 lines or less | Planned (T1) |
| **Gallery** | Every component on its own page, in every state, in all four themes and at both densities, with each §7.3 moment playable. A component registry makes a missing component fail a test | Planned (K3) |
| **Shots and accessibility** | `just shots` draws the Gallery for review against this document. Headless checks prove that every Tab stop has a name, roles are right and contrast holds (§11.4). Real-window accessibility snapshots stay owner-run | Planned (T2) |
