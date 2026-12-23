# Kizuna design language v2 · identity part: Matsuri (祭り)

> **Matsuri** (祭り, festival): bright, bouncy, bold, together; the place your communities gather, where every person has a colour and a reaction feels like a cheer. **Accent:** fuchsia (OKLCH hue 352) on plum-tinted neutrals (hue 312).
> **A part of** [docs/04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md): the shared rules, names and uses are there (§0 says what a part holds); this part gives Matsuri's values and its own wishes. Generator inputs: `docs/design/identities/matsuri.py` and `matsuri_*.py`. D0 page: [`docs/design/identity/matsuri.html`](design/identity/matsuri.html) and its data `identity/matsuri.json`, the page the owner chose from (Q1, 2026-12-08).
> **Status:** filled (D12) from the D0 page; every number is checked by `tokens.py --check`. Matsuri is the default identity, and now that its part is filled it is also the effective default (docs/04 §0): the app and the reference page open on it. The icon weight (§8), Phosphor duotone, was approved by the owner on 2026-12-09. Signed off by the owner with docs/04 v2.0 on 2026-12-09 (Q2).

## 1. Personality and principles

Matsuri is a festival: lanterns, colour and people together. It is for communities first (lots of people, lots of reactions, lots of joy), loud where people are (names, avatars, reactions) and calm where you read.

- **Celebrate people.** Everyone gets one of sixteen colours. Names and avatars carry it, so a busy channel reads as faces, not text (§2, People).
- **Chunky and pressable.** 2-px lines, big radii and hard shadows with no blur make controls look like stickers; pressing one flattens its shadow (§4, §5).
- **Bounce with meaning.** Springs overshoot only for delight, and in the shared rules that is only the reaction you add (docs/04 §7). Navigation never bounces.
- **Loud accent, small doses.** Fuchsia is you and your actions. The canvas stays a soft plum-white, so the colour has somewhere to land.
- **Play stops at the message.** Text is calm and readable at 14.5 px with a generous line height; decoration lives around it, never inside it (§3).
- **Voice.** The shared voice (docs/04 §12); the page gave Matsuri none of its own.

The D0 page listed a sixth thing, its delight moments: a send plane that flies off, toasts and the unread pill that bounce, typing dots that hop. The shared rules keep one delight moment for every identity (the reaction burst, docs/04 §7), and the owner declined Matsuri's extra ones on 2026-12-09, so they are gone, not wishes.

### How the D0 page meets the shared rules

The page is the spec (owner, 2026-12-09). Where it and docs/04 differed, the part follows the page, through an extension where the shared rules lacked a token, unless a hard reason stands in the way: a GPUI limit, an accessibility check or an owner decision; the right column says which. What is left is a wish (below). A row that names "the extension" shows a shared token or rule added for it, with Matsuri's value.

| The D0 page | The shared rule | Matsuri |
|---|---|---|
| People hues 22, 75, 150, 205, 262 and 310; 22 and 310 sit 30° and 42° from the accent | No person's hue within 50° of yours (docs/04 §2.1) | 42, 80, 150, 205, 258 and 298 (§2, People): the smallest move that keeps the page's spread, with 298 clear of the 50° line |
| In light, `bg-raised` equals `bg-overlay` (white); `bg-sunken` equals `bg-sidebar` in both themes | Every surface distinct in light and dark (docs/04 §2.2) | `bg-raised` a hair off white, `bg-sunken` a hair below the sidebar (light) and above the rail (dark); the difference is invisible |
| Hover and pressed are opaque steps (neutral 4 and 5) | State layers are translucent (docs/04 §2.2) | Plum ink at 7.5 % and 13 % in light, plum-white at 7 % and 12 % in dark. Light hover lands a shade paler than the page's (`#efeaf2` against `#ebe4f0` on `bg-app`), because names are checked on every hovered tint |
| Names checked on three surfaces; names L 0.50 (light) and 0.38 (high-contrast light) | Names are checked on all twelve message surfaces (docs/04 §2.3) | Names L 0.48 and 0.37 |
| Dark `danger` 9 and 10 at L 0.56 and 0.52; dark `text-muted` L 0.73 | Presence 3:1 on every surface it sits on; muted text 4.5:1 on pressed rows | 0.575 and 0.53; 0.75 |
| High-contrast `accent-border` stays at the light and dark step 7 (about 1.9:1), though the page promises outlines at 4.5:1 | High-contrast outlines are strong | Deepened in high-contrast light (6.0:1 on white) and lightened in high-contrast dark (7.2:1 on `bg-app`), as the page promised |
| High-contrast themes extend light and dark, so they keep the sticker shadows | High contrast has no drop shadows: a `border-strong` edge, and an outline from level 3 (docs/04 §4.1) | As the shared rule (§5) |
| Buttons at radius 14, small buttons 10, count badges 8, reaction chips 12 | Each component has its own radius token (docs/04 §4, component radii) | As on the page: `radius-button` 14, `radius-icon-button` 10, `corner-badge` at most 8, chips and reactions `corner-pill` at most 12 (§4) |
| Toasts and code blocks at radius 14, the mention pill 8; the workspace name in the sidebar head 21 px | Each component has its own radius token (docs/04 §4, component radii) | As on the page: `radius-toast` 14, `radius-code` 14, `radius-mention` 8 (§4); the workspace name 21 px, as on the page, through `title`'s workspace size (docs/04 §3.2, 2026-12-09: every D0 page drew the workspace name smaller than the channel title) |
| 2-px outlines on everything interactive | Lines have tokens (docs/04 §4) | `line-edge`, `line-strong` and `line-control` at 2 (§4) |
| Pane dividers at 1, day rules and card edges at 2 | `line-edge` was every raised edge and every divider | Dividers and pane edges at 1 (`line-divider`), raised edges and the day rules at 2 (§4; the extension P4) |
| Message avatars 40 (compact 32) | Avatars come in nine sizes, with presence sized per size (docs/04 §4) | 38 (compact 32), the shared size: a deliberate difference, kept by the owner on 2026-12-09 (§6) |
| Compact message padding 3 | A 4-px grid | 4 (§6) |
| Reaction emoji in a 16-px box | `size-emoji-reaction` is the part's | 16 (14 compact), as on the page (2026-12-09; it was 18) |
| Body 14.5 / 22.5, the day label 12 / 21.6 | Whole-pixel line heights | 14.5 / 22 and 12 / 22 (§3) |
| Weight 600 asked for in about sixteen places (selected row, counts, buttons) but never loaded, so drawn at 700 | Each part's weights are bundled styles | 700, as the owner saw it (§3) |
| `caption` set at 800 in the type ramp; timestamps and file details drawn at 400 in the channel, counts at 700, category and day labels at 800 | One weight per role, variants named by docs/04 §3.2 | 400, as the channel draws it (owner, 2026-12-09), with the shared variants `count` 700, `category` 800 and `day-divider` 800 (§3) |
| Hover 80 ms, press 60 ms | Hover, press and switches are instant (owner) | Instant |
| Fluent Emoji 3D | One emoji set, Noto (owner) | Noto |
| Code blocks with no edge | The shared block had a `line-edge` edge | `line-code` 0, as on the page (docs/04 §4, 2026-12-09) |
| Code on a dark card in both themes, with its own `code-text` | Code sits on `code-bg` in `text-primary` | Code blocks on a dark plum card in both themes, in `code-text`; inline code a light chip (§2; the extension P1) |
| Toasts and the pill bounce (`spring-bounce` 320/20); the plane flies off and a new one pops in; the bell grows to 1.12; the smile wiggles | Only the reaction you add overshoots; icon moments never grow past 1 (docs/04 §7, §8.6) | As the shared rules: the owner declined these on 2026-12-09 (§7) |
| The reaction emoji's `spring-pop` (420/14, about 32 % overshoot: from 50 % to about 116 %, though the caption said past 125 %) | `spring-lift` overshoots "only a little" (docs/04 §7.1) | 420/18: about 21 %, from 50 % to about 111 % (§7); the bouncier lift was declined by the owner on 2026-12-09 |
| Typing dots hop in a wave in three person colours | The shared typing line | Shared: the hop was declined by the owner on 2026-12-09 |
| The typing dots 6 px, 4 apart; the typing line at 12 px (`caption`'s size) at 400, names at 600 | The shared dots were 4 px, 2 apart, and the line was `small` | As on the page (2026-12-09): `size-typing-dot` 6 and `space-typing-dot` 4 (§6), the hop and the person colours still declined; `small`'s typing size 12 at its typing weight 400, names at its typing-name weight 700, the page's 600 drawn bold (§3) |
| Presence marks 12 px on the 24-px DM avatars; section rows 22 tall; the pane header 18 from its leading edge | Presence on avatars up to 24 px was 8; section rows 24; header padding 20 | `size-presence-row` 12 (10 compact, half the avatar, §6); section rows and the header's padding are shared now (`size-row-section`, `space-4-5`, docs/04 §4), as every page draws them |
| Your own reaction chip keeps a dark fuchsia edge (`accent-solid`, 4.5:1 on its `accent-subtle` fill in light) | Yours was edged in `accent-border`, which is also the edge of filter chips, choice cards and the Today ring | `accent-edge` is `accent-solid`, as on the page (the extension `accent-edge`, 2026-12-09, docs/04 §2.2); `accent-border` stays the pale step 7 for the others. A hovered chip of yours keeps its edge and shows hover by its layer, as others' chips do here |
| Rail tile monograms in the title face | Tiles took the avatar initials' face | Bricolage Grotesque 800, as on the page (a part names its tile monogram's face and weight, docs/04 §3.2, 2026-12-09) |
| Rounded-square avatars and squircle rail tiles, each with a 2-px `border-strong` outline | Avatars and tiles were round, with no outline | `corner-avatar` 0.35, `corner-tile` 0.33 and `line-avatar` 2 (§4; the extension P2) |
| The selected nav row has an inset 2-px `accent-border` ring | No line token drew it | `line-row-ring` 2, as on the page (the extension `line-row-ring`, 2026-12-09, docs/04 §4: Washi and Sumi set it to 0, none) |
| A round 36-px send button with a 17-px glyph and a hard shadow | Send was a square primary button at `size-control-sm`, `radius-sm`, `shadow-button` (docs/04 §9.1) | As on the page: `size-send` 36 and `radius-send` round (§4, §6), with the chat's 3-px `shadow-button` (the 2-px shadow was the motion demo's 24-px miniature of it); the glyph is 18 (`size-icon-send`), because GPUI places an icon on whole device pixels and an odd glyph in an even button sits half a pixel off centre at 1× |
| The composer field padded 11 above, 14 at the sides and 4 below | The field was 12 × 14, even above and below | As on the page: `space-composer-field` 11 × 14 × 4 (§6), as every D0 page draws it (docs/04 §9.3) |
| A pane's content fading in 40 ms after its surface; under reduce motion, icons tinting `accent-text` for half a second | The shared `delay-content` was 60 ms, and icons stood still under reduce motion | As on the page: `delay-content` 40, `duration-tint` 90 and `duration-tint-hold` 510 (§7; docs/04 §7.2.5) |
| Hard 2- and 3-px shadows on reaction chips, chips and rail tiles | No shadow on anything repeated in a list (docs/04 §4.1) | `shadow-sticker`, one 2-px zero-blur layer, on reaction chips and rail tiles (§5; the extension P3), so a tile's ledge is 2 px where the page drew 3; filter chips stay flat |
| Headings tracked tighter (−4 %, −2.5 %), category and day labels and avatar initials looser (+2 %), tile monograms +1 % | GPUI draws tracking 0 (docs/04 §3.2) | Wishes (§3) |
| Card, file, reaction and message outlines in `border-strong`; dividers 1 px in `border-subtle` | Raised edges and dividers were both `border-subtle` | `border-edge` is `border-strong` (2.4:1 on `bg-raised` in light, as on the page); dividers stay `border-subtle` (§2; the extension P4) |

