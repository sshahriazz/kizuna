# Kizuna design language v2 · identity part: Washi (和紙)

> **Washi** (和紙, hand-made paper): warm, unhurried, kind, crafted; a well-kept notebook you share with the people you work and play with. **Accent:** tea-green teal (OKLCH hue 192) on warm paper neutrals (hue 72).
> **A part of** [docs/04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md): the shared rules, names and uses are there (§0 says what a part holds); this part gives Washi's values and its own wishes. Generator inputs: `docs/design/identities/washi.py` and `washi_*.py`. D0 page: [`docs/design/identity/washi.html`](design/identity/washi.html), the page the owner chose from (Q1, 2026-12-08).
> **Status:** filled (D11), moved from docs/04's one-identity v2.0 draft (D1–D8, D10) and checked against its D0 page again on 2026-12-09 (§1); every number is checked by `tokens.py --check`. The icon weight (§8), Phosphor regular, was approved by the owner on 2026-12-09. Signed off by the owner with docs/04 v2.0 on 2026-12-09 (Q2).

## 1. Personality and principles

Washi is sheets of warm paper laid on each other, written on in ink, with one calm colour.

- **Paper, not glass.** Surfaces are sheets of warm paper laid on each other. Depth comes from soft, low shadows and a hairline edge, never from blur, glow or gradients (§5).
- **One calm colour.** Tea-green marks only the three things docs/04 §1.3 names: you, what you can act on, and what needs you.
- **Room to breathe.** Comfortable spacing is generous between people (§6).
- **Soft, settling motion.** Things ease in and settle, like paper landing on a desk (§7). The one burst of delight, a new reaction, was borrowed from Matsuri.
- **Voice.** Washi's voice is a friend who is good at this: warm, calm and plain (docs/04 §12 gives the shared rules).

### From the D0 page to the shared rules

Washi's values came from docs/04's one-identity v2.0 draft, which was drawn from this page. On 2026-12-09 the part was checked against the page again (the page is the spec, owner); where they differed with no hard reason, the part now follows the page. Each item has its own line.

**Now as on the page** (2026-12-09):

- **Timestamps and file details** are `caption` at 400, as the channel draws them; the ramp's 600 stays for counts, category labels and the day divider through the shared variants (§3). Matsuri's page had the same split, settled by the owner in the channel's favour.
- **The workspace name** is 19 px, through `title`'s workspace size (§3), not the channel title's 20.
- **`small`** is 400, as the channel draws it (the topic, file details, the account strip); a file's name and a thread summary's count are 700, and a reaction's count is 700 against the 600 of the other counts, through `small`'s file-name and thread weights and `caption`'s reaction weight (§3).
- **The channel header's hash** is `accent-text`, the page's tea-green, through `text-header-glyph` (§2). docs/04 §1.3 counts where you are as yours, so the accent still marks only you, what you can act on and what needs you; Matsuri and Sumi set the token to `text-muted`, the glyph they drew, so their headers don't change.
- **Icon buttons** rest in `text-secondary`, and **a continuation** has no space above it, so a run reads as one block (docs/04 §8.3, §9.6: every D0 page draws both).
- **No rim light** in dark: the page drew none (§5).
- **The dark mention row and pill** are `accent.2` and `accent.4`, the page's; they pass every check.
- **The bell** swings from 17° over 700 ms: the page's 700 ms, with its first swing at about 14° as drawn; the later swings follow the shared decay (docs/04 §8.6), a little smaller than the page's −10°, 6°, −3°.
- **Reaction emoji** sit in a 16-px box (14 compact), the page's.
- **The typing line** is set at `caption`'s size, 12.5 px, at 400 with the names at 600, through `small`'s typing variants (§3); its dots are 5 px, 3 apart (§6).
- **Presence marks** on the 24-px DM avatars are 11 px, the page's (`size-presence-row`; 9 compact, as Sumi's compact, §6).
- **Motion values the page draws** (§7, 2026-12-09): a message fades in over 200 ms (`duration-arrive`) and a pane's content 60 ms after its surface (`delay-content`); the toast rises 12 px and the pill travels 8 (`move-toast`, `move-pill`); the reduced fade is 100 ms in and 80 out (`duration-reduced`), and under reduce motion the bell, the send arrow and the inbox tint `accent-text` over 120 ms and hold it 480 (`duration-tint`, `duration-tint-hold`).
- **Section rows** are 22 tall and **the pane header** starts 18 px from its leading edge, as every D0 page draws them (docs/04 §4, §9.4, §9.5).
- **Corners** are the page's, through the component radii (§4): buttons and the file tile 12, the send button 12, rows 11, menus and popovers 20 (`radius-lg`), the composer 18, and toasts a pill.
- **The composer** is the page's: its own softer shadow (`shadow-composer`, §5), its field padded 11 above, 14 at the sides and 4 below (`space-composer-field`, §6), and a 32-px send button (`size-send`).
- **The sidebar** is 250 wide and its nav rows 1 px apart, the page's (`layout-sidebar`, `space-row-gap`, §6).

**Kept, for a hard reason:**

