# Kizuna: Design Language v2 (desktop)

> **Personality:** warm, unhurried, kind, crafted: **Washi** (和紙, hand-made paper), a well-kept notebook you share with the people you work and play with · **Accent:** tea-green teal (OKLCH hue 192) on warm paper neutrals (hue 72) · **Theme:** follows the OS: light and dark designed equally, each with a high-contrast version (four themes, one palette)
> **Implementation:** `client/ui-kit` v2 design tokens, generated from `docs/design/design-tokens.json` v2, which is built from `docs/design/palette.json` (colour, §2) and this document. No view ever uses a raw colour, size or duration; it uses a token from this document. Identity chosen by the owner from three directions in [`docs/design/identity/`](design/identity/README.md) (Q1, 2026-12-08), with Sumi's compact spacing as the compact density and Matsuri's person-coloured names (an option) and reaction burst borrowed.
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
| `bg-sidebar-translucent` | `#faf5efcc` | `#12100eb2` | `#fefaf7` | `#000000` | Sidebar and rail over window vibrancy; opaque fallback is bg-sidebar. |
| `scrim` | `#1c150c66` | `#00000099` | `#1c150c66` | `#000000cc` | Backdrop behind modals. |
| `rim-light` | `#ffffff00` | `#ffffff0f` | `#ffffff00` | `#ffffff1a` | Top-edge highlight on raised surfaces in dark themes. |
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
| `focus-ring` | `#007c79` | `#48c7c3` | `#005351` | `#81ede8` | 2 px keyboard focus ring with a 2 px offset (3:1). |
| `mention-bg` | `#eaf9f8` | `#002322` | `#eaf9f8` | `#02201f` | Row of a message that mentions you, with an accent-solid bar on its left edge. |
| `mention-pill-bg` | `#cff0ee` | `#003432` | `#cff0ee` | `#004140` | The inline @name or @here pill. |
| `mention-pill-text` | `#003634` | `#d1f8f5` | `#002b2a` | `#ffffff` | Text of the @name pill. |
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

New in v2: `bg-highlight`, `text-selection`, `accent-border`, `mention-pill-bg`, the `-bg` and `-border` of every status, the whole `info` set, `code-bg`, `code-keyword`, `code-string`, `code-comment`, `avatar-self` and `name-1` … `name-self`.

### 2.3 Rules

- **Contrast (WCAG 2.2).** Text is at least 4.5:1, and UI parts (control outlines, the focus ring, solid fills, presence shapes, status dots) at least 3:1. The high-contrast themes ask for 7:1 and 4.5:1. Translucent tokens are checked laid over each surface they are drawn on. `palette.py` checks 209 pairs per theme (836 in all) and exits 1 if any fails; `text-disabled` and the decorative status borders are exempt.
- **Every surface a message sits on** is checked for `text-primary`, `text-secondary`, `text-muted`, `accent-text` and every `name-*`: `bg-app`, `bg-raised`, `bg-highlight` and `mention-bg`, each plain and hovered (`bg-hover` over it). That covers the plain message, the hovered one, the one you jumped to, the one that mentions you, and the thread pane on either `bg-app` or `bg-raised`.
- **Hover moves away from the text.** `accent-solid-hover` and `danger-solid-hover` change in the direction that makes the text on them stronger: deeper under white text (light, and danger in dark), lighter under dark text (the accent in dark). Contrast never drops on hover.
- **Mentions of you:** the row is `mention-bg` with an `accent-solid` bar on its left edge (colour plus shape); the @name itself is a pill, `mention-pill-text` on `mention-pill-bg`, for anyone mentioned.
- **Jumping to a message** (a link, search result, pin or reply) tints it `bg-highlight`, a warm marker colour kept apart from the accent, which then fades away (timing in §7).
- **Unread** is a bold name in `text-primary`; the **mention count** is an `accent-solid` pill with `text-on-accent`. Muted channels drop to `text-muted` and never show a pill unless you were mentioned.
- **The accent means you, action or attention.** It is never used for decoration, branding flourishes or large fills; steps 9–10 cover small areas only.
- **Status colours mean status.** Green, amber, red and blue are never decoration, and people hues never stand in for status.
- **People colours are identity, not meaning.** A person's colour is always beside their name or initials, never on its own. Person-coloured names are off by default; when on, they apply to sender names in the message list and the thread pane only (the sidebar, member list and menus keep `text-primary`). Your own name and fallback avatar use the reserved accent hue.
- **One palette.** No saturation setting, no custom accent, no per-workspace theme colours. Colour comes only from tokens: no raw hex, `rgb()` or `hsla()` in views, and no gradients.
- **GPUI:** colours are `Hsla`, converted once from the hex here when the theme is built. Translucent tokens are fills with alpha over the surface; the checker composites them in gamma-encoded sRGB, as browsers do. Divs have no transforms, so colour and opacity carry most state changes.

## 3. Typography

| Role | Family | Size / line height | Weight | Use |
|---|---|---|---|---|
| Display | Sans | 30 / 36 | 700 | Onboarding, empty states |
| Title 1 | Sans | 24 / 30 | 650 | Modal and settings titles |
| Title 2 | Sans | 20 / 26 | 600 | Section headers |
| Title 3 | Sans | 16 / 22 | 600 | Channel header name, panel titles |
| Body | Sans | **14 / 20** | 400 | Messages (comfortable), most UI text |
| Body strong | Sans | 14 / 20 | 600 | Author names, unread channels |
| Small | Sans | 13 / 18 | 400 | Sidebar items, secondary text, compact density body |
| Caption | Sans | 12 / 16 | 500 | Timestamps, badges, hints (tabular numbers) |
| Micro | Sans | 11 / 14 | 600 | Unread pills, keyboard hint caps |
| Code | JetBrains Mono | 13 / 20 | 400 | Inline code, code blocks |