**Wishes** (each needs the owner's approval to become a shared rule, docs/04 §0):

- Tracking: `display` −4 % and `title` −2.5 % (in the ramp, §3); category and day labels and avatar initials +2 %; rail tile monograms +1 %. A tightened cut of Bricolage is the only way while GPUI has no letter spacing.

**Declined by the owner on 2026-12-09:** the delight beyond the reaction that the page showed: the toast and the unread pill springing up with one overshoot, the send plane flying off and a new one springing in, the bell growing while it swings, the add-reaction smile's wiggle, the reaction emoji springing past 125 % (a bouncier lift), and the typing dots hopping in a wave in three person colours. Matsuri moves as the shared catalogue says (§7).

**Kept by the owner on 2026-12-09:** message avatars at the shared 38 px (compact 32), where the page drew 40: a deliberate difference, not a wish (§6).

**Approved by the owner on 2026-12-09** (each was proposed as a separate change after this part's own, prepared as docs/04 §0 asks: what changes, why, the checks, and Washi's no-op. All four are now shared rules in docs/04, and every filled identity gives their tokens a value; Washi's and Sumi's change nothing they draw):

- **P1, code on a dark card:** the extensions `code-text` and `code-muted` (docs/04 §2.2), proposed with D12 and approved by the owner on 2026-12-09, now shared tokens: code blocks sit on a dark plum card in both themes, as on the page. The owner decided at the same time that inline code stays light, so docs/04 gained the pair `code-inline-bg` and `code-inline-text` (§2).

- **P2, sticker avatars and tiles:** the extensions `corner-avatar`, `corner-tile` and `line-avatar` (docs/04 §4), proposed with D12 and approved by the owner on 2026-12-09, now shared tokens: the page's rounded squares and squircles with their 2-px outline.

- **P3, sticker shadows:** the extension `shadow-sticker` (docs/04 §4.1), proposed with D12 and approved by the owner on 2026-12-09, now a shared token: one zero-blur layer under reaction chips and rail tiles; "no shadow in lists" became "no blurred shadow in lists".

- **P4, sticker edges:** the extensions `border-edge` (docs/04 §2.2) and `line-divider` (docs/04 §4), proposed with D12 and approved by the owner on 2026-12-09, now shared tokens: cards and chips keep the page's dark 2-px outline while dividers stay at 1 px.

## 2. Colour

Values come from `docs/design/identities/matsuri_colour.py` through `palette.py`; the tables below are `python3 docs/design/palette.py --markdown matsuri`. docs/04 §2 gives the names, the step roles, the uses and the contrast rules.

### Scales

Every scale uses the D0 page's lightness ladder per base theme, so step *n* has the same job and about the same lightness in every hue; chroma tapers towards both ends, and a few of steps 9–12 are tuned where a contrast pair needs it (the page's values, except dark `danger` 9 and 10, a little lighter so presence holds 3:1 on `bg-overlay`). Chroma is reduced where a colour would fall outside sRGB, keeping hue and lightness. The high-contrast themes start from the light or dark scales and replace the values that need to be stronger (listed in `matsuri_colour.py`, `HC`): white or near-black surfaces, a wine-coloured fuchsia in light and a pale pink in dark.

| Scale | Hue | Character |
|---|---|---|
| `neutral` | 312 | Plum-tinted (chroma up to 0.030), so greys feel festive rather than corporate; a deep night plum in dark |
| `accent` | 352 | Fuchsia: loud in small doses, far from indigo, blurple and aubergine |
| `success` | 162 | Mint green |
| `warning` | 72 | Marigold |
| `danger` | 32 | Vermilion |
| `info` | 236 | Sky blue |