- **People hues.** 200 sat 8° from the accent and the shared rules keep every person 50° from yours, so a person's colour never reads as you (§2, People).
- **High-contrast `accent-border`.** The page's (1.7:1 on white) is under the 4.5:1 its own page promises for borders; the part's is 5.8:1 and 7.3:1.
- **State layers** are translucent ink, not the page's opaque steps, so one hover works over every surface (cards, menus, tinted messages) and is checked on each; light hover lands a shade paler than the page's.
- **Dark `text-muted`** is L 0.74, not the page's 0.71, which fails 4.5:1 on pressed rows (4.2:1).
- **Light `bg-sunken`** is a hair below the sidebar, which the page made equal: the shared rules need six distinct surfaces; the difference is invisible.
- **High contrast has no soft shadows**, only edges and an outline (docs/04 §4.1).
- **Hover, press and switches are instant** (owner): the page's 120-ms hover, 70-ms press, 80-ms draft clear and the add-reaction face's hover lift are gone.
- **The reaction burst**, which the page didn't draw, is shared (owner).
- **Compact density** is shared (owner): Washi wears Sumi's compact spacing (§6), not the page's compact column.
- **Title tracking** −1 % is a wish: GPUI has no letter spacing (§3).
- **Icons** are Phosphor regular, not the page's Tabler (owner, §8); **window corners** are the OS's.
- **The send glyph** is 18 px (`size-icon-send`), not the page's 17: GPUI places an icon on whole device pixels, so an odd glyph in an even button sits half a pixel off centre at 1×.

## 2. Colour

Values come from `docs/design/identities/washi_colour.py` through `palette.py`; the tables below are `python3 docs/design/palette.py --markdown washi`. docs/04 §2 gives the names, the step roles, the uses and the contrast rules.

### Scales

Every scale uses the same lightness ladder per base theme, so step *n* has the same job and about the same lightness in every hue; chroma tapers towards both ends, and a few of steps 9–12 are tuned where a contrast pair needs it. Chroma is reduced where a colour would fall outside sRGB, keeping hue and lightness. The high-contrast themes start from the light or dark scales and replace the values that need to be stronger (listed in `washi_colour.py`, `HC`).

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

### People

Washi's people hues were 30, 75, 140, 200, 255 and 320; 200 sat 8° from the accent, so it became 350, and 320 moved to 305 to keep the spacing even.

**Sixteen hues (G39, owner decision 15, 2026-12-18).** Slots 1 to 6 keep the hues above; ten more sit between them, named for the dyes and flowers of the paper's world: Bellflower 272, Wisteria 288, Mulberry 320, Peony 335, Camellia 10, Persimmon 45, Chestnut 60, Mustard 91, Willow 107 and Bamboo 124 (one in the narrow Rose–Terracotta gap, three in the wide Ochre–Moss one). Neighbours sit 15° to 20° apart. They take the same lightness and chroma as the six, so every pair below passes as before; the table lists them in hue order, going round from the accent, as Settings → Profile's colour choice does.

| Slot | Hue | Colour | Avatar fill | Name |
|---|---|---|---|---|
| 4 | 255 | Blue | `avatar-4` | `name-4` |
| 7 | 272 | Bellflower | `avatar-7` | `name-7` |
| 8 | 288 | Wisteria | `avatar-8` | `name-8` |
| 5 | 305 | Plum | `avatar-5` | `name-5` |
| 9 | 320 | Mulberry | `avatar-9` | `name-9` |
| 10 | 335 | Peony | `avatar-10` | `name-10` |
| 6 | 350 | Rose | `avatar-6` | `name-6` |
| 11 | 10 | Camellia | `avatar-11` | `name-11` |
| 1 | 30 | Terracotta | `avatar-1` | `name-1` |
| 12 | 45 | Persimmon | `avatar-12` | `name-12` |
| 13 | 60 | Chestnut | `avatar-13` | `name-13` |
| 2 | 75 | Ochre | `avatar-2` | `name-2` |
| 14 | 91 | Mustard | `avatar-14` | `name-14` |
| 15 | 107 | Willow | `avatar-15` | `name-15` |
| 16 | 124 | Bamboo | `avatar-16` | `name-16` |
| 3 | 140 | Moss | `avatar-3` | `name-3` |
| you | 192 | Tea-green (the accent) | `avatar-self` | `name-self` |

Each theme uses one lightness and chroma for all avatar fills and one for all names, so every person is equally readable: avatars L 0.52 / C 0.10 (light), 0.50 / 0.09 (dark), 0.38 / 0.09 (both high-contrast themes); names L 0.46 / C 0.11 (light), 0.80 / 0.09 (dark), 0.36 / 0.10 (high-contrast light), 0.88 / 0.07 (high-contrast dark).

### Values

State layers are warm ink in the light themes and warm white in the dark ones. `shadow-ink` is warm brown in light and black in dark. `bg-highlight` is a warm marker tint.

**Presence marks** take their own lightness where the colour they followed (the status solid, or `neutral.9` for offline) fell under 3:1 (4.5:1 in high contrast) on a ground a mark's ring is cut into, a hovered, pressed or selected row included (docs/04 §10.3, *Presence marks: contrast decides*; K18, 2026-12-10). Only the lightness moves, by the least that passes on every ground (the hardest is a pressed selected row); hue and chroma are kept: light `presence-online` L 0.560 → 0.555 (`#3b8841` → `#39863f`) and `presence-idle` 0.640 → 0.575 (`#bf7b0f` → `#a76900`); high-contrast dark `presence-online` 0.800 → 0.805 (`#7bd77f` → `#7dd881`); dark `presence-dnd` 0.560 → 0.645 (`#c0453b` → `#de6054`), high-contrast dark 0.780 → 0.830 (`#fb998c` → `#ffb0a5`); `presence-offline` light 0.600 → 0.570 (`#877f75` → `#7e766c`), dark 0.600 → 0.625 (`#877f75` → `#8f867c`), high-contrast dark 0.760 → 0.820 (`#b5b0aa` → `#c8c3bd`). Every other presence value follows its status solid, as before.