- **Fonts:** *Sans* is **SF Pro on macOS** (the system font: what macOS draws its own text with, tuned for its screens; chosen 2026-12-04 because Inter at 14 px read lighter and softer beside native apps) and **Inter on Windows and Linux**. Code is JetBrains Mono everywhere. Inter and JetBrains Mono are SIL OFL 1.1, **bundled in the binary** (no system dependency; Inter only in the Windows and Linux builds), subset to Latin + Latin Extended + common symbols and stored deflated; emoji use the OS colour emoji font.
- Tabular figures (`tnum`) for timestamps, counts and latencies, so columns don't jitter.
- Hierarchy comes from **weight and colour first, size second**. The message list uses only Body, Body strong and Caption.
- Minimum UI text is 11 px (Micro), for pills only. Readable content is never below 13 px.
- User font-size setting scales the whole type ramp (90 %–130 %).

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
| `size-icon-sm` | 14 | Inline with Small text: reply quote, read check, toned text |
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
| Pane header | `layout-header` | 58 **D** | fixed | Title (§3), topic in Small `text-muted` after a 1-px divider, actions on the right; padding 20 left, 12 right |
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
| Message text | §3 Body | §3's compact body (D2) |
| Sidebar row text | §3's row role | §3's compact row role (D2) |

- **Grouping window:** consecutive messages by one author within 5 minutes form a run, in both densities.
- **The compact message keeps its avatar column** (28 px, beside the text, as in Sumi); it is no longer inline with the name as in v1.
- Gaps between people come out the same as Sumi's: 4 + 4 + 4 = 12 px in compact, against 6 + 8 + 6 = 20 px in comfortable.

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
| **Send a message** (optimistic) | Appears instantly at 85 % opacity (`opacity-pending`: as faint as every text colour allows while passing AA, 7:1 in high contrast) with "Sending…" under it (queued while offline: the same, with the queued note); on the server ack the note goes and the message eases to 100 %. On failure: a `danger` icon plus Retry, with **no shake** | `duration-base`, `ease-standard` |
| **New incoming message** (at bottom) | Fades in and rises 4 px (scrolled up: no motion; the "N new messages" pill counts it) | `duration-fast`, `ease-enter` |
| **New messages while scrolled up** | "N new messages ↓" pill slides up 8 px from the composer edge; clicking it scrolls smoothly to the first unread | `spring-gentle` |
| **Reaction added** | Emoji pops (SVG scale 0.6 → 1, slight overshoot); its count rolls vertically | `spring-bouncy`; count `duration-fast` |
| **Typing indicator** | Three dots in a wave (opacity 0.3 → 1, 2-px lift), staggered 150 ms, synced app-wide | `duration-loop`, `repeat_synced`, 60 fps |
| **Unread pill appears / changes** | Appears by growing from 0 (bouncy); count changes roll up 8 px | `spring-bouncy` / `duration-fast` |
| **Presence changes** | Colour and shape cross-fade; when someone in your DMs comes **online**, one soft ring ripples out once (never loops) | `duration-moderate` |
| **Hover a card or attachment** | Lifts 1 px, level 1 → 2 | `duration-fast`, `ease-standard` |
| **Press a button** | Sinks: `shadow-pressed` plus 1 px down; springs back on release | `spring-snappy` |
| **Menu / popover** | Fades in and travels 4 px from its anchor side; exits fade only | `duration-fast` `ease-enter`; exit `duration-instant` `ease-exit` |
| **Tooltip** | Fades after a 400 ms hover delay; instant between neighbouring tooltips | `duration-instant` |
| **Right panel** (thread, members) | Beside the main pane: grows from nothing to its width as its content (always full width, so nothing reflows) slides in from the right; over the main pane: slides in its full width from the window's right edge as the scrim fades in. Closing runs it backwards; a closing panel takes no clicks. Only opening and closing move: dragging its splitter or resizing the window follows at once, and a panel that moves from beside the main pane to over it (the window narrowed) stays open | `spring-gentle` |
| **Modal / quick switcher** | Scrim fades; dialog rises 8 px and fades | `spring-gentle`; exit 180 ms `ease-exit` |
| **Sheet** | Slides in from the window's edge, its full width (compact windows: from the bottom, its full height), and fades; exits fade with its scrim | `spring-gentle`; exit 180 ms `ease-exit` |
| **Toast** | Rises 16 px from bottom-right; auto-dismiss fades with 8 px drift | `spring-gentle`; exit `duration-base` `ease-exit` |
| **Connection banner** | Slides down from under the title bar, pushing content gently (never overlapping it) | `spring-gentle` |
| **Channel switch** | Cross-fade of the message pane only (no slide, so reading stays calm); the sidebar selection bar glides to the new row | `duration-fast`; bar `spring-snappy` |
| **Workspace switch** | Shared-axis: the pane slides 24 px in the direction of the rail order and cross-fades | `duration-slow`, `ease-standard` |
| **Sidebar collapse / resize** | Collapsing and showing it (and a compact window's sidebar opening over the main pane) move like the right panel, from the left, out from behind the rail; dragging the splitter follows the pointer directly | `spring-gentle` |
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

- `client/ui-kit/src/tokens.rs`: the scales and semantic tokens above as Rust constants; a `Theme` struct (`light`, `dark`, `high_contrast`) holding semantic tokens only. A snapshot test (`client/ui-kit/tests/tokens_match_design.rs`) fails if any value differs from `docs/design/design-tokens.json`, and `contrast.rs` re-runs the 129 WCAG checks in CI (translucent fills are composited over the surface they sit on before measuring).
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