| Scale | Theme | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `neutral` | light | `#fdfbff` | `#f8f4fc` | `#f2ecf6` | `#ebe4f0` | `#e4dce9` | `#d9d0df` | `#c8bece` | `#ada3b3` | `#857c8c` | `#766e7c` | `#5f5765` | `#221927` |
| `neutral` | dark | `#131114` | `#1a161c` | `#221d25` | `#29242d` | `#312b35` | `#3b3440` | `#4a424f` | `#625968` | `#8b8292` | `#9a91a1` | `#c6bdcc` | `#f7ebff` |
| `accent` | light | `#fffafc` | `#fff2f7` | `#ffe7f0` | `#ffdcea` | `#ffd0e3` | `#ffbfda` | `#ffa1cb` | `#fd6db4` | `#cc1182` | `#b60372` | `#af0f6f` | `#590737` |
| `accent` | dark | `#250215` | `#2f041b` | `#3d0324` | `#4a012c` | `#570034` | `#67003f` | `#7f004e` | `#a31368` | `#f978b6` | `#ff92c4` | `#ff9ec9` | `#ffe7f0` |
| `success` | light | `#f4fff9` | `#e6fcf0` | `#d7f8e6` | `#c7f4dc` | `#b6eed1` | `#a2e6c3` | `#83d7af` | `#56bf90` | `#009163` | `#00875b` | `#006f4b` | `#002415` |
| `success` | dark | `#00170c` | `#001e11` | `#002717` | `#002f1d` | `#003823` | `#00432b` | `#005337` | `#006f4a` | `#3ed196` | `#2eae7c` | `#7be3b3` | `#d8fae8` |
| `warning` | light | `#fffbf6` | `#fff4e7` | `#ffebd3` | `#ffe2bf` | `#ffd8a9` | `#f9cb92` | `#eeb771` | `#d99940` | `#be7c00` | `#9b6400` | `#885700` | `#2b1800` |
| `warning` | dark | `#1c0e00` | `#241400` | `#2e1a00` | `#372100` | `#412700` | `#4e3000` | `#613d00` | `#805200` | `#ffb346` | `#ca8405` | `#ffc57b` | `#ffedd8` |
| `danger` | light | `#fffbfa` | `#fff3f0` | `#ffe9e4` | `#ffdfd8` | `#ffd4cb` | `#ffc4b8` | `#ffa998` | `#fd7b63` | `#c8331a` | `#b3260e` | `#b62a12` | `#3c0400` |
| `danger` | dark | `#260502` | `#2f0904` | `#3d0b04` | `#4b0b03` | `#590c02` | `#681204` | `#801907` | `#a42a16` | `#cd422a` | `#ba3822` | `#fca391` | `#ffebe7` |
| `info` | light | `#f8fcff` | `#ecf8ff` | `#def2ff` | `#cfecff` | `#bee6ff` | `#a5ddff` | `#85ccf7` | `#5ab2e4` | `#0084ba` | `#007bad` | `#006894` | `#002031` |
| `info` | dark | `#001420` | `#001a29` | `#002234` | `#002a3f` | `#00324a` | `#003c58` | `#004b6c` | `#00658f` | `#5cbcf3` | `#37a0d7` | `#90d4fe` | `#e1f3ff` |

### People

The page's people hues were 22, 75, 150, 205, 262 and 310. 22 sat 30° from the accent and 310 sat 42°, so they moved to 42 and 298: 42 sits exactly on the 50° line (the check fails only nearer than 50°, so it passes with no room), and 298 sits 54° away. 75 and 262 moved 5° and 4° (to 80 and 258) to keep the spread between neighbours. Slot 1 is now a tangerine rather than the page's coral-red, because no red stays 50° from a fuchsia.

**Sixteen hues (G39, owner decision 15, 2026-12-18).** Slots 1 to 6 keep the hues above; ten more sit between them, two in each gap but one in the narrow Tangerine–Amber gap and three in the wide Amber–Mint one: Apricot 61, Lemon 97, Lime 115, Clover 132, Jade 168, Aqua 187, Azure 222, Cornflower 240, Iris 271 and Lavender 285. Neighbours sit 13° (Periwinkle, Iris, Lavender, Grape, in the violets, where the eye parts hues most easily) to 19° apart. They take the same lightness and chroma as the six, so every pair below passes as before; the table lists them in hue order, as Settings → Profile's colour choice does.

| Slot | Hue | Colour | Avatar fill | Name |
|---|---|---|---|---|
| 1 | 42 | Tangerine | `avatar-1` | `name-1` |
| 7 | 61 | Apricot | `avatar-7` | `name-7` |
| 2 | 80 | Amber | `avatar-2` | `name-2` |
| 8 | 97 | Lemon | `avatar-8` | `name-8` |
| 9 | 115 | Lime | `avatar-9` | `name-9` |
| 10 | 132 | Clover | `avatar-10` | `name-10` |
| 3 | 150 | Mint | `avatar-3` | `name-3` |
| 11 | 168 | Jade | `avatar-11` | `name-11` |
| 12 | 187 | Aqua | `avatar-12` | `name-12` |
| 4 | 205 | Lagoon | `avatar-4` | `name-4` |
| 13 | 222 | Azure | `avatar-13` | `name-13` |
| 14 | 240 | Cornflower | `avatar-14` | `name-14` |
| 5 | 258 | Periwinkle | `avatar-5` | `name-5` |
| 15 | 271 | Iris | `avatar-15` | `name-15` |
| 16 | 285 | Lavender | `avatar-16` | `name-16` |
| 6 | 298 | Grape | `avatar-6` | `name-6` |
| you | 352 | Fuchsia (the accent) | `avatar-self` | `name-self` |

Avatars are pastel stickers with dark initials (`text-on-avatar`), names are strong. Each theme uses one lightness and chroma for all avatar fills and one for all names, so every person is equally readable: avatars L 0.87 / C 0.09 (light), 0.76 / 0.11 (dark), 0.90 / 0.07 (high-contrast light), 0.85 / 0.09 (high-contrast dark); names L 0.48 / C 0.15 (light), 0.82 / 0.11 (dark), 0.37 / 0.12 (high-contrast light), 0.88 / 0.09 (high-contrast dark). The light names are 0.02 darker than the page's and the high-contrast light names 0.01, because the shared rules check names on all twelve message surfaces, hovered tints included.

### Values