| Token | Light | Dark | HC light | HC dark |
|---|---|---|---|---|
| `bg-rail` | `#f4eee7` | `#0e0c09` | `#faf5ef` | `#000000` |
| `bg-sunken` | `#f7f1eb` | `#110e0b` | `#fefaf7` | `#000000` |
| `bg-sidebar` | `#faf5ef` | `#12100e` | `#fefaf7` | `#000000` |
| `bg-app` | `#fefaf7` | `#191512` | `#ffffff` | `#090705` |
| `bg-raised` | `#fffdfa` | `#211d18` | `#ffffff` | `#14110e` |
| `bg-overlay` | `#fffffe` | `#28241e` | `#ffffff` | `#181512` |
| `scrim` | `#1c150c66` | `#00000099` | `#1c150c99` | `#000000cc` |
| `rim-light` | `#ffffff00` | `#ffffff00` | `#ffffff00` | `#ffffff00` |
| `shadow-ink` | `#5c3c18` | `#000000` | `#5c3c18` | `#000000` |
| `bg-hover` | `#372b1d0e` | `#f9f4ee0f` | `#372b1d1a` | `#f9f4ee1f` |
| `bg-control` | `#372b1d13` | `#f9f4ee14` | `#372b1d12` | `#f9f4ee1a` |
| `bg-pressed` | `#372b1d1c` | `#f9f4ee1f` | `#372b1d29` | `#f9f4ee2e` |
| `bg-selected` | `#cff0ee` | `#002b2a` | `#dcf5f4` | `#023634` |
| `bg-highlight` | `#feefcb` | `#31240e` | `#fdeab6` | `#2e1e01` |
| `text-selection` | `#007c7938` | `#48c7c352` | `#007c794c` | `#48c7c366` |
| `border-subtle` | `#dbd4cc` | `#3a342e` | `#787068` | `#777069` |
| `border-edge` | `#dbd4cc` | `#3a342e` | `#787068` | `#777069` |
| `border-strong` | `#cdc5bb` | `#49423b` | `#534c44` | `#a49d95` |
| `border-control` | `#877f75` | `#877f75` | `#4d463e` | `#b0aaa1` |
| `text-primary` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` |
| `text-secondary` | `#47413a` | `#c4bcb3` | `#28231e` | `#ebe7e2` |
| `text-muted` | `#635c54` | `#b0aaa1` | `#3c3731` | `#dcd6d0` |
| `text-header-glyph` | `#006966` | `#73d8d4` | `#004745` | `#97e9e5` |
| `text-disabled` | `#b5aca3` | `#615951` | `#b5aca3` | `#615951` |
| `accent-solid` | `#007c79` | `#48c7c3` | `#005351` | `#7be6e2` |
| `accent-solid-hover` | `#006c6a` | `#6dd9d5` | `#004140` | `#aef4f0` |
| `accent-subtle` | `#dcf5f4` | `#002322` | `#dcf5f4` | `#002322` |
| `accent-border` | `#84d7d4` | `#004f4d` | `#16716f` | `#51b0ad` |
| `accent-edge` | `#84d7d4` | `#004f4d` | `#16716f` | `#51b0ad` |
| `accent-text` | `#006966` | `#73d8d4` | `#004745` | `#97e9e5` |
| `text-on-accent` | `#ffffff` | `#12100e` | `#ffffff` | `#000000` |
| `focus-ring` | `#007c79` | `#48c7c3` | `#005351` | `#81ede8` |
| `mention-bg` | `#eaf9f8` | `#011b1a` | `#eaf9f8` | `#02201f` |
| `mention-pill-bg` | `#cff0ee` | `#002b2a` | `#cff0ee` | `#004140` |
| `mention-pill-text` | `#003634` | `#d1f8f5` | `#002b2a` | `#ffffff` |
| `unread-dot` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` |
| `badge-bg` | `#007c79` | `#48c7c3` | `#005351` | `#7be6e2` |
| `badge-text` | `#ffffff` | `#12100e` | `#ffffff` | `#000000` |
| `code-bg` | `#f7f1eb` | `#110e0b` | `#fefaf7` | `#000000` |
| `code-text` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` |
| `code-muted` | `#635c54` | `#b0aaa1` | `#3c3731` | `#dcd6d0` |
| `code-inline-bg` | `#f7f1eb` | `#110e0b` | `#fefaf7` | `#000000` |
| `code-inline-text` | `#24201a` | `#f2ece4` | `#0e0b07` | `#ffffff` |
| `code-keyword` | `#006966` | `#73d8d4` | `#004745` | `#97e9e5` |
| `code-string` | `#2c6a31` | `#91d993` | `#18491c` | `#a9ebab` |
| `code-comment` | `#696259` | `#b0aaa1` | `#3c3731` | `#cfcac4` |
| `success-bg` | `#dff7de` | `#0b240d` | `#dff7de` | `#0b240d` |
| `success-border` | `#9fd7a0` | `#1a511f` | `#9fd7a0` | `#1a511f` |
| `success-text` | `#2c6a31` | `#91d993` | `#18491c` | `#a9ebab` |
| `success-solid` | `#3b8841` | `#5bb661` | `#236228` | `#7bd77f` |
| `warning-bg` | `#ffecd6` | `#2c1800` | `#ffecd6` | `#2c1800` |
| `warning-border` | `#efbb80` | `#5f3a00` | `#efbb80` | `#5f3a00` |
| `warning-text` | `#875814` | `#f9be78` | `#5d3904` | `#ffcd94` |
| `warning-solid` | `#bf7b0f` | `#f0a646` | `#7b4c00` | `#ffbb69` |
| `danger-bg` | `#ffeae6` | `#360f0b` | `#ffeae6` | `#360f0b` |
| `danger-border` | `#ffaea3` | `#77211c` | `#ffaea3` | `#77211c` |
| `danger-text` | `#a8372e` | `#f8a59a` | `#791a16` | `#ffbfb6` |
| `danger-solid` | `#bd3931` | `#c0453b` | `#94221d` | `#fb998c` |
| `danger-solid-hover` | `#a82e27` | `#af3d34` | `#791a16` | `#ffbfb6` |
| `text-on-danger` | `#ffffff` | `#ffffff` | `#ffffff` | `#000000` |
| `info-bg` | `#e3f1ff` | `#081f33` | `#e3f1ff` | `#081f33` |
| `info-border` | `#98ccfd` | `#134671` | `#98ccfd` | `#134671` |
| `info-text` | `#13619d` | `#95cafc` | `#003f6d` | `#b2d9ff` |
| `info-solid` | `#2376b9` | `#63aaec` | `#005590` | `#85c4ff` |
| `presence-online` | `#39863f` | `#5bb661` | `#236228` | `#7dd881` |
| `presence-idle` | `#a76900` | `#f0a646` | `#7b4c00` | `#ffbb69` |
| `presence-dnd` | `#bd3931` | `#de6054` | `#94221d` | `#ffb0a5` |
| `presence-offline` | `#7e766c` | `#8f867c` | `#56524d` | `#c8c3bd` |
| `text-on-avatar` | `#ffffff` | `#ffffff` | `#ffffff` | `#ffffff` |
| `avatar-1` | `#9a5146` | `#8f4e44` | `#6a2d24` | `#6a2d24` |
| `avatar-2` | `#8a5f18` | `#815b1f` | `#5b3b00` | `#5b3b00` |
| `avatar-3` | `#48773e` | `#46703d` | `#254e1c` | `#254e1c` |
| `avatar-4` | `#3f6aa1` | `#3e6596` | `#1d4371` | `#1d4371` |
| `avatar-5` | `#765997` | `#6f558c` | `#4e3468` | `#4e3468` |
| `avatar-6` | `#934f71` | `#894d6a` | `#642c49` | `#642c49` |
| `avatar-7` | `#5564a2` | `#515f97` | `#323e72` | `#323e72` |
| `avatar-8` | `#665f9f` | `#615a94` | `#41396f` | `#41396f` |
| `avatar-9` | `#82558d` | `#7a5283` | `#573160` | `#573160` |
| `avatar-10` | `#8c5180` | `#834f78` | `#5f2e55` | `#5f2e55` |
| `avatar-11` | `#994f5c` | `#8e4c57` | `#692b37` | `#692b37` |
| `avatar-12` | `#985535` | `#8d5136` | `#683014` | `#683014` |
| `avatar-13` | `#925a25` | `#885629` | `#643500` | `#643500` |
| `avatar-14` | `#7e6612` | `#76611b` | `#524000` | `#524000` |
| `avatar-15` | `#706c1b` | `#696621` | `#484500` | `#484500` |
| `avatar-16` | `#5d722c` | `#596c2e` | `#384a06` | `#384a06` |
| `avatar-self` | `#007976` | `#007270` | `#004d4b` | `#004d4b` |
| `name-1` | `#8b3c31` | `#f2a89b` | `#68231b` | `#ffc9bf` |
| `name-2` | `#774f00` | `#e0b67b` | `#543600` | `#f3d2a4` |
| `name-3` | `#336627` | `#9fcc95` | `#1b490f` | `#c0e3b8` |
| `name-4` | `#285994` | `#97c1f7` | `#113d70` | `#bedaff` |
| `name-5` | `#674689` | `#cbafed` | `#4a2d66` | `#e2ccfd` |
| `name-6` | `#843b61` | `#eba6c6` | `#622344` | `#fcc5de` |
| `name-7` | `#435295` | `#a9bbf8` | `#2c3771` | `#cad6ff` |
| `name-8` | `#564c91` | `#bab5f5` | `#3c326e` | `#d5d2ff` |
| `name-9` | `#73417e` | `#d8abe2` | `#53295d` | `#edc9f5` |
| `name-10` | `#7c3d70` | `#e3a8d5` | `#5b2552` | `#f6c7ea` |
| `name-11` | `#8a3a4a` | `#f1a6b0` | `#672131` | `#ffc6ce` |
| `name-12` | `#89401c` | `#efac8d` | `#662703` | `#ffcab3` |
| `name-13` | `#824700` | `#e9b082` | `#5c3000` | `#fbcdaa` |
| `name-14` | `#6c5500` | `#d3bc79` | `#4c3b00` | `#e9d6a3` |
| `name-15` | `#5f5b00` | `#c4c27d` | `#423f00` | `#dcdba6` |
| `name-16` | `#4b6209` | `#b1c887` | `#334400` | `#cee0ad` |
| `name-self` | `#006663` | `#72d0cd` | `#004745` | `#a1e7e3` |