State layers are plum ink in the light themes and plum-white in the dark ones. `shadow-ink` is a deep plum in light (the page's `rgb(70 20 90)`) and black in dark. `bg-highlight` is a warm marker yellow. There is no rim. Code blocks sit on a dark plum card in both themes, as on the page, in `code-text` (P1). Inline code stays light, by the owner's decision: in light it is a pale plum chip (`bg-sunken`) in `text-primary`, like Matsuri's other surfaces; in dark it shares the block's card, as it did before P1. The block's language label, its copy icon at rest and its hovered scroll thumb are `code-muted`, the comment colour, so they stay readable on the card (7.7:1 in light); the copy icon turns `code-text` on hover, which is what shows the hover in light, because the plum-ink `bg-hover` barely tints a dark card.

**Presence marks** take their own lightness where the colour they followed (the status solid, or `neutral.9` for offline) fell under 3:1 (4.5:1 in high contrast) on a ground a mark's ring is cut into, a hovered, pressed or selected row included (docs/04 §10.3, *Presence marks: contrast decides*; K18, 2026-12-10). Only the lightness moves, by the least that passes on every ground (the hardest is a pressed selected row); hue and chroma are kept: light `presence-online` L 0.580 → 0.535 (`#009163` → `#008258`) and `presence-idle` 0.640 → 0.555 (`#be7c00` → `#9d6500`); high-contrast light `presence-online` 0.450 → 0.445 (`#006644` → `#006443`) and `presence-idle` 0.470 → 0.460 (`#7d5002` → `#794d00`); dark `presence-dnd` 0.575 → 0.650 (`#cd422a` → `#e85b42`), high-contrast dark 0.780 → 0.830 (`#ff9782` → `#ffb1a1`); `presence-offline` light 0.600 → 0.555 (`#857c8c` → `#786f7e`), dark 0.620 → 0.635 (`#8b8292` → `#908696`), high-contrast dark 0.760 → 0.825 (`#b5aebb` → `#cac2cf`). Every other presence value follows its status solid, as before.

| Token | Light | Dark | HC light | HC dark |
|---|---|---|---|---|
| `bg-rail` | `#f2ecf6` | `#110a15` | `#f8f4fc` | `#000000` |
| `bg-sunken` | `#f6f0f9` | `#100d12` | `#fdfbff` | `#000000` |
| `bg-sidebar` | `#f8f4fc` | `#131114` | `#fdfbff` | `#000000` |
| `bg-app` | `#fdfbff` | `#1a161c` | `#ffffff` | `#0a050d` |
| `bg-raised` | `#fefdff` | `#221d25` | `#ffffff` | `#150e19` |
| `bg-overlay` | `#ffffff` | `#29242d` | `#ffffff` | `#1c1521` |
| `scrim` | `#22132b66` | `#00000099` | `#22132b99` | `#000000cc` |
| `rim-light` | `#ffffff00` | `#ffffff00` | `#ffffff00` | `#ffffff00` |
| `shadow-ink` | `#46145a` | `#000000` | `#46145a` | `#000000` |
| `bg-hover` | `#3e1a5113` | `#f8f3fb12` | `#3e1a5117` | `#f8f3fb1f` |
| `bg-control` | `#3e1a511a` | `#f8f3fb17` | `#3e1a5114` | `#f8f3fb1a` |
| `bg-pressed` | `#3e1a5121` | `#f8f3fb1f` | `#3e1a5129` | `#f8f3fb2e` |
| `bg-selected` | `#ffdcea` | `#4a012c` | `#ffe7f0` | `#501f37` |
| `bg-highlight` | `#fdf1c3` | `#37290a` | `#fcebae` | `#302100` |
| `text-selection` | `#cc118238` | `#f978b652` | `#cc11824c` | `#f978b666` |
| `border-subtle` | `#d9d0df` | `#3b3440` | `#6e6574` | `#79717e` |
| `border-edge` | `#ada3b3` | `#4a424f` | `#473f4c` | `#a9a1ae` |
| `border-strong` | `#ada3b3` | `#4a424f` | `#473f4c` | `#a9a1ae` |
| `border-control` | `#857c8c` | `#8b8292` | `#473f4c` | `#b2abb7` |
| `text-primary` | `#221927` | `#f7ebff` | `#0f0813` | `#ffffff` |
| `text-secondary` | `#443c4a` | `#c6bdcc` | `#28212d` | `#eae6ee` |
| `text-muted` | `#5f5765` | `#b3aab8` | `#3a323f` | `#dbd5de` |
| `text-header-glyph` | `#5f5765` | `#b3aab8` | `#3a323f` | `#dbd5de` |
| `text-disabled` | `#ada3b3` | `#625968` | `#ada3b3` | `#625968` |
| `accent-solid` | `#cc1182` | `#f978b6` | `#8b0657` | `#ffafd1` |
| `accent-solid-hover` | `#b60372` | `#ff92c4` | `#710045` | `#ffcee2` |
| `accent-subtle` | `#ffe7f0` | `#3d0324` | `#ffe7f0` | `#3d0324` |
| `accent-border` | `#ffa1cb` | `#7f004e` | `#a93772` | `#d381a6` |
| `accent-edge` | `#cc1182` | `#f978b6` | `#8b0657` | `#ffafd1` |
| `accent-text` | `#af0f6f` | `#ff9ec9` | `#810850` | `#ffbfda` |
| `text-on-accent` | `#ffffff` | `#131114` | `#ffffff` | `#000000` |
| `focus-ring` | `#cc1182` | `#f978b6` | `#810850` | `#ffbfda` |
| `mention-bg` | `#fff2f7` | `#2f041b` | `#fff2f7` | `#310f20` |
| `mention-pill-bg` | `#ffdcea` | `#4a012c` | `#ffdcea` | `#651e43` |
| `mention-pill-text` | `#590737` | `#ffe7f0` | `#560334` | `#ffffff` |
| `unread-dot` | `#cc1182` | `#f978b6` | `#810850` | `#ffbfda` |
| `badge-bg` | `#cc1182` | `#f978b6` | `#8b0657` | `#ffafd1` |
| `badge-text` | `#ffffff` | `#131114` | `#ffffff` | `#000000` |
| `code-bg` | `#241b2a` | `#0d0611` | `#0f0813` | `#000000` |
| `code-text` | `#f1edf3` | `#f1edf3` | `#ffffff` | `#ffffff` |
| `code-muted` | `#b6adbd` | `#afa7b5` | `#cfc7d4` | `#d1cbd5` |
| `code-inline-bg` | `#f6f0f9` | `#0d0611` | `#fdfbff` | `#000000` |
| `code-inline-text` | `#221927` | `#f7ebff` | `#0f0813` | `#ffffff` |
| `code-keyword` | `#f99dc6` | `#f99dc6` | `#ffbad7` | `#ffbfda` |
| `code-string` | `#7be3b3` | `#7be3b3` | `#99edc3` | `#91eec1` |
| `code-comment` | `#b6adbd` | `#afa7b5` | `#cfc7d4` | `#d1cbd5` |
| `success-bg` | `#d7f8e6` | `#002717` | `#d7f8e6` | `#002717` |
| `success-border` | `#83d7af` | `#005337` | `#83d7af` | `#005337` |
| `success-text` | `#006f4b` | `#7be3b3` | `#004d32` | `#91eec1` |
| `success-solid` | `#009163` | `#3ed196` | `#006644` | `#5cdda5` |
| `warning-bg` | `#ffebd3` | `#2e1a00` | `#ffebd3` | `#2e1a00` |
| `warning-border` | `#eeb771` | `#613d00` | `#eeb771` | `#613d00` |
| `warning-text` | `#885700` | `#ffc57b` | `#5d3a00` | `#ffce91` |
| `warning-solid` | `#be7c00` | `#ffb346` | `#7d5002` | `#ffbc63` |
| `danger-bg` | `#ffe9e4` | `#3d0b04` | `#ffe9e4` | `#3d0b04` |
| `danger-border` | `#ffa998` | `#801907` | `#ffa998` | `#801907` |
| `danger-text` | `#b62a12` | `#fca391` | `#861501` | `#ffbfb2` |
| `danger-solid` | `#c8331a` | `#cd422a` | `#971d08` | `#ff9782` |
| `danger-solid-hover` | `#b3260e` | `#ba3822` | `#7c1403` | `#ffbfb2` |
| `text-on-danger` | `#ffffff` | `#ffffff` | `#ffffff` | `#000000` |
| `info-bg` | `#def2ff` | `#002234` | `#def2ff` | `#002234` |
| `info-border` | `#85ccf7` | `#004b6c` | `#85ccf7` | `#004b6c` |
| `info-text` | `#006894` | `#90d4fe` | `#004868` | `#a5ddff` |
| `info-solid` | `#0084ba` | `#5cbcf3` | `#005c83` | `#73c9fb` |
| `presence-online` | `#008258` | `#3ed196` | `#006443` | `#5cdda5` |
| `presence-idle` | `#9d6500` | `#ffb346` | `#794d00` | `#ffbc63` |
| `presence-dnd` | `#c8331a` | `#e85b42` | `#971d08` | `#ffb1a1` |
| `presence-offline` | `#786f7e` | `#908696` | `#56505b` | `#cac2cf` |
| `text-on-avatar` | `#241b2a` | `#1b1220` | `#0f0813` | `#000000` |
| `avatar-1` | `#ffc5af` | `#ec9979` | `#ffd3c2` | `#ffbca2` |
| `avatar-2` | `#f4ce90` | `#d6a95b` | `#f7daaa` | `#edc889` |
| `avatar-3` | `#aae5b5` | `#7cc58c` | `#beecc6` | `#a4dfaf` |
| `avatar-4` | `#88e6f0` | `#47c5d2` | `#a6ecf4` | `#82dfea` |
| `avatar-5` | `#bbd6ff` | `#85b3f7` | `#cae0ff` | `#b0d0ff` |
| `avatar-6` | `#dacbff` | `#b9a2ee` | `#e2d7ff` | `#d4c2ff` |
| `avatar-7` | `#ffc899` | `#e4a066` | `#ffd5b2` | `#f9c191` |
| `avatar-8` | `#e5d590` | `#c5b15a` | `#ebdfaa` | `#dece89` |
| `avatar-9` | `#d2dc97` | `#afb965` | `#dce4af` | `#cbd591` |
| `avatar-10` | `#bee1a4` | `#97c076` | `#cde8b9` | `#b8db9d` |
| `avatar-11` | `#98e8c9` | `#61c8a4` | `#b1eed5` | `#91e1c3` |
| `avatar-12` | `#8be8de` | `#4cc8bd` | `#a8eee6` | `#85e1d7` |
| `avatar-13` | `#8fe2ff` | `#54c1e3` | `#ace9ff` | `#88dbf8` |
| `avatar-14` | `#aadbff` | `#6bbaf0` | `#bee4ff` | `#9cd6ff` |
| `avatar-15` | `#c5d3ff` | `#97adf7` | `#d2ddff` | `#bcccff` |
| `avatar-16` | `#cfcfff` | `#aaa7f4` | `#dadaff` | `#c8c7ff` |
| `avatar-self` | `#ffbfda` | `#e793b8` | `#ffcee2` | `#fdb6d4` |
| `name-1` | `#9d3900` | `#ffad8d` | `#6e2500` | `#ffcab5` |
| `name-2` | `#7b5600` | `#eabc6e` | `#553a00` | `#f7d293` |
| `name-3` | `#007131` | `#8fd89e` | `#004e20` | `#ade9b8` |
| `name-4` | `#006b74` | `#5ed9e6` | `#004950` | `#8ce9f4` |
| `name-5` | `#1d5ab0` | `#a0c6ff` | `#0e3d7d` | `#c0d9ff` |
| `name-6` | `#6a45a6` | `#ccb6ff` | `#492d76` | `#dccfff` |
| `name-7` | `#894c00` | `#f8b378` | `#5f3300` | `#ffcca2` |
| `name-8` | `#6e5d00` | `#d8c56e` | `#4b3f00` | `#e8d893` |
| `name-9` | `#5c6400` | `#c2cd77` | `#3f4400` | `#d5df9a` |
| `name-10` | `#406c00` | `#aad388` | `#2a4a00` | `#c2e5a7` |
| `name-11` | `#006f53` | `#75dbb6` | `#004c38` | `#9bebcc` |
| `name-12` | `#006d65` | `#62dbd0` | `#004a45` | `#8eebe1` |
| `name-13` | `#006881` | `#69d4f7` | `#004759` | `#99e4ff` |
| `name-14` | `#006495` | `#85cdff` | `#004468` | `#b1deff` |
| `name-15` | `#4053b1` | `#aec1ff` | `#2a387e` | `#c9d6ff` |
| `name-16` | `#584cad` | `#bdbcff` | `#3c327b` | `#d3d3ff` |
| `name-self` | `#982f66` | `#fca6cc` | `#6c1c46` | `#ffc4dd` |

`border-edge` is `border-strong`: cards, files, chips, reactions, menus and dialogs wear the page's dark sticker outline, while dividers stay `border-subtle` (the extension P4). So the shared hover edge (`border-strong`, docs/04 §9.6, §10) changes nothing in Matsuri: others' reaction chips, filter chips and clickable cards show hover by their `bg-hover` layer (a card also lifts to `shadow-2`), as on the page, which drew no edge hover.

### Steps

Which of Matsuri's tokens sit on which step (docs/04 §2.1 gives each step's role):

| Step | Typical tokens |
|---|---|
| 1 | `bg-app` (light), `bg-sidebar` and `text-on-accent` (dark) |
| 2 | `bg-sidebar` (light), `bg-app` (dark), `mention-bg` |
| 3 | `bg-rail` (light), `bg-raised` (dark), `accent-subtle`, status `-bg` |
| 4 | `bg-selected`, `mention-pill-bg`, `bg-overlay` (dark) |
| 5 | none (the page's pressed fill, now a state layer) |
| 6 | `border-subtle` |
| 7 | `border-strong` and `border-edge` (dark), `accent-border`, status `-border` |
| 8 | `border-strong` and `border-edge` (light), `text-disabled` |
| 9 | `accent-solid`, `accent-edge`, `focus-ring`, `unread-dot`, `border-control`, status `-solid` |
| 10 | `accent-solid-hover`, `danger-solid-hover` |
| 11 | `text-muted` (light), `text-secondary` (dark), `accent-text`, status `-text` |
| 12 | `text-primary`, `mention-pill-text` |

## 3. Type

Matsuri's type: **Plus Jakarta Sans** for everything people read and type, **Bricolage Grotesque** only for the names of places (workspace and channel titles, onboarding and empty-state headlines), **Space Mono** for code. Weight carries the energy: names are ExtraBold, body stays Regular. The values match the Matsuri identity page (*Typography*) that the owner chose.

### Faces

| Face | Family | Designer | Styles | Files | Licence |
|---|---|---|---|---|---|
| text | **Plus Jakarta Sans** | Tokotype (Gumpita Rahayu) | 400, 500, 700, 800, italic 400, italic 700 | `PlusJakartaSans-Regular.ttf`, `PlusJakartaSans-Medium.ttf`, `PlusJakartaSans-Bold.ttf`, `PlusJakartaSans-ExtraBold.ttf`, `PlusJakartaSans-Italic.ttf`, `PlusJakartaSans-BoldItalic.ttf` | `PlusJakartaSans-OFL.txt` |
| title | **Bricolage Grotesque** | Mathieu Triay | 800 | `BricolageGrotesque-ExtraBold.ttf` | `BricolageGrotesque-OFL.txt` |
| code | **Space Mono** | Colophon Foundry | 400 | `SpaceMono-Regular.ttf` | `SpaceMono-OFL.txt` |

- **Plus Jakarta Sans** (text): a modern, open geometric sans with real personality in its bold weights; reads well at 13–15 px; has tabular figures.
- **Bricolage Grotesque** (title): a characterful grotesque with ink traps, drawn here at its 14-pt optical size in ExtraBold. The page's font card said "ExtraBold at a display optical size", but the face it drew was the 14-pt one (checked against the file Google Fonts served the page), so that is the approved look.
- **Space Mono** (code): a quirky, retro monospace that suits code shared in a community; 0/O and 1/l/I are distinct.

### Ramp values

Sizes and line heights are px at 100 %, comfortable density (docs/04 §3.2 gives each role's job).

| Role | Face | Size / line height | Weight | Tracking wished | Figures |
|---|---|---|---|---|---|
| `display` | title | 34 / 38 | 800 | −4 % | proportional |
| `title` | title | 23 / 28 (workspace 21) | 800 | −2.5 % | proportional |
| `heading` | text | 16 / 22 | 800 | 0 % | proportional |
| `body` | text | 14.5 / 22 | 400 (button 700; mention 800) | 0 % | proportional |
| `body-strong` | text | 14.5 / 22 | 800 | 0 % | proportional |
| `label` | text | 14.5 / 20 | 400 (selected 700; unread 700; name 800) | 0 % | proportional |
| `small` | text | 13 / 20 (typing 12) | 500 (typing 400; typing-name 700; file-name 500; thread 500) | 0 % | proportional |
| `caption` | text | 12 / 16 (category 12; day-divider 12 / 22) | 400 (count 700; reaction 700; category 800; day-divider 800) | 0 % | tabular |
| `micro` | text | 11 / 14 | 800 (gutter-time 400) | 0 % | tabular |
| `code` | code | 12.5 / 20 | 400 | 0 % | fixed width |
| `body-compact` | text | 14 / 20 | 400 (mention 800) | 0 % | proportional |

- **Variants** (docs/04 §3.2): the workspace name in the sidebar head is `title` at 21 px, as on the page; buttons, tabs, segmented options and the jump pill set `body` at 700; a mention pill sets its role at 800; selected nav rows are `label` at 700 and unread ones at 700; your name in the account strip and every name in the message list are `label` at 800; counts are `caption` at 700, category labels at 800, and the day divider's label at 800 on a 22-px line; the typing line is `small` at 12 px and 400, its names at 700; a file's name and a thread summary's count are `small` at its own 500; a reaction's count is `caption` at 700, as the other counts; the gutter time is `micro` at 400.
- **No 600.** The page asked for weight 600 in about sixteen places but never loaded it, so the browser drew them at 700; Matsuri uses 700 there, as the owner saw it, and bundles no SemiBold.
- **Line heights.** The page set body at 14.5 / 22.5 (1.55) and the day label at 12 / 21.6; GPUI lays text on whole pixels, so they are 22 and 22. The page's own name row was 14.5 / 22.
- **`caption`** is 400, as the page's channel draws timestamps and file details (owner, 2026-12-09). The page's type ramp showed it at 800 ("09:14 · 12 members · TODAY"); the channel drew counts at 700 (asked as 600) and category and day labels at 800, and those keep their weight through the shared variants: `count` 700, `category` 800, `day-divider` 800.
- **Tracking wished.** The page tightened `display` by −0.04em and `title` by −0.025em, and loosened category and day labels and avatar initials by +0.02em and tile monograms by +0.01em. GPUI draws tracking 0 (docs/04 §3.2); if it gains letter spacing, these are Matsuri's values. Until then Bricolage titles sit a little looser than on the page; a tightened, renamed cut of Bricolage ExtraBold (OFL 1.1 allows it) would be the other way, but it needs a cut file per tracking (two for the titles alone) and can't loosen the text face's labels, so the part waits for GPUI.
- **Italic:** `body` italic uses Plus Jakarta Sans Italic and `body-strong` italic uses Plus Jakarta Sans Bold Italic. No ExtraBold Italic is bundled, so `body-strong` (800) drops to 700 in italic. Other weights in italic resolve to the nearest bundled italic (400 or 700). Bricolage Grotesque and Space Mono are never italic or bold: a bold or italic mark over inline code keeps Space Mono 400.
- **Avatar initials** use Plus Jakarta Sans 700 at 0.38 × the avatar size, in `text-on-avatar` (dark initials on pastel). The rail tile's monogram is Bricolage Grotesque 800, as on the page (in Plus Jakarta Sans 800, the title fallback, when a workspace's initials are characters Bricolage lacks).

### Numerals

| Face | Tabular figures |
|---|---|
| text | `tnum` feature |
| title | none (never for numbers that change) |
| code | fixed width |

- **Plus Jakarta Sans:** `tnum` is in the font's GSUB (checked in the 2.071 statics); the default figures are proportional (zero 732 units, one 371), the tabular ones are all 600 units wide. It has no tabular colon, so "12:05" keeps a proportional colon between tabular digits.
- **Bricolage Grotesque** has `tnum` too (629 units in ExtraBold), but the title face never sets numbers that change or need to line up, so none is turned on.
- **Space Mono:** every glyph is the same width.

### Coverage

Google Fonts lists Latin, Latin Extended and Vietnamese for Plus Jakarta Sans; the per-file coverage of the three bundled faces is not enumerated yet, and K1 lists it from the files. If a workspace or channel name has a character Bricolage doesn't cover, that whole title is drawn in Plus Jakarta Sans 800 at the same size and line height (docs/04 §3.1's title fallback). Some OS time formats put a narrow no-break space (U+202F) before "AM"/"PM"; the formatter's replacement (docs/04 §3.4) covers it whether or not the face has it.