### Steps

Which of Washi's tokens sit on which step (docs/04 §2.1 gives each step's role):

| Step | Typical tokens |
|---|---|
| 1 | `bg-app` (light), `bg-sidebar` (dark) |
| 2 | `bg-sidebar` (light), `bg-app` (dark), `mention-bg` |
| 3 | `bg-rail` (light), `bg-raised` (dark), `accent-subtle`, status `-bg` |
| 4 | `bg-selected`, `bg-overlay` (dark), `mention-pill-bg` |
| 5 | none (the page's pressed fill, now a state layer) |
| 6 | `border-subtle` |
| 7 | `border-strong`, `accent-border`, `accent-edge`, status `-border` |
| 8 | `text-disabled` |
| 9 | `accent-solid`, `focus-ring`, `border-control`, status `-solid` |
| 10 | `accent-solid-hover`, `danger-solid-hover` |
| 11 | `text-muted` (light), `accent-text`, status `-text` |
| 12 | `text-primary`, `mention-pill-text` |

## 3. Type

Washi's type: **Figtree** for everything people read and type, **Fraunces** only for the names of places (workspace and channel titles, onboarding and empty-state headlines), **DM Mono** for code. The values match the Washi identity page (*Typography*) that the owner chose.

### Faces

| Face | Family | Designer | Styles | Files | Licence |
|---|---|---|---|---|---|
| text | **Figtree** | Erik Kennedy | 400, 600, 700, italic 400, italic 700 | `Figtree-Regular.ttf`, `Figtree-SemiBold.ttf`, `Figtree-Bold.ttf`, `Figtree-Italic.ttf`, `Figtree-BoldItalic.ttf` | `Figtree-OFL.txt` |
| title | **Fraunces 14pt** | Undercase Type (Phaedra Charles, Flavia Zimbardi) | 600 | `Fraunces14pt-SemiBold.ttf` | `Fraunces-OFL.txt` |
| code | **DM Mono** | Colophon Foundry | 400 | `DMMono-Regular.ttf` | `DMMono-OFL.txt` |

- **Figtree** (text): friendly, open geometric sans; reads well at 13–15 px; has tabular figures.
- **Fraunces 14pt** (title): a soft "Old Style" serif that makes workspace and channel names feel like headings in a notebook.
- **DM Mono** (code): soft, round monospace that matches Figtree; 0/O and 1/l/I are distinct.

### Ramp values

Sizes and line heights are px at 100 %, comfortable density (docs/04 §3.2 gives each role's job).

| Role | Face | Size / line height | Weight | Tracking wished | Figures |
|---|---|---|---|---|---|
| `display` | title | 32 / 38 | 600 | −1 % | proportional |
| `title` | title | 20 / 26 (workspace 19) | 600 | −1 % | proportional |
| `heading` | text | 16 / 22 | 700 | 0 % | proportional |
| `body` | text | 15 / 22 | 400 (button 600; mention 600) | 0 % | proportional |
| `body-strong` | text | 15 / 22 | 700 | 0 % | proportional |
| `label` | text | 14.5 / 20 | 400 (selected 600; unread 700; name 600) | 0 % | proportional |
| `small` | text | 13.5 / 20 (typing 12.5) | 400 (typing 400; typing-name 600; file-name 700; thread 700) | 0 % | proportional |
| `caption` | text | 12.5 / 16 (category 12.5; day-divider 12.5 / 20) | 400 (count 600; reaction 700; category 600; day-divider 600) | 0 % | tabular |
| `micro` | text | 11 / 14 | 700 (gutter-time 400) | 0 % | tabular |
| `code` | code | 13 / 21 | 400 | 0 % | fixed width |
| `body-compact` | text | 14 / 20 | 400 (mention 600) | 0 % | proportional |

- **Variants** (docs/04 §3.2): the workspace name in the sidebar head is `title` at 19 px, as on the page; buttons, tabs, segmented options and the jump pill set `body` at 600; a mention pill sets its role at 600; selected nav rows and your name in the account strip are `label` at 600, unread nav rows at 700; counts, category labels and the day divider's label are `caption` at 600, the day divider's on a 20-px line; the typing line is `small` at 12.5 px and 400, its names at 600; a file's name and a thread summary's count are `small` at 700, and a reaction's count `caption` at 700, as on the page; the gutter time is `micro` at 400.
- **`caption`** is 400, as the page's channel draws timestamps and file details; the page's type ramp showed it at 600 ("09:14 · 12 members · Yesterday"), the same split the owner settled for Matsuri on 2026-12-09 in the channel's favour. Counts, category labels and the day divider keep the page's 600 through the shared variants.
- **Tracking wished.** The identity page tightened `title` by −0.01em (−0.2 px at 20 px). GPUI draws tracking 0 (docs/04 §3.2); if it gains letter-spacing, `title` and `display` take −1 %.
- **Italic:** `body` italic uses Figtree Italic and `body-strong` italic uses Figtree Bold Italic. Other weights in italic resolve to the nearest bundled italic (400 or 700). Fraunces and DM Mono are never italic or bold: a bold or italic mark over inline code keeps DM Mono 400.
- **Avatar initials** use Figtree 700 at 0.38 × the avatar size.

### Numerals

| Face | Tabular figures |
|---|---|
| text | `tnum` feature |
| title | none (never for numbers that change) |
| code | fixed width |

- **Figtree:** `tnum` is in the font's GSUB (checked in `Figtree-Regular.ttf`, version 2.001); the default figures are proportional.
- **Fraunces 14pt** has no `tnum` feature: titles may contain numbers, but numbers that change or need to line up are never set in it.
- **DM Mono:** every glyph is the same width (all digits are 600 units).

### Coverage

Figtree has Latin-1 and Latin Extended-A but almost no Latin Extended-B, no Vietnamese, Greek or Cyrillic. Fraunces adds Latin Extended-B and Vietnamese. If a workspace or channel name has a character Fraunces doesn't cover, that whole title is drawn in Figtree 700 at the same size and line height (docs/04 §3.1's title fallback). Some OS time formats put a narrow no-break space (U+202F) before "AM"/"PM", which Figtree lacks; the formatter's replacement (docs/04 §3.4) covers it.

### Font files

All files are TrueType (`glyf` outlines) under the **SIL Open Font License 1.1**, and none declares a Reserved Font Name. Sizes are upstream bytes; "deflated" is what `build.rs` stores in the binary (measured with zlib level 9 on the Regular of each family, the rest estimated).

| File to bundle | Upstream source (pin this commit) | Font version | Size | Deflated |
|---|---|---|---|---|
| `Figtree-Regular.ttf` | `github.com/erikdkennedy/figtree`, `fonts/ttf/Figtree-Regular.ttf`, commit `48ad76bba9fa1d25241f5ef53382bf8143055ff5` (2025-04-02, "build fonts") | 2.001 | 57.5 KB | 31 KB |
| `Figtree-SemiBold.ttf` | same, `fonts/ttf/Figtree-SemiBold.ttf` | 2.001 | 57.6 KB | ≈ 31 KB |
| `Figtree-Bold.ttf` | same, `fonts/ttf/Figtree-Bold.ttf` | 2.001 | 57.7 KB | ≈ 31 KB |
| `Figtree-Italic.ttf` | same, `fonts/ttf/Figtree-Italic.ttf` | 2.001 | 56.9 KB | ≈ 31 KB |
| `Figtree-BoldItalic.ttf` | same, `fonts/ttf/Figtree-BoldItalic.ttf` | 2.001 | 57.6 KB | ≈ 31 KB |
| `Figtree-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `Fraunces14pt-SemiBold.ttf` (**cut by us**, see Cuts) | `github.com/undercasetype/Fraunces`, `fonts/variable/Fraunces[SOFT,WONK,opsz,wght].ttf`, commit `ea507ccb0a2a8a3f8644385c4de7fa3fa1078ffe` (2025-10-20, "build fonts") | 1.003 | 78.8 KB | 44 KB |
| `Fraunces-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `DMMono-Regular.ttf` | `github.com/googlefonts/dm-mono`, `exports/DMMono-Regular.ttf`, commit `57fadabfb200a77de2812540026c249dc3013077` (2020-04-15); byte-identical to `google/fonts` `ofl/dmmono/DMMono-Regular.ttf` | 1.000 | 49.7 KB | 26 KB |
| `DMMono-OFL.txt` | `github.com/google/fonts`, `ofl/dmmono/OFL.txt`. The DM Mono repository has no licence file; its README and the font's name table (IDs 13 and 14) state OFL 1.1 | — | 4.4 KB | — |

**Total:** about 415 KB of font files, about 225 KB deflated in the binary (v1's subset Inter and JetBrains Mono files are about 1.2 MB). Figtree is already Latin-only, so subsetting it saves little. If K1 subsets anyway, it uses v1's `pyftsubset` command (`client/ui-kit/assets/fonts/README.md`) and must keep `tnum`.

Not bundled: other Figtree weights, Medium (500) among them: nothing uses it since `small` is 400 (owner, 2026-12-09); the static Fraunces files (see Cuts); DM Mono Medium, Light and the italics.

### Cuts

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

## 4. Shape

Round and soft, never bubbly: the radius grows with the size of the thing, and the half steps of docs/04 §4 exist where Washi's round shapes need them. Menus are as round as dialogs (20), and a toast is a pill, as on the page.

The corners are the page's, which docs/04 §4 lets a part keep: a menu (`radius-lg`, 20) around rows (`radius-row`, 11) with 8 px between is a pixel rounder than concentric, as on the page.

### Radii

| Token | px |
|---|---|
| `radius-xs` | 6 |
| `radius-sm` | 10 |
| `radius-md` | 14 |
| `radius-lg` | 20 |
| `radius-xl` | 20 |
| `radius-full` | 9999 |
| `radius-button` | 12 |
| `radius-icon-button` | 10 |
| `radius-send` | 12 |
| `radius-row` | 11 |
| `radius-file-tile` | 12 |
| `radius-composer` | 18 |
| `radius-toast` | 9999 |
| `radius-code` | 14 |
| `radius-mention` | 6 |

### Corners

Avatars, workspace tiles and pills (chips, reactions, count badges, the jump pill, the day-divider label) are round at every size: half the size, with no limit. Avatars and tiles have no outline (`line-avatar` 0).

| Token | Fraction of the size | At most (px) |
|---|---|---|
| `corner-avatar` | 0.5 | none |
| `corner-tile` | 0.5 | none |
| `corner-pill` | 0.5 | none |
| `corner-badge` | 0.5 | none |
| `corner-presence` | 0.5 | none |
| `corner-dot` | 0.5 | none |

### Lines

Hairlines everywhere; the focus ring and its halo are two each; bars that carry meaning are three. No ring on a selected row and no rule beside the rail, as on the page; code blocks have a hairline edge.

| Token | px |
|---|---|
| `line-edge` | 1 |
| `line-divider` | 1 |
| `line-text` | 1 |
| `line-strong` | 1 |
| `line-control` | 1 |
| `line-focus` | 2 |
| `line-halo` | 2 |
| `line-selected` | 2 |
| `line-mention` | 3 |
| `line-tone` | 3 |
| `line-quote` | 3 |
| `line-rail-pill` | 4 |
| `line-badge-ring` | 3 |
| `line-stack` | 2 |
| `line-swatch` | 2 |
| `line-caret` | 2 |
| `line-avatar` | 0 |
| `line-row-ring` | 0 |
| `line-code` | 1 |
| `line-sent` | 0 |
| `line-code-lead` | 0 |
| `line-rail-edge` | 0 |

### Structure variants

What the D0 page draws (docs/04 §9.0):

| Variant | Choice | What it draws |
|---|---|---|
| `message-time` | `trail` | The time after the author's name, `space-2` after it on the same baseline |
| `day-divider` | `chip` | The label centred between two rules, in a `corner-pill` chip |
| `presence-shape` | `round` | Filled circle, crescent, circle with a bar, hollow ring |
| `workspace-hint` | `none` | The workspace name alone |

## 5. Depth

Washi's depth is paper on paper: **each layer is a lighter sheet with a hairline edge and a soft, low, warm shadow**. Two drop layers per level: a soft *key* shadow whose negative spread keeps it under the sheet, then a tight *contact* shadow on top, so it reads as paper resting close to the page, not floating. Light theme: the page is warm paper and raised sheets are brighter paper (`bg-raised`, `bg-overlay`). Dark theme ("lamplight"): each level is a step lighter.

The layers are listed in paint order, bottom first (docs/04 §4.1); the colour is `shadow-ink` at the opacity shown.

| Token | Light: (x, y) · blur · spread · opacity, bottom first | Dark: the same, bottom first |
|---|---|---|
| `shadow-0` | none | none |
| `shadow-1` | (0, 6) · 7 · −6 · 11 % + (0, 1) · 1 · 0 · 9 % | (0, 6) · 7 · −6 · 55 % + (0, 1) · 1 · 0 · 45 % |
| `shadow-2` | (0, 10) · 9 · −8 · 14 % + (0, 2) · 2 · 0 · 8 % | (0, 10) · 9 · −8 · 70 % + (0, 2) · 2 · 0 · 40 % |
| `shadow-3` | (0, 16) · 12 · −10 · 16 % + (0, 4) · 4 · 0 · 6 % | (0, 16) · 12 · −10 · 80 % + (0, 4) · 4 · 0 · 30 % |
| `shadow-4` | (0, 24) · 12 · −8 · 20 % + (0, 6) · 6 · 0 · 8 % | (0, 24) · 12 · −8 · 85 % + (0, 6) · 6 · 0 · 40 % |
| `shadow-composer` | (0, 8) · 8 · −8 · 12 % + (0, 2) · 2 · 0 · 6 % | (0, 8) · 8 · −8 · 60 % + (0, 2) · 2 · 0 · 30 % |
| `shadow-button` | (0, 1) · 1 · 0 · 11 % | (0, 1) · 1 · 0 · 55 % |
| `shadow-pressed` | none | none |
| `shadow-sticker` | none | none |
| high-contrast outline | from level 3 | (0, 0) · 0 · 1, `border-strong` |

The composer has a shadow of its own, the page's `--sh-composer`: softer and closer than level 2's, so the composer rests on the page rather than floating over it. The values are Washi's sample page converted: CSS lists the top layer first and its blur is twice the blur radius here (the reference page draws them that way, and `tokens.py --check` compares it).

**Dark themes keep their depth** through tone first: shadows barely show on dark surfaces, so the level is carried by the lighter surface and the hairline edge; there is no rim light, as on the D0 page. The shadows are black and stronger so they still separate an overlay from the page.

## 6. Density values

Comfortable is Washi's own spacing; compact is Sumi's compact spacing worn by Washi. Compact keeps Washi's round avatars and tiles; it borrows Sumi's spacing, not its square shapes.

| Token | Comfortable | Compact | Use |
|---|---|---|---|
| `size-control` | 38 | 30 | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | 30 | 26 | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | 34 | 28 | Icon buttons in headers and toolbars |
| `size-send` | 32 | 26 | The composer's send button |
| `size-row-nav` | 34 | 26 | Sidebar and side-navigation rows |
| `size-row-menu` | 32 | 26 | Menu, list-box and mention-picker rows |
| `size-row-line` | 40 | 32 | One-line list rows with an avatar (members, people, search results) |
| `size-chip` | 32 | 26 | Filter and removable chips |
| `size-reaction` | 28 | 24 | Reaction chips |
| `size-check` | 18 | 16 | Checkbox box and radio circle |
| `size-typing-dot` | 5 | 5 | A typing dot |
| `size-presence-row` | 11 | 9 | Presence badge on size-avatar-row avatars: sidebar DMs, the account strip |
| `size-icon-control` | 18 | 16 | Icon buttons, header actions, composer tools |
| `size-icon-send` | 18 | 16 | The send glyph in the send button |
| `size-emoji-reaction` | 16 | 14 | Emoji in a reaction chip, in a fixed box of this size |
| `size-emoji-jumbo` | 48 | 40 | Emoji in a message that is only emoji (jumbo) |
| `size-avatar-message` | 38 | 28 | Avatar in the message column |
| `size-avatar-row` | 24 | 20 | DMs in the sidebar, avatar stacks |
| `size-rail-tile` | 44 | 34 | Workspace tiles on the rail |
| `layout-rail` | 72 | 56 | Workspace rail |
| `layout-sidebar` | 250 | 236 | Sidebar default width; collapsible |
| `layout-header` | 58 | 44 | Pane header height (also the sidebar head) |
| `space-rail-gap` | 10 | 6 | Between workspace tiles on the rail |
| `space-sidebar-inset` | 10 | 6 | Sidebar rows inset from the sidebar's edges |
| `space-row-x` | 10 | 8 | Padding in nav and menu rows |
| `space-row-icon` | 10 | 8 | Icon to label in rows |
| `space-row-gap` | 1 | 0 | Between nav rows |
| `space-section` | 16 | 12 | Above a sidebar section heading |
| `space-message-plate` | 8 | 4 | Message plate from the pane edge |
| `space-message-x` | 14 | 12 | Padding inside the message plate |
| `space-message-y` | 6 | 4 | Above and below each message; a continuation, below only |
| `space-message-group` | 8 | 4 | More above a new author's run |
| `space-avatar-gap` | 14 | 10 | Avatar to text |
| `space-day` | 14 | 10 | Above and below a day divider |
| `space-composer-edge` | 16 | 12 | Composer from the pane's bottom (its sides: the reading column) |
| `space-composer-field` | 11 × 14 × 4 | 9 × 12 × 2 | Composer field padding: top × sides × bottom |
| `space-typing-dot` | 3 | 3 | Between the typing dots |
| `space-button-x` | 16 | 12 | Button side padding |

- **The compact message keeps its avatar column** (28 px, beside the text, as in Sumi); it is no longer inline with the name as in v1.
- Gaps between people come out the same as Sumi's: 4 + 4 + 4 = 12 px in compact, against 6 + 8 + 6 = 20 px in comfortable.
- Compact density never goes below the 24-px target: Sumi's 22-px reactions become 24.

## 7. Motion values

Washi's motion is soft and settling: things fade and ease into place, then settle, like paper landing on a desk. The one moment of play is borrowed from Matsuri: a small burst when you add a reaction.

**Durations** (in and exit):

| Token | In | Exit |
|---|---|---|
| `duration-micro` | 80 ms | 60 ms |
| `duration-small` | 140 ms | 100 ms |
| `duration-medium` | 200 ms | 140 ms |
| `duration-large` | 260 ms | 180 ms |
| `duration-page` | 360 ms | 240 ms |
| `duration-reduced` | 100 ms | 80 ms |
| `duration-reduced` | 100 ms | 80 ms |

**Special durations:**

| Token | Value |
|---|---|
| `duration-settle` | 600 ms |
| `duration-arrive` | 200 ms |
| `delay-content` | 60 ms |
| `duration-burst` | 390 ms |
| `duration-loop` | 1400 ms |
| `duration-pulse` | 1600 ms |
| `duration-spin` | 900 ms |

**Easing curves:**

| Token | Value | Character | SVG `Easing` |
|---|---|---|---|
| `ease-enter` | `cubic-bezier(0.25, 0.8, 0.3, 1)` | Quick start, long soft landing | `EaseOutQuint` |
| `ease-exit` | `cubic-bezier(0.4, 0, 1, 1)` | Leaves without lingering | `Quadratic` |
| `ease-move` | `cubic-bezier(0.45, 0, 0.2, 1)` | Gentle start and end | `EaseInOut` |
| `ease-settle` | `cubic-bezier(0.42, 0, 0.58, 1)` | Even, unhurried | `EaseInOut` |
| `ease-linear` | `linear` | Constant | `Linear` |

**Springs:**

| Token | Stiffness, damping, mass | Damping ratio ζ | Overshoot | Time to 95 % / 99 % |
|---|---|---|---|---|
| `spring-settle` | 260, 30, 1 | 0.93 | none visible (under 0.1 %) | about 260 / 350 ms |
| `spring-snug` | 500, 42, 1 | 0.94 | none visible | about 200 / 270 ms |
| `spring-lift` | 380, 22, 1 | 0.56 | about 12 % of the travel (from 60 %: peaks near 105 %) | about 125 ms to 95 %, settled by about 500 ms |

**The burst and the emoji you add** (borrowed from Matsuri as is):

| Burst | Value |
|---|---|
| Dots on the ring | 8 |
| Ring radius | 15 → 35 px |
| Ring scale | 50 % → 115 % |
| Alpha | 1 → 0 |
| The emoji you add grows from | 60 % |
| The emoji's growth, at most | 9 px |

**Icon motion values** (docs/04 §8.6 says what each is for):

| Token | Value |
|---|---|
| `icon-nudge` | 4 px |
| `icon-dip` | 2 px |
| `icon-swing` | 17° |
| `duration-swing` | 700 ms |
| `icon-grow-from` | 0.6 |
| `icon-press-from` | 0.8 |
| `icon-press-turn` | −15° |
| `icon-sway` | 10° |
| `duration-tint` | 120 ms |
| `duration-tint-hold` | 480 ms |
| `duration-tint` | 120 ms |
| `duration-tint-hold` | 480 ms |

**Movement** (docs/04 §7.2.4):

| Token | Value |
|---|---|
| `move-toast` | 12 px |
| `move-pill` | 8 px |

**Structure variants** (docs/04 §9.0):

| Variant | Choice | What it draws |
|---|---|---|
| `typing-dots` | `wave` | The opacity wave of §7.3 row 38 |
| `bell` | `swing` | The decaying swing of §8.6 |

At 60 Hz the icon moments (docs/04 §8.6) and the burst run about this many frames: copy 5, chevron 8, inbox 13, send 20, bell 42, the burst 23. The bell's peaks are about +13.9°, −8.5°, +4.4°, −1.7°.

## 8. Icons

Washi draws Phosphor's **regular** weight (owner, 2026-12-09, after seeing [the icon weights page](design/identity/icon-weights.html)), with marks (`check`, `x`, `plus`, `minus`, `dots`) in regular too wherever they appear, and the active set in fill.

| Weight | Status | Marks | Active (on) | Line units |
|---|---|---|---|---|
| **regular** | approved | regular | fill | 16 / 256 |

| Size token | px | Line (px) |
|---|---|---|
| `size-icon-xs` | 12 | 0.75 |
| `size-icon-sm` | 14 | 0.88 |
| `size-icon-md` | 16 | 1.00 |
| `size-icon-control` | 18 / 16 | 1.13 / 1.00 |
| `size-icon-send` | 18 / 16 | 1.13 / 1.00 |
| `size-icon-lg` | 20 | 1.25 |
| `size-icon-xl` | 24 | 1.50 |
| `size-icon-empty` | 32 | 2.00 |

**What changes from the approved D10 icons.** Washi's icons change from Tabler at the approved bands to Phosphor regular (approved 2026-12-09): 0.75 against 1.0 px at 12, 0.88/1.17 at 14, 1.0/1.17 at 16, 1.13/1.31 at 18, 1.25/1.46 at 20; equal at 24 (1.5) and 32 (2.0); 14–25 % thinner at 12–20; bold is closest at 12–14. The approved bands stay below as the reference the owner signed off.

| Size token | px | Band (D10) | File line (24 grid) | On screen (D10) |
|---|---|---|---|---|
| `size-icon-xs` | 12 | small | 2 | 1.00 px |
| `size-icon-sm` | 14 | small | 2 | 1.17 px |
| `size-icon-md` | 16 | default | 1.75 | 1.17 px |
| `size-icon-control` | 18 (16 compact) | default | 1.75 | 1.31 px (1.17) |
| `size-icon-lg` | 20 | default | 1.75 | 1.46 px |
| `size-icon-xl` | 24 | large | 1.5 | 1.50 px |
| `size-icon-empty` | 32 | large | 1.5 | 2.00 px |

The D10 reasons still describe the look Washi wants: 16 and 18 px were heavier than 1.0 px so icons don't look faint beside body text on warm paper; the smallest icons never drew under 1 px; large icons didn't turn heavy. Regular draws 0.75 px at 12 px; if the owner finds that faint, bold at 12–14 is the closest match.