### Font files

All files are TrueType (`glyf` outlines) under the **SIL Open Font License 1.1**, and none declares a Reserved Font Name (checked in each OFL.txt and in name IDs 0 and 13). Sizes are upstream bytes (KB = 1,000 bytes); "deflated" is about what `build.rs` stores in the binary (measured with gzip -9, the same deflate stream with an 18-byte wrapper, so rounded here).

| File to bundle | Upstream source (pin this commit) | Font version | Size | Deflated |
|---|---|---|---|---|
| `PlusJakartaSans-Regular.ttf` | `github.com/tokotype/PlusJakartaSans`, `fonts/ttf/PlusJakartaSans-Regular.ttf`, commit `18d1cd2f7ea10481919d2f05c1f7064b7307fc26` (2024-01-18; the latest release is 2.7.1); the Regular is byte-identical to the one at the commit `google/fonts` pins | 2.071 | 129.0 KB | ≈ 57 KB |
| `PlusJakartaSans-Medium.ttf` | same, `fonts/ttf/PlusJakartaSans-Medium.ttf` | 2.071 | 129.2 KB | ≈ 58 KB |
| `PlusJakartaSans-Bold.ttf` | same, `fonts/ttf/PlusJakartaSans-Bold.ttf` | 2.071 | 129.0 KB | ≈ 58 KB |
| `PlusJakartaSans-ExtraBold.ttf` | same, `fonts/ttf/PlusJakartaSans-ExtraBold.ttf` | 2.071 | 128.9 KB | ≈ 57 KB |
| `PlusJakartaSans-Italic.ttf` | same, `fonts/ttf/PlusJakartaSans-Italic.ttf` | 2.071 | 132.5 KB | ≈ 60 KB |
| `PlusJakartaSans-BoldItalic.ttf` | same, `fonts/ttf/PlusJakartaSans-BoldItalic.ttf` | 2.071 | 132.8 KB | ≈ 61 KB |
| `PlusJakartaSans-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `BricolageGrotesque-ExtraBold.ttf` | `github.com/ateliertriay/bricolage`, `fonts/ttf/BricolageGrotesque-ExtraBold.ttf` (the unprefixed static: opsz 14, wdth 100), commit `84745e5b96261ae5f8c6c856e262fe78d1d6efdd` (2023-07-19; the repository has no tags or releases) | 1.001 | 118.0 KB | ≈ 60 KB |
| `BricolageGrotesque-OFL.txt` | same, `OFL.txt` | — | 4.4 KB | — |
| `SpaceMono-Regular.ttf` | `github.com/googlefonts/spacemono`, `fonts/ttf/SpaceMono-Regular.ttf`, commit `329858c2c4dbd3476f972a4ae00624b018cf4b81` (2025-01-17); byte-identical to `google/fonts` `ofl/spacemono/SpaceMono-Regular.ttf` (not the processed file the Google Fonts CSS API serves) | 1.003 | 99.4 KB | ≈ 46 KB |
| `SpaceMono-OFL.txt` | same, `OFL.txt` (not the older `LICENSE.txt`) | — | 4.4 KB | — |

**Total:** about 1.0 MB of font files, about 460 KB deflated in the binary (Washi's set is about 415 KB and 225 KB). If K1 subsets, it uses v1's `pyftsubset` command (`client/ui-kit/assets/fonts/README.md`) and must keep `tnum`.

Not bundled: Plus Jakarta Sans SemiBold (the page drew 600 as 700) and its other weights; Bricolage Grotesque Bold (page chrome only), the 12-pt and 96-pt statics and the variable file (its default is the 96-pt master, about 10 % tighter); Space Mono Bold and the italics.

K1 checks three things in these files: how GPUI resolves name ID 1 against name ID 16 for the Medium and ExtraBold files (they share a typographic family with the Regular), that `tnum` works on Linux, and the coverage above. It also takes the designer credits from name ID 9.

### Cuts

None. Every style the ramp uses exists upstream as a static TTF, and each matches what the page drew glyph for glyph (Plus Jakarta Sans 400, 500, 700, 800 and italic 400 on all 194 glyphs Google served; Bricolage ExtraBold at opsz 14 on all 193). A tracking cut of Bricolage (§3, tracking wished) would be the first, and only with the owner's approval.

## 4. Shape

Chunky: every interactive thing has a 2-px line and a big radius, like a sticker on a page. The page's rows are 12, cards and messages 16, the composer 20 and dialogs 22; its buttons, toasts and code blocks are 14, its small buttons 10 and its mention pill 8, each through its own component radius, and its chips and reactions keep their 12 (`corner-pill`).

### Radii

| Token | px |
|---|---|
| `radius-xs` | 6 |
| `radius-sm` | 12 |
| `radius-md` | 16 |
| `radius-lg` | 20 |
| `radius-xl` | 22 |
| `radius-full` | 9999 |
| `radius-button` | 14 |
| `radius-icon-button` | 10 |
| `radius-send` | 9999 |
| `radius-row` | 12 |
| `radius-file-tile` | 12 |
| `radius-composer` | 20 |
| `radius-toast` | 14 |
| `radius-code` | 14 |
| `radius-mention` | 8 |

Concentric corners hold: a menu (`radius-lg`, 20) around rows (`radius-row`, 12) with 8 px between, and the composer (`radius-composer`, 20) around its round send button.

### Corners

The page's rounded-square avatars (a 14-px corner at 40, 8 at 24) and squircle rail tiles (16 at 48), at every size (the extension P2): a fraction with no limit, so every size has the same shape. Each wears a 2-px `border-strong` outline (`line-avatar`), drawn inside the size, the sticker's edge that keeps a pastel avatar apart from a pale surface; the page outlined only its 40- and 24-px avatars, so the 16- and 20-px ones have none (docs/04 §4), and avatars in a stack have no outline, only their `line-stack` ring.

Pills (chips, reactions, the jump pill and the day-divider label) are round up to 12, the page's chip and reaction corner: a 24-px pill is round and a 30-px reaction chip a soft rounded rectangle, as on the page. Count badges have the page's 8 (`corner-badge`): an 18-px badge is a rounded square with a soft corner, as on the page.

| Token | Fraction of the size | At most (px) |
|---|---|---|
| `corner-avatar` | 0.35 | none |
| `corner-tile` | 0.33 | none |
| `corner-pill` | 0.5 | 12 |
| `corner-badge` | 0.5 | 8 |
| `corner-presence` | 0.5 | none |
| `corner-dot` | 0.5 | none |

### Lines

Outlines, edges and control borders are 2, as on the page; the focus ring and its halo are 2 each; the bars that carry meaning are 4, the rail's pill 5.

| Token | px |
|---|---|
| `line-edge` | 2 |
| `line-divider` | 1 |
| `line-text` | 1 |
| `line-strong` | 2 |
| `line-control` | 2 |
| `line-focus` | 2 |
| `line-halo` | 2 |
| `line-selected` | 3 |
| `line-mention` | 4 |
| `line-tone` | 4 |
| `line-quote` | 4 |
| `line-rail-pill` | 5 |
| `line-badge-ring` | 3 |
| `line-stack` | 2 |
| `line-swatch` | 2 |
| `line-caret` | 2 |
| `line-avatar` | 2 |
| `line-row-ring` | 2 |
| `line-code` | 0 |
| `line-sent` | 0 |
| `line-code-lead` | 0 |
| `line-rail-edge` | 0 |

- From the page: the 2-px outline, the 4-px mention bar, the 5-px rail pill and the 3-px cut ring round a badge. `line-selected` (3) and `line-stack` (2) are chosen: the page drew no tab bar, and it drew stacked avatars with no ring.
- Dividers, pane edges and table rules are `line-divider`, 1 as on the page (the extension P4); the day divider's rules stay `line-edge`, 2 as on the page.
- The selected nav row wears the page's inset 2-px ring in `accent-border` (`line-row-ring`); code blocks have no edge (`line-code` 0), the page's borderless dark card; the rail has no rule beside the sidebar (`line-rail-edge` 0). All three extensions date from 2026-12-09.
- Text decorations are `line-text`, 1 px (the owner's extension of 2026-12-09, docs/04 §4): link underlines, strikethroughs, the input method's composition underline and the key cap's edge stay thin, as the page drew text, though Matsuri's edges are 2.

### Structure variants

What the D0 page draws (docs/04 §9.0):

| Variant | Choice | What it draws |
|---|---|---|
| `message-time` | `trail` | The time after the author's name, `space-2` after it on the same baseline |
| `day-divider` | `chip` | The label centred between two rules, in a `corner-pill` chip |
| `presence-shape` | `round` | Filled circle, crescent, circle with a bar, hollow ring |
| `workspace-hint` | `none` | The workspace name alone |

## 5. Depth

Matsuri's depth is the D0 page's sticker: **each raised thing sits on a hard shadow straight down, with no blur**, so it looks like a sticker on a page; overlays add one soft shadow under the hard one. Pressing a button removes its shadow (`shadow-pressed`) instead of moving it. In light the page is a plum-white and raised things are a touch whiter; in dark each level is a step lighter, and the black shadows still show as a hard ledge.

The layers are listed in paint order, bottom first (docs/04 §4.1); the colour is `shadow-ink` at the opacity shown.

| Token | Light: (x, y) · blur · spread · opacity, bottom first | Dark: the same, bottom first |
|---|---|---|
| `shadow-0` | none | none |
| `shadow-1` | (0, 3) · 0 · 0 · 26 % | (0, 3) · 0 · 0 · 100 % |
| `shadow-2` | (0, 4) · 0 · 0 · 26 % | (0, 4) · 0 · 0 · 100 % |
| `shadow-3` | (0, 14) · 11 · −10 · 24 % + (0, 5) · 0 · 0 · 26 % | (0, 14) · 11 · −10 · 100 % + (0, 5) · 0 · 0 · 100 % |
| `shadow-4` | (0, 18) · 12 · −10 · 24 % + (0, 6) · 0 · 0 · 26 % | (0, 18) · 12 · −10 · 100 % + (0, 6) · 0 · 0 · 100 % |
| `shadow-composer` | (0, 4) · 0 · 0 · 26 % | (0, 4) · 0 · 0 · 100 % |
| `shadow-button` | (0, 3) · 0 · 0 · 26 % | (0, 3) · 0 · 0 · 100 % |
| `shadow-pressed` | none | none |
| `shadow-sticker` | (0, 2) · 0 · 0 · 26 % | (0, 2) · 0 · 0 · 100 % |
| high-contrast outline | from level 3 | (0, 0) · 0 · 2, `border-strong` |

- **From the page.** The hard layer is the page's shadow colour at 2.2 times its alpha: 26 % of a deep plum in light, and in dark 2.2 × 55 %, which clamps to 100 % black. Cards are 3 px (level 1), the composer 4 (level 2, `shadow-composer` the same as `shadow-2`), menus and toasts 5 plus the soft layer (level 3); the page had no modal level, so dialogs (level 4) take 6 plus a deeper soft layer. The soft layer is the page's 22-px CSS blur, which is sigma 11 in GPUI; its −10 spread keeps it under the surface, and in GPUI a drop shadow's spread keeps the element's own corner radii.
- **Cheap and crisp.** A zero-blur layer takes GPUI's exact crisp path in every shader (Metal, wgpu): one quad, no blur pass. Keep sticker elements on whole pixels so the ledge stays sharp. A drop shadow is not cut out under a see-through element, so every surface that casts one is opaque.
- **`shadow-pressed` is empty**, not the page's `0 0 0`: a zero-offset layer can still leave a hairline of one device pixel where GPUI covers the bounds.
- **High contrast** has no drop shadows (docs/04 §4.1): levels 1 and 2 turn their edge `border-strong`, levels 3 and 4 add a 2-px outline in the same colour.
- **No rim** in any theme.
- **Stickers in lists.** Reaction chips and rail tiles rest on `shadow-sticker`, one 2-px zero-blur layer (the extension P3): one crisp quad each, no blur pass. The page drew the tiles at 3 and the reactions at 2; one token keeps both at 2. Pressing one flattens it (`shadow-pressed`), and high contrast has none.

## 6. Density values

Comfortable is the page's medium density; compact is the page's compact column.

| Token | Comfortable | Compact | Use |
|---|---|---|---|
| `size-control` | 40 | 32 | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | 32 | 28 | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | 36 | 28 | Icon buttons in headers and toolbars |
| `size-send` | 36 | 28 | The composer's send button |
| `size-row-nav` | 34 | 30 | Sidebar and side-navigation rows |
| `size-row-menu` | 34 | 28 | Menu, list-box and mention-picker rows |
| `size-row-line` | 44 | 36 | One-line list rows with an avatar (members, people, search results) |
| `size-chip` | 32 | 28 | Filter and removable chips |
| `size-reaction` | 30 | 24 | Reaction chips |
| `size-check` | 20 | 18 | Checkbox box and radio circle |
| `size-typing-dot` | 6 | 6 | A typing dot |
| `size-presence-row` | 12 | 10 | Presence badge on size-avatar-row avatars: sidebar DMs, the account strip |
| `size-icon-control` | 18 | 16 | Icon buttons, header actions, composer tools |
| `size-icon-send` | 18 | 16 | The send glyph in the send button |
| `size-emoji-reaction` | 16 | 14 | Emoji in a reaction chip, in a fixed box of this size |
| `size-emoji-jumbo` | 48 | 40 | Emoji in a message that is only emoji (jumbo) |
| `size-avatar-message` | 38 | 32 | Avatar in the message column |
| `size-avatar-row` | 24 | 20 | DMs in the sidebar, avatar stacks |
| `size-rail-tile` | 48 | 40 | Workspace tiles on the rail |
| `layout-rail` | 76 | 64 | Workspace rail |
| `layout-sidebar` | 256 | 240 | Sidebar default width; collapsible |
| `layout-header` | 62 | 52 | Pane header height (also the sidebar head) |
| `space-rail-gap` | 12 | 8 | Between workspace tiles on the rail |
| `space-sidebar-inset` | 10 | 8 | Sidebar rows inset from the sidebar's edges |
| `space-row-x` | 10 | 8 | Padding in nav and menu rows |
| `space-row-icon` | 10 | 8 | Icon to label in rows |
| `space-row-gap` | 2 | 0 | Between nav rows |
| `space-section` | 16 | 12 | Above a sidebar section heading |
| `space-message-plate` | 8 | 4 | Message plate from the pane edge |
| `space-message-x` | 12 | 10 | Padding inside the message plate |
| `space-message-y` | 6 | 4 | Above and below each message; a continuation, below only |
| `space-message-group` | 10 | 6 | More above a new author's run |
| `space-avatar-gap` | 14 | 10 | Avatar to text |
| `space-day` | 14 | 10 | Above and below a day divider |
| `space-composer-edge` | 14 | 10 | Composer from the pane's bottom (its sides: the reading column) |
| `space-composer-field` | 11 × 14 × 4 | 9 × 12 × 2 | Composer field padding: top × sides × bottom |
| `space-typing-dot` | 4 | 4 | Between the typing dots |
| `space-button-x` | 16 | 12 | Button side padding |

- **From the page:** rows 34 / 30, the rail tile 48 in a 76-px rail (compact 40 in 64), the header 62 / 52, the composer 14 / 10 from the edges, message padding 6 and 10 px between people. Two values moved: the message avatar is 38, a shared avatar size, where the page drew 40 (compact 32 is the page's), a deliberate difference the owner kept on 2026-12-09; and compact message padding is 4, on the grid, where the page had 3.
- Gaps between people: 6 + 10 + 6 = 22 px in comfortable, 4 + 6 + 4 = 14 px in compact.
- Compact density never goes below the 24-px target: reactions are 24.

## 7. Motion values

Matsuri's motion is springier than Washi's, in the same shared catalogue (docs/04 §7): things arrive quickly and land firmly, exits are shorter than entrances, and the one bounce is the reaction you add. Hover, press and channel or workspace switches are instant in every identity, so the page's 80-ms hover and 60-ms press are gone.

**Durations** (in and exit):

| Token | In | Exit |
|---|---|---|
| `duration-micro` | 80 ms | 60 ms |
| `duration-small` | 120 ms | 80 ms |
| `duration-medium` | 160 ms | 140 ms |
| `duration-large` | 240 ms | 160 ms |
| `duration-page` | 320 ms | 220 ms |
| `duration-reduced` | 100 ms | 80 ms |
| `duration-reduced` | 100 ms | 80 ms |

**Special durations:**

| Token | Value |
|---|---|
| `duration-settle` | 520 ms |
| `duration-arrive` | 160 ms |
| `delay-content` | 40 ms |
| `duration-burst` | 390 ms |
| `duration-loop` | 1100 ms |
| `duration-pulse` | 1400 ms |
| `duration-spin` | 800 ms |

**Easing curves:**

| Token | Value | Character | SVG `Easing` |
|---|---|---|---|
| `ease-enter` | `cubic-bezier(0.2, 0.9, 0.3, 1)` | Snappy start, firm landing | `EaseOutQuint` |
| `ease-exit` | `cubic-bezier(0.4, 0, 1, 1)` | Leaves quickly | `Quadratic` |
| `ease-move` | `cubic-bezier(0.3, 0, 0.2, 1)` | Quick and decisive | `EaseInOut` |
| `ease-settle` | `cubic-bezier(0.42, 0, 0.58, 1)` | Even | `EaseInOut` |
| `ease-linear` | `linear` | Constant | `Linear` |

**Springs:**

| Token | Stiffness, damping, mass | Damping ratio ζ | Overshoot | Time to 95 % / 99 % |
|---|---|---|---|---|
| `spring-settle` | 300, 34, 1 | 0.98 | none visible | about 270 / 370 ms |
| `spring-snug` | 520, 46, 1 | 1.01 | none (critically damped) | about 210 / 300 ms |
| `spring-lift` | 420, 18, 1 | 0.44 | about 21 % of the travel (from 50 %: peaks near 111 %) | about 105 ms to 95 %, settled by about 430 ms |

**The burst and the emoji you add:**

| Burst | Value |
|---|---|
| Dots on the ring | 8 |
| Ring radius | 15 → 35 px |
| Ring scale | 50 % → 115 % |
| Alpha | 1 → 0 |
| The emoji you add grows from | 50 % |
| The emoji's growth, at most | 11 px |

**Icon motion values** (docs/04 §8.6 says what each is for):

| Token | Value |
|---|---|
| `icon-nudge` | 4 px |
| `icon-dip` | 3 px |
| `icon-swing` | 18° |
| `duration-swing` | 690 ms |
| `icon-grow-from` | 0.5 |
| `icon-press-from` | 0.7 |
| `icon-press-turn` | −20° |
| `icon-sway` | 12° |
| `duration-tint` | 90 ms |
| `duration-tint-hold` | 510 ms |
| `duration-tint` | 90 ms |
| `duration-tint-hold` | 510 ms |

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

At 60 Hz the icon moments (docs/04 §8.6) and the burst run about this many frames: copy 5, chevron 7, inbox 12, send 17, bell 41, the burst 23. The bell's peaks are about +14.8°, −9.0°, +4.7°, −1.8°.

- **From the page:** a message fades in over 160 ms (`duration-arrive`) and a toast fades out over 140 (`duration-medium`); a pane's content fades in 40 ms after its surface starts to open (`delay-content`); the toast rises 12 px and the pill travels 8 (`move-toast`, `move-pill`); panels open in 240 and close in 160 (`duration-large`); the fresh wash settles in 520 (`duration-settle`); the burst is 390 ms; the typing loop is 1100 ms. `ease-enter` is the page's panel curve and `ease-exit` its quick ease-out.
- **Springs:** `spring-settle` is the page's `spring-firm` (300/34) and `spring-snug` a stiffer critically damped one. `spring-lift` is the page's `spring-pop` (420/14) with more damping: the page's own numbers overshoot about 32 % (from 50 % to about 116 %; the caption's "past 125 %" came from the CSS curve, not the spring), and docs/04 §7.1 allows "only a little". At 18 it overshoots about 21 %, still the springiest of the identities. The page's `spring-bounce` (320/20, toasts and the pill) has no use in the shared catalogue; the owner declined it on 2026-12-09.
- **The bell** keeps the page's 18° swing over 690 ms; its grow to 1.12 is dropped (icon moments never grow past 1). The page's send plane that flies off and springs back became the shared 4-px nudge, and the smile's wiggle is dropped, because add-reaction doesn't move (docs/04 §8.6). The owner declined all three on 2026-12-09 (§1).
- **Reduce motion** follows docs/04 §7 at the page's values: the reduced fade is 100 ms in and 80 out (`duration-reduced`), and the bell, the send arrow and the inbox tint `accent-text` over 90 ms and hold it 510 (`duration-tint`, `duration-tint-hold`).

## 8. Icons

Matsuri draws Phosphor's **duotone** weight (owner, 2026-12-09, after seeing [the icon weights page](design/identity/icon-weights.html)), with marks (`check`, `x`, `plus`, `minus`, `dots`) in regular wherever they appear, and the active set (pin, bookmark when on) in fill, in `accent-text`. A private forum keeps the forum glyph with a trailing lock.

| Weight | Status | Marks | Active (on) | Line units |
|---|---|---|---|---|
| **duotone** | approved | regular | fill | 16 / 256 |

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

- **The tone** is the icon's own colour token at Phosphor's 20 % (`second_tone` None, docs/04 §8.2): icons in `text-muted` at rest get a faint plum body; `text-on-accent` on `accent-solid` (send, a selected tile) gets a white 20 % body over fuchsia. The 20 % is exact on macOS; on Linux and Windows the mask's contrast lifts it to about 33 % with dark icon colours (K10 verifies).
- **Chevrons are carets**, closed triangles in duotone (docs/04 §8.4).
- **The page's icon moments** became the shared ones (docs/04 §8.6) with Matsuri's values (§7): the bell keeps its swing; the plane's fly-off and the smile's wiggle were declined by the owner on 2026-12-09 (§1).
