# Kizuna: Design Language v2 (desktop)

> **What this is:** the shared design language of the desktop app: every token's name and use, every rule, component, state and word. Three **identities** (§0) give the values: each is a whole look a person picks, written in its own part (`docs/04-identity-<id>.md`). This document never states an identity's look; its lint (`docs/design/doc_lint.py`) holds it to that.
> **Implementation:** `client/ui-kit` v2 design tokens, generated from `docs/design/design-tokens.json` v2, which `docs/design/tokens.py` builds per identity from `docs/design/palette.json` (colour, §2), the shared modules in `docs/design/` (this document) and `docs/design/identities/` (each part's values). `tokens.py --check` fails if this document, a part and the generated values differ; the contrast report and the reference page `design-language.html` come from the same run. v1's generator and outputs are in the `ui-v1` git tag only (`docs/design/` there; archived in P5, deleted in P6). No view ever uses a raw colour, size or duration; it uses a token from this document.
> **Status:** v2.0, signed off by the owner on 2026-12-09 (Q2): a shared document and three identity parts, all filled (D11–D13; §0 gives each one's status). (Its drafts, first one identity in one document, then the split into a shared document and parts (D11), and v1.9, the calm indigo language that desktop v1 was built with, are in git history.)

---

## 0. Identities

Kizuna has three identities. Each is a whole look: a person picks one, and it changes colour, type, shape, depth, density values, motion values and the icon weight together, never one of them alone. This section is the only one that names them; everything after it holds for all three.

| Identity | Part | Status | Icon weight | Mark weight | D0 page |
|---|---|---|---|---|---|
| **Matsuri** (祭り, festival) | [`docs/04-identity-matsuri.md`](04-identity-matsuri.md) | filled (D12) | duotone | regular | [`matsuri.html`](design/identity/matsuri.html) |
| **Washi** (和紙, hand-made paper) | [`docs/04-identity-washi.md`](04-identity-washi.md) | filled (D11) | regular | regular | [`washi.html`](design/identity/washi.html) |
| **Sumi** (墨, ink) | [`docs/04-identity-sumi.md`](04-identity-sumi.md) | filled (D13) | light | light | [`sumi.html`](design/identity/sumi.html) |

Matsuri is the default identity. The app and the generators use the **effective default**: the default identity when its part is filled, otherwise the first filled identity in this order. Today they are the same (Matsuri). A slot is listed, never built or checked; `tokens.py --strict` fails while any identity is a slot, and Q2 and K1 need it to pass.

**What an identity gives** (its part): colour values (scales, the sixteen people hues, every token in four themes); its faces and every role's size, line height, weight and the tracking it wishes; radii, the corners of avatars, tiles and pills, and line widths; shadow layers, the rim and the high-contrast outline; both values of every **D** token; durations, curves, springs, the burst and the icon motion values; the icon weight and the mark weight (§8.2); the owner approved every identity's two weights on 2026-12-09 after seeing the icon weights page; and its choice of each structure variant (§9.0), where its D0 page draws a component in a different structure:

| Part | `message-time` | `day-divider` | `presence-shape` | `workspace-hint` | `typing-dots` | `bell` |
|---|---|---|---|---|---|---|
| Matsuri | `trail` | `chip` | `round` | `none` | `wave` | `swing` |
| Washi | `trail` | `chip` | `round` | `none` | `wave` | `swing` |
| Sumi | `lead` | `plain` | `square` | `shortcut` | `step` | `tick` |

Its personality and voice notes sit there too.

**What an identity never changes** (this document): token names, uses and which tokens exist; step roles, contrast minimums and the pairs checked; type roles and their jobs; the space scale, fixed sizes, layout and breakpoints; elevation levels and what each means; which tokens change with density; the icon library, its mapping and the active set; the one emoji set (Noto); components (§9), states (§10), accessibility (§11) and the voice rules (§12). Shared in every identity, by the owner's decision: compact density, person-coloured names and the reaction burst; no window vibrancy; hover, press and switches are instant; no saturation setting.

**A part has eight headings**, in this order: 1. Personality and principles · 2. Colour · 3. Type · 4. Shape · 5. Depth · 6. Density values · 7. Motion values · 8. Icons. A filled part holds the value tables `tokens.py --markdown <id>` prints, pasted as they are; a slot has the eight headings, each with its slot line, its proposed icon weights and no tables (both checked). The generator inputs are `docs/design/identities/<id>*.py` (its README gives the status rules).

**Promotion rule.** A wish one part states (a value or a behaviour this document doesn't allow) stays in that part until the owner approves it for everyone; it then moves here as a rule and leaves the parts, and every filled part is checked against it in the same change.

**Extension rule.** A new shared token (a colour, size or line a part needs and this document lacks) needs the lead's approval, or the owner's if it changes what people see. It is added here with its use (and its contrast pairs, for a colour), with a value in every filled identity in the same change. For Washi it starts as a no-op alias of the value it replaces, so Washi's diff shows no change.

**Preferences** (Settings → Appearance; synced to the account): **identity** (the filled ones; while unset it follows the default identity, or the effective default while that is a slot, and it is stored only once the person picks one), **mode** (System, Light, Dark), **contrast** (System, Standard, High) and **density** (Comfortable, Compact), plus the font size (§11.1). System follows the OS: its appearance for the mode, its increase-contrast setting for contrast. Mode and contrast together give the theme: light, dark, high-contrast light or high-contrast dark (`design-tokens.json`, `preferences.theme_of`). Any change is one redraw (§7.3 row 17).

## 1. Principles

1. **Conversation first.** People and their words are the content; chrome recedes. The most saturated thing on screen is something the user needs to act on: an unread mention, a primary button, a focus ring.
2. **Surfaces, not glass.** Surfaces are opaque layers laid on each other. Depth comes from tone, an edge and the identity's shadows (§4.1), never from blur behind a surface, glow or gradients.
3. **One accent.** The accent marks only three things: you, what you can act on, and what needs you. Status colours are only for status, people colours only for people; none of them is ever decoration. Where you are counts as yours: the selected row, and the channel header's glyph where a part points `text-header-glyph` at `accent-text` (its §2 says so); a part that keeps the glyph muted changes nothing.
4. **Room to breathe.** Comfortable by default, with space between people. A compact density exists for those who want more on screen (§6), but the default is relaxed.
5. **Motion that explains.** Things ease in and settle. Nothing blinks, loops or pulses to get attention. The one burst of delight is a new reaction (§7). Reduce motion is always respected.
6. **Fast to scan.** Hierarchy comes from weight and colour before size; alignment sits on a 4 px grid; times and counts use tabular numbers.
7. **Kind words.** States say what happened and what to do, in plain words: "Couldn't send. Try again." Never codes, never blame (§12).
8. **Keyboard first, pointer friendly.** Every action has a visible focus state and a shortcut; every target is at least 24 × 24 px.
9. **Never colour alone.** Presence, unread, mentions, errors and people always pair colour with a shape, icon or text.
10. **One design, four themes, three identities.** Light, dark and both high-contrast themes are the same design with different token values, never separate designs; an identity changes values, never the design (§0). Each identity has one palette: no saturation setting and no custom accent.

## 2. Colour

Every colour comes from `docs/design/palette.py`, which builds each filled identity's scales in OKLCH from its part's inputs (`docs/design/identities/<id>_colour.py`), resolves the semantic tokens of all four themes, writes `docs/design/palette.json` and checks contrast (WCAG 2.2). This section is shared: the step roles, the token names and uses, the people model and the rules. Each part's §2 gives the values (`python3 docs/design/palette.py --markdown <id>`); the tables below are `python3 docs/design/palette.py --markdown`. Values are sRGB hex, `#rrggbbaa` where translucent; the kit turns them into GPUI `Hsla` once, when the theme is built.

### 2.1 Scales

Six scales of 12 steps (`neutral`, `accent`, `success`, `warning`, `danger`, `info`), each step with one role (Radix's model). Each identity uses one lightness ladder per base theme, so step *n* has the same job and about the same lightness in every hue; its part says how chroma tapers and which steps are tuned for contrast. Chroma is reduced where a colour would fall outside sRGB, keeping hue and lightness. The high-contrast themes start from the light or dark scales and replace the values that need to be stronger.

| Step | Role |
|---|---|
| 1 | App background |
| 2 | Subtle background |
| 3 | UI element background |
| 4 | Hovered UI element |
| 5 | Selected / active element |
| 6 | Subtle border, separator |
| 7 | UI element border |
| 8 | Strong border, hovered border |
| 9 | Solid fill |
| 10 | Hovered solid fill |
| 11 | Low-contrast text |
| 12 | High-contrast text |

Steps 9 and 10 are saturated; they cover small areas only (buttons, pills, dots, a bar).

**People.** Sixteen slots for everyone else and one reserved for you (G39, owner decision 15, 2026-12-18). A person may choose their colour (Settings → Profile, the catalog's `picture_colour`, 0 to 15: a slot); with none chosen they get a slot from a stable hash of their account ID (FNV-1a, mod 16), so they keep their colour on every device and in every place their avatar or name shows. Your own account gets `-self`, the accent hue, unless you chose a colour; no slot's hue comes within 50° of the accent, and no two slots' hues come within 12° of each other (the checker fails if one does). Slots 1 to 6 are the six hues each identity had before G39 (a colour already chosen, and a workspace's icon colour, keep their look); slots 7 to 16 sit between them. A colour choice lists the slots in hue order, going round from the accent (each identity's `people.order` in the tokens). Each theme uses one lightness and chroma for all avatar fills and one for all names, so every person is equally readable, and the initials are checked on every fill in every theme. Each part's §2 gives the sixteen hues, their names and the lightness and chroma per theme.

### 2.2 Semantic tokens

UI code uses **only** these names; switching theme or identity swaps the values. Names are kebab-case here and in `design-tokens.json`, and snake_case fields in Rust (`bg-app` is `colors.bg_app`). The raw scale steps are in `palette.json` for the generators and the reference page, never for views.

- **Surfaces** step from back to front: **rail < sunken < sidebar < app < raised < overlay**. In light and dark each is a distinct value, so a card never melts into the page and a menu never melts into a card (the checker fails if two match). The high-contrast themes may share values (white, or black) because there every edge has a visible border.
- **State layers** (`bg-hover`, `bg-control`, `bg-pressed`, `text-selection`) are translucent, laid over whatever surface is underneath. One value works on every surface, and a chip inside a hovered row stays a step apart from the row. `bg-selected` and `bg-highlight` are opaque.
- **Depth.** `shadow-ink` is the colour of every drop shadow and is opaque here; each shadow layer applies its own opacity (§4.1). `rim-light` is the top-edge highlight where an identity has a rim, and `scrim` dims everything behind a modal.
- **Status triplets.** Each status (success, warning, danger, info) has a background (`-bg`), a border (`-border`) and a text-and-icon colour (`-text`) that are used together on banners, toasts and inline notices, plus `-solid` for dots, filled badges and buttons.
- **People.** `avatar-*` are the fallback fills behind initials (in `text-on-avatar`) when someone has no picture. `name-*` colour a sender's name only when the user turns on the **Colour names by person** option (off by default); otherwise names are `text-primary`.

| Token | Use |
|---|---|
| `bg-rail` | Workspace rail: the furthest back. |
| `bg-sunken` | Text inputs and code blocks: set into the surface. |
| `bg-sidebar` | Channel sidebar: one step back from bg-app. |
| `bg-app` | Main pane and message list (surface 0). |
| `bg-raised` | Cards, attachments, the composer (surface 1); with border-edge and its level's shadow (§4.1). |
| `bg-overlay` | Menus, popovers, dialogs, toasts (surface 2). |
| `scrim` | Backdrop behind modals. |
| `rim-light` | Top-edge highlight on raised surfaces where the identity has a rim (none in high contrast, §4.1). |
| `shadow-ink` | Colour of every drop shadow, only ever at a level's opacity (§4.1). |
| `bg-hover` | State layer: hovered rows, messages, items and ghost buttons. |
| `bg-control` | Resting fill of soft buttons, chips and tags. |
| `bg-pressed` | State layer: pressed, and hovered chips or soft buttons. |
| `bg-selected` | Selected channel or row (opaque); text-primary sits on it. |
| `bg-highlight` | A message you jumped to (link, search, pin, reply): a marker tint, apart from the accent, that fades out. |
| `text-selection` | Selected text in messages and inputs. |
| `border-subtle` | Dividers, pane edges and the edges of sunken things (wells, fields, code blocks). |
| `border-edge` | Edges of raised and interactive things at rest: cards, panels, files and link cards, reaction and filter chips, menus, popovers, toasts and dialogs (decorative; the fill marks the control). |
| `border-strong` | Emphasised dividers; edges of floating toolbars. |
| `border-control` | Outlines of inputs, checkboxes, radios and switches (3:1). |
| `text-primary` | Body text and names on every surface. |
| `text-secondary` | Secondary labels, channel names in the sidebar. |
| `text-muted` | Timestamps, hints, muted channels. |
| `text-header-glyph` | The channel kind glyph before the name in the channel header (3:1). |
| `text-disabled` | Disabled controls only (exempt from contrast; pair with a tooltip). |
| `accent-solid` | Primary buttons, active switches, the mention bar. |
| `accent-solid-hover` | Primary hover and press: moves away from text-on-accent, so contrast only grows. |
| `accent-subtle` | Accent-tinted fills: your reaction chip, a just-sent message. |
| `accent-border` | Edge of accent-subtle fills: filter chips that are on, choice cards, the Today ring. |
| `accent-edge` | Edge of your own reaction chip at rest, on its accent-subtle fill (decorative: the fill and the count mark it). |
| `accent-text` | Links and accent labels. |
| `text-on-accent` | Text and icons on accent-solid. |
| `focus-ring` | Keyboard focus ring (line-focus), drawn inside the control over a bg-app halo (line-halo; ring-focus, §4.1) (3:1). |
| `mention-bg` | Row of a message that mentions you, with an accent-solid bar on its left edge. |
| `mention-pill-bg` | The inline @name or @here pill. |
| `mention-pill-text` | Text of the @name pill. |
| `unread-dot` | Unread mark: the pill on the rail and the dot (size-dot; a badge without a count). |
| `badge-bg` | Count badges: the mention count on rows and rail tiles (3:1). |
| `badge-text` | Text and numbers on badge-bg. |
| `code-bg` | Code blocks. |
| `code-text` | Text of code blocks, on code-bg; syntax colours sit on it too. |
| `code-muted` | Quiet marks on code-bg: a code block's language label, its copy icon at rest and its scroll thumb while hovered. |
| `code-inline-bg` | Inline code: the chip behind code in running text (messages, the composer). |
| `code-inline-text` | Text of inline code, on code-inline-bg. |
| `code-keyword` | Syntax: keywords. |
| `code-string` | Syntax: strings. |
| `code-comment` | Syntax: comments. |
| `success-bg` | Success banner and toast fill (status triplet). |
| `success-border` | Success banner edge (status triplet; decorative). |
| `success-text` | Success text and icons (status triplet). |
| `success-solid` | Success dots and filled badges (3:1). |
| `warning-bg` | Warning banner and toast fill (status triplet). |
| `warning-border` | Warning banner edge (status triplet; decorative). |
| `warning-text` | Warning text and icons (status triplet). |
| `warning-solid` | Warning dots and filled badges (3:1). |
| `danger-bg` | Danger banner and toast fill (status triplet). |
| `danger-border` | Danger banner edge (status triplet; decorative). |
| `danger-text` | Danger text and icons (status triplet). |
| `danger-solid` | Danger dots and filled badges (3:1). |
| `danger-solid-hover` | Danger button hover and press. |
| `text-on-danger` | Text on danger-solid. |
| `info-bg` | Info banner and toast fill (status triplet). |
| `info-border` | Info banner edge (status triplet; decorative). |
| `info-text` | Info text and icons (status triplet). |
| `info-solid` | Info dots and filled badges (3:1). |
| `presence-online` | Online: filled circle. |
| `presence-idle` | Idle: crescent. |
| `presence-dnd` | Do not disturb: circle with a bar. |
| `presence-offline` | Offline: hollow ring. |
| `text-on-avatar` | Initials on avatar-1 to avatar-16 and avatar-self. |
| `avatar-1` | Avatar fallback fill, people slot 1: the colour chosen, or picked by account ID. |
| `avatar-2` | Avatar fallback fill, people slot 2: the colour chosen, or picked by account ID. |
| `avatar-3` | Avatar fallback fill, people slot 3: the colour chosen, or picked by account ID. |
| `avatar-4` | Avatar fallback fill, people slot 4: the colour chosen, or picked by account ID. |
| `avatar-5` | Avatar fallback fill, people slot 5: the colour chosen, or picked by account ID. |
| `avatar-6` | Avatar fallback fill, people slot 6: the colour chosen, or picked by account ID. |
| `avatar-7` | Avatar fallback fill, people slot 7: the colour chosen, or picked by account ID. |
| `avatar-8` | Avatar fallback fill, people slot 8: the colour chosen, or picked by account ID. |
| `avatar-9` | Avatar fallback fill, people slot 9: the colour chosen, or picked by account ID. |
| `avatar-10` | Avatar fallback fill, people slot 10: the colour chosen, or picked by account ID. |
| `avatar-11` | Avatar fallback fill, people slot 11: the colour chosen, or picked by account ID. |
| `avatar-12` | Avatar fallback fill, people slot 12: the colour chosen, or picked by account ID. |
| `avatar-13` | Avatar fallback fill, people slot 13: the colour chosen, or picked by account ID. |
| `avatar-14` | Avatar fallback fill, people slot 14: the colour chosen, or picked by account ID. |
| `avatar-15` | Avatar fallback fill, people slot 15: the colour chosen, or picked by account ID. |
| `avatar-16` | Avatar fallback fill, people slot 16: the colour chosen, or picked by account ID. |
| `avatar-self` | Your own avatar fallback: the accent hue, reserved for you. |
| `name-1` | Name colour, people slot 1, when names are coloured by person. |
| `name-2` | Name colour, people slot 2, when names are coloured by person. |
| `name-3` | Name colour, people slot 3, when names are coloured by person. |
| `name-4` | Name colour, people slot 4, when names are coloured by person. |
| `name-5` | Name colour, people slot 5, when names are coloured by person. |
| `name-6` | Name colour, people slot 6, when names are coloured by person. |
| `name-7` | Name colour, people slot 7, when names are coloured by person. |
| `name-8` | Name colour, people slot 8, when names are coloured by person. |
| `name-9` | Name colour, people slot 9, when names are coloured by person. |
| `name-10` | Name colour, people slot 10, when names are coloured by person. |
| `name-11` | Name colour, people slot 11, when names are coloured by person. |
| `name-12` | Name colour, people slot 12, when names are coloured by person. |
| `name-13` | Name colour, people slot 13, when names are coloured by person. |
| `name-14` | Name colour, people slot 14, when names are coloured by person. |
| `name-15` | Name colour, people slot 15, when names are coloured by person. |
| `name-16` | Name colour, people slot 16, when names are coloured by person. |
| `name-self` | Your own name when names are coloured by person: the accent hue. |

**Renamed from v1** (everything else keeps its v1 name and meaning):

| v1 | v2 | Why |
|---|---|---|
| `success`, `warning` | `success-solid`, `warning-solid` | Status sets are now triplets plus a solid; icons use `-text` |
| `danger` | `danger-solid` (fills, dots) or `danger-text` (icons) | v1 had both `danger` and `danger-solid` with the same light value |
| `mention-text` | `mention-pill-text` | The @name now sits on its own pill (`mention-pill-bg`), not on the row |
| `avatar-1` … `avatar-8` | `avatar-1` … `avatar-16`, `avatar-self` | Sixteen hues for others (G39), the accent reserved for you |
| theme `high-contrast` | `high-contrast-light`, `high-contrast-dark` | High contrast exists in both appearances, as macOS's "Increase contrast" does |
| scales `neutral-50` … `-950`, `indigo-*`, `green-*`, `amber-*`, `red-*`, `ink-0` … `-7` | `neutral`, `accent`, `success`, `warning`, `danger`, `info`, steps 1–12 | 12 steps with one role each; dark surfaces come from the dark ladder instead of a separate ink run |

New in v2: `bg-highlight`, `text-selection`, `accent-border`, `accent-edge`, `mention-pill-bg`, the `-bg` and `-border` of every status, the whole `info` set, `code-bg`, `code-text`, `code-muted`, `code-inline-bg`, `code-inline-text`, `code-keyword`, `code-string`, `code-comment`, `shadow-ink`, `unread-dot`, `badge-bg`, `badge-text`, `avatar-self` and `name-1` … `name-self`.

### 2.3 Rules

- **Contrast (WCAG 2.2).** Text is at least 4.5:1, and UI parts (control outlines, the focus ring, solid fills, presence shapes, status dots) at least 3:1. The high-contrast themes ask for 7:1 and 4.5:1. Translucent tokens are checked laid over each surface they are drawn on. `palette.py` checks 536 pairs per theme in each identity (2,144 an identity) and exits 1 if any fails; `text-disabled` and the decorative status borders are exempt.
- **Every surface a message sits on** is checked for `text-primary`, `text-secondary`, `text-muted`, `accent-text` and every `name-*`: `bg-app`, `bg-raised`, `bg-highlight`, `mention-bg`, `accent-subtle` and `danger-bg`, each plain and hovered (`bg-hover` over it). That covers the plain message, the hovered one, the one you jumped to, the one that mentions you, the thread pane on either `bg-app` or `bg-raised`, your message while it is pending or queued and a message that has just arrived (the fresh tint, `accent-subtle`), and your message that failed (`danger-bg`, where `danger-text` is checked on the hovered tint too).
- **Tags** (`text-secondary` and `text-muted` on a `bg-control` fill, §9.7) are checked on `bg-sidebar`, `bg-overlay` and every message surface. On a hovered, pressed or selected row (sidebar, menu or list) and on a hovered tinted message (mention, highlight, fresh or failed) a tag drops its fill and keeps its text, so those pairs are the row's or the message's own.
- **Presence marks** (§9.7) are checked on every ground a mark's ring is cut into: `bg-app`, `bg-sidebar`, `bg-raised`, `bg-overlay` and `bg-selected`, each plain, hovered and pressed (`bg-hover` or `bg-pressed` over it), because the ring follows the row's state layer.
- **Hover moves away from the text.** `accent-solid-hover` and `danger-solid-hover` change in the direction that makes the text on them stronger: deeper under light text, lighter under dark text. Contrast never drops on hover.
- **Mentions of you:** the row is `mention-bg` with an `accent-solid` bar on its left edge (colour plus shape); the @name itself is a pill, `mention-pill-text` on `mention-pill-bg`, for anyone mentioned.
- **Jumping to a message** (a link, search result, pin or reply) tints it `bg-highlight`, a marker tint kept apart from the accent, which then fades away (timing in §7).
- **Unread** is a bold name in `text-primary`, and the rail's unread pill and the unread dot are `unread-dot`; the **mention count** is a `badge-bg` pill with `badge-text`. Muted channels drop to `text-muted` and never show a pill unless you were mentioned.
- **The accent means you, action or attention.** It is never used for decoration, branding flourishes or large fills; steps 9–10 cover small areas only.
- **Status colours mean status.** Green, amber, red and blue are never decoration, and people hues never stand in for status.
- **People colours are identity, not meaning.** A person's colour is always beside their name or initials, never on its own. Person-coloured names are off by default; when on, they apply to sender names in the message list and the thread pane only (the sidebar, member list and menus keep `text-primary`). Your own name and fallback avatar use the reserved accent hue.
- **One palette per identity.** No saturation setting, no custom accent, no per-workspace theme colours. Colour comes only from tokens: no raw hex, `rgb()` or `hsla()` in views, and no gradients.
- **GPUI:** colours are `Hsla`, converted once from the hex here when the theme is built. Translucent tokens are fills with alpha over the surface; the checker composites them in gamma-encoded sRGB with 8-bit alpha, as GPUI paints them from the hex; a layer over a tint over a surface folds from the top down. Divs have no transforms, so colour and opacity carry most state changes.

## 3. Typography

Every identity has three faces, each with one job: a **text** face for everything people read and type, a **title** face for the names of places, and a **code** face. One set of fonts on every OS (v1's rule that macOS uses its system font for UI text is gone), all bundled as **static TrueType files**, because GPUI's text system doesn't use variable-font axes. Each part's §3 names its faces, gives every role's values and lists its files.

### 3.1 Faces

| Face | Used for |
|---|---|
| text | All UI and message text |
| title | Names of places: workspace and channel titles, onboarding and empty-state headlines. It may be the text face |
| code | Code: blocks and inline code. A part may also set `caption` in it (§3.2) |
| Emoji | In text: the OS emoji font, through fallback (§3.4). Standing on their own: **Noto**, drawn by the kit (§8.8), the same in every identity |

**The title face is never used for running text, numbers that change, or anything a person types.** If a workspace or channel name has a character the title face doesn't cover, that whole title is drawn in the **title fallback** (the text face's bold, at the same size and line height; the part names it), rather than mixing faces with fallback glyphs inside one name. Check once per title string with the font's character map, and cache the result with the string (K11).

**Emoji in text.** An emoji in a line of text takes the size of the role around it, sits on the same baseline, and never makes the line taller: the role's line height holds. Emoji in text come from the OS emoji font through the fallback chain (§3.4). Kizuna bundles no emoji font for text for now, because GPUI can't draw Noto's font formats on macOS and Windows; text emoji move to Noto as soon as it can (§8.8.1). An emoji that stands on its own (a reaction, a message that is only emoji, the picker, the composer's emoji menu) is drawn by the kit from Noto's art, at the sizes in §8.8.2.

### 3.2 The ramp

Eleven roles; each part gives every role's face, size and line height (px at 100 %, comfortable density; one px is one GPUI logical pixel), weight, figures and the tracking it wishes.

| Role | Used for |
|---|---|
| `display` | Onboarding and empty-state headlines |
| `title` | Channel name in the header, workspace name in the sidebar header, dialog and settings-page titles |
| `heading` | Section headers in settings, panels and dialogs |
| `body` | Message text, most UI text, inputs and the composer |
| `body-strong` | Author names, bold in messages |
| `label` | Sidebar rows, member rows, menu items |
| `small` | Secondary text: channel topic, file details, thread summary, the account strip, hints under inputs |
| `caption` | Timestamps, counts, category labels, the day divider |
| `micro` | Unread and mention badges, key-hint caps |
| `code` | Code blocks; inline code takes this role's size inside the line height of the role around it |
| `body-compact` | Message text in compact density |

- **Variants.** A few roles have a named weight, line height or size that components ask for by name, never by number; every part's §3 gives each one: `title` workspace size, `body` button and mention weights, `body-compact` mention weight, `label` selected, unread and name weights, `small` typing, typing-name, file-name and thread weights, `small` typing size, `caption` count, reaction, category and day-divider weights, `caption` category and day-divider sizes, `caption` day-divider line height, `micro` gutter-time weight.
- **Code** uses the code face, always; inline code takes the `code` role's size inside the line height of the role around it. Besides code, a part may set `caption` (measured text: times, counts, category labels, the day divider) in its code face, at weights that face bundles; no other role. Its part says so. The gutter time is a time too, so it takes `caption`'s face, at `micro`'s size and its gutter-time weight (checked: that face bundles the weight).
- **Density.** §6 owns which parts change in compact density. The only type size compact density may use is `body-compact`; every other role stays the same.
- **Tracking is 0 everywhere,** because GPUI's `TextStyle` has no letter-spacing (checked in 0.3.15 and 0.3.16). Each part states the tracking it wishes per role; if GPUI gains letter-spacing, those apply.
- **Italic** is a style of a role, not a role: each part says which bundled italic each weight resolves to. The title and code faces are never italic or bold: a bold or italic mark over inline code keeps the code face's regular.
- **Hierarchy** comes from weight and colour first, size second. The message list uses only `body`, `body-strong`, `small`, `caption`, `micro` and `code`. Text colours (`text-primary`, `text-secondary`, `text-muted`, `accent-text`) belong to §2.
- **Minimum size.** `micro` is for badges, key caps and the gutter time only. Text people read is never below `caption`, and paragraphs are never below `small`.
- **User scaling.** The font-size setting (90 %–130 %) multiplies every size and line height in the ramp. Line heights are rounded to whole pixels after scaling.
- **Avatar initials** use the face, weight and size factor the part gives; so does a rail tile's monogram, in the face, weight and size factor its part names (the title face is allowed: a workspace is a place; so is the code face, where the part sets `caption` in it). Avatar sizes belong to §4. Both are one line as tall as their size rounded up to a whole pixel, take `label`'s fallback fonts, and follow the avatar or tile, not the font-size setting.

### 3.3 Numerals

`caption` and `micro` use **tabular** figures: through the text face's `tnum` feature (GPUI's `FontFeatures`, `("tnum", 1)`) or a fixed-width face; each part's §3 says which. So do times, counts, badges, file sizes, durations, upload progress and any number in a column or one that changes while shown. Numbers in running text (`body`, `small`) stay proportional where the text face has proportional figures; a text face whose only figures are tabular sets them tabular, and its part says so (`"proportional": False` in its numerals; `tokens.py --check` holds every role's figures to what its face can draw). A face without tabular figures never sets numbers that change or need to line up.

Badge counts over 99 show "99+", so a badge never grows past three characters.

### 3.4 Fallback per OS

Each identity's faces cover Latin; its part says how far (Coverage). User names, channel names and messages can be in any script, so every other character comes from the OS through GPUI's font fallback. GPUI tries the families in the style's `FontFallbacks` list first, then the platform's own fallback.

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
| Emoji in text (§8.8.1: none bundled until GPUI draws Noto's COLRv1 font) | Apple Color Emoji | Segoe UI Emoji | Noto Color Emoji |

- **Han characters follow the reader's language,** not the writer's. A name in kanji is drawn with Japanese glyph shapes on a Japanese system and Chinese shapes on a Chinese one. That is what every native app does, and we can't know a name's language. macOS and Windows already work this way.
- **Linux needs one fix (K1).** cosmic-text picks the CJK font only when the locale is exactly `ja`, `ko`, `zh-TW` or `zh-HK`, but real locales are `ja-JP`, `ko-KR` and so on. Without a fix, kanji fall to Noto Sans CJK SC, while kana always go to JP. So on Linux the kit puts one family at the head of `FontFallbacks`, chosen from the locale's language: `ja*` → Noto Sans CJK JP, `ko*` → Noto Sans CJK KR, `zh-TW` or `zh-Hant*` → Noto Sans CJK TC, `zh-HK` → Noto Sans CJK HK, anything else → none.
- **What each OS must have.** All the macOS fonts above ship with macOS. On Windows 11, Segoe UI, Segoe UI Emoji, Segoe UI Symbol, Yu Gothic UI, Microsoft YaHei UI, Microsoft JhengHei UI and Malgun Gothic are in the default install; Meiryo UI and the other CJK families are optional Feature-on-Demand packs, so we don't rely on them. On Linux, the CJK fonts come from distribution packages (`fonts-noto-cjk` on Debian and Ubuntu, `noto-fonts-cjk` on Arch, the `google-noto-sans-cjk` fonts on Fedora). The Linux packages should list them as recommended dependencies, along with Noto Sans and Noto Color Emoji. Without them, CJK text may show as missing-glyph boxes.
- **Times.** Some OS time formats put a narrow no-break space (U+202F) before "AM"/"PM", and a text face may lack that character. The formatter replaces it with U+00A0, so the gap comes from the text face, not a fallback font.
- **A Gallery page (K3)** shows, on each OS and in every identity, the test line `Kizuna Ωμέγα Привет Tiếng Việt 日本語 中文 한국어 עברית العربية ⌘⌥⇧ 👍 🇯🇵` in `body`, `body-strong` and `title`. It shows that the fallback fonts above are the ones drawn, that the weight carries into fallback faces, and that right-to-left runs are ordered correctly. GPUI's bidirectional support hasn't been checked yet. Whether a title face covers a given name (the title fallback, §3.1) is K11's to build and test.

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

### 3.6 Font files

Every bundled face is TrueType (`glyf` outlines). The kit's font test checks for the `00 01 00 00` header, so every file is TTF, never OTF/CFF. Every face is under the **SIL Open Font License 1.1** (or as free). A face with no Reserved Font Name may be subset or cut under its original names. A family that reserves its name ships its files unmodified: no subsetting, no cut, no rename (a modified file may not keep the reserved name). Its part says so (the face's `reserved_name` in its type module, and `tokens.py --check` fails a cut or a subset of such a face), and the kit's font step never subsets it. Each family's `OFL.txt` ships next to the files and in the app's notices, as v1 does today. Each part's §3 lists its files, their pinned sources, sizes and deflated sizes.

**Outside the parts:** `Noto-COLRv1.ttf` (5.0 MB upstream) is in the binary too, but as image data for the emoji the kit draws, never as a text font or in `FontFallbacks`; it and the gzipped Lottie animations (about 5.3 MB) are listed in §8.8.1.

### 3.7 Cutting a static instance

When a face exists upstream only as a variable font (or its static files are not the face the D0 page showed), the part documents a **cut**: one static instance per weight it needs, made once with fontTools, renamed so it never clashes with an installed copy, and committed with the fonts. The part gives the axes, the steps and the result; K1 checks hinting on Windows at 100 %.

## 4. Spacing, size, shape and elevation

A 4-px grid with an 8-px rhythm, shapes whose radius grows with the size of the thing, edges drawn as line tokens and shadows from one light above. Views use only the tokens below, never a raw number. A token marked **D** has a second value in compact density; §6 lists every one of them, and each part's §6 gives both values.

### Grid and space

- **Base unit 4 px; rhythm 8 px.** Gaps between groups and regions are multiples of 8 where they can be.
- **Half steps** (2, 6, 10, 14) exist for insets inside controls and rows, where round shapes need them. They are never used for gaps between regions.
- **Heights of controls and rows are even**, so text and icons centre on whole pixels. `tokens.py --check` holds every part's §6 values to this, to the 24-px target in both densities and to compact being no larger than comfortable.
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
| `space-4-5` | 18 | Pane header padding on the leading side (every D0 page) |
| `space-5` | 20 | Between groups where `space-4` is too tight |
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
| `size-control` | **D** | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | **D** | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | **D** | Icon buttons in headers and toolbars |
| `size-send` | **D** | The composer's send button |
| `size-tool` | 28 | Floating and selection toolbar tools |
| `size-row-nav` | **D** | Sidebar and side-navigation rows |
| `size-row-menu` | **D** | Menu, list-box and mention-picker rows |
| `size-row-line` | **D** | One-line list rows with an avatar (members, people, search results) |
| `size-row-section` | 22 | Section header and group label rows; a section header's hit area is 24 tall (§9.4) |
| `size-row-table` | 48 | Table rows |
| `size-tab` | 38 | Tabs |
| `size-chip` | **D** | Filter and removable chips |
| `size-reaction` | **D** | Reaction chips |
| `size-check` | **D** | Checkbox box and radio circle |
| `size-switch` | 36 × 22 | Switch track (knob 16, 3 px inset) |
| `size-badge` | 18 | Count badge height and minimum width |
| `size-dot` | 8 | Unread dot, badge without a count |
| `size-typing-dot` | **D** | A typing dot (§9.6) |
| `size-time-lead` | 34 | The time column at the start of a message's name line, where `message-time` is `lead` (§9.0) |
| `size-presence-row` | **D** | Presence badge on `size-avatar-row` avatars: sidebar DMs, the account strip |
| `size-progress` | 4 | Progress bar track |
| `size-scrollbar` | 6 (8 hovered) | Scroll thumb; its track is 12 |

**Icons** (Phosphor, on its 256 grid; which glyph goes where, and in which weight, is §8)

| Token | px | Use |
|---|---|---|
| `size-icon-xs` | 12 | Section chevrons, the × in a chip |
| `size-icon-sm` | 14 | Inline with `small` text: reply quote, read check, toned text |
| `size-icon-md` | 16 | Rows, menus, buttons with a label, inputs |
| `size-icon-control` | **D** | Icon buttons, header actions, composer tools |
| `size-icon-send` | **D** | The send glyph in the send button |
| `size-icon-lg` | 20 | Rail tiles, file tiles, toolbar emphasis |
| `size-icon-xl` | 24 | A spinner on its own |
| `size-icon-empty` | 32 | Empty and error states |

**The Kizuna mark** (drawn by the kit from its own file, never an icon: §8.1)

| Token | px | Use |
|---|---|---|
| `size-mark` | 88 | The Kizuna mark on the launch screen (§9.5) |

**Media in messages**

| Token | px | Use |
|---|---|---|
| `size-attachment-max` | 360 | The box every attachment, image and link card in a message fits within: at most 360 wide and 360 tall |

**Emoji** that the kit draws (reactions, jumbo messages, the picker, menus) have size tokens too: `size-emoji-reaction` … `size-emoji-picker-height`, in §8.8.2. Emoji inside text take their text role's size (§3.1).

**Avatars and presence.** Avatars take their corner from `corner-avatar` at every size (below): 16 · 20 · 24 · 28 · 32 · 38 · 44 · 64 · 96 (`size-avatar-16` … `size-avatar-96`). Two are density tokens: `size-avatar-message` **D** (the message column) and `size-avatar-row` **D** (DMs in the sidebar, avatar stacks).

| Avatar | Presence badge | Ring (in the surface colour) |
|---|---|---|
| 16 | 8 | 2 |
| 20–24 | `size-presence-row` **D** | 2 |
| 28–44 | 12 | 2 |
| 64 | 14 | 3 |
| 96 | 18 | 3 |

**Hit targets.** Every pointer target is at least **24 × 24 px** (WCAG 2.5.8) in both densities and every size class. A drawing smaller than that (a presence badge, a chip's ×, an unread dot) either belongs to a larger target (the whole chip) or gets an invisible hit area of 24 × 24 centred on it. Compact density never goes below 24.

### Radii

The radius grows with the size of the thing. Each part's §4 gives the values.

| Token | Used by |
|---|---|
| `radius-xs` | Badges with square ends (labels, tags), inline code, key caps, tooltips, checkboxes, skeleton blocks |
| `radius-sm` | Inputs, selects, segmented options, icon tiles under 40 px, images in link cards and upload tiles |
| `radius-md` | Cards, files and link previews, message plates (hover, mention, keyboard place), images in messages, icon tiles from 40 px |
| `radius-lg` | Menus, popovers, the floating and selection toolbars |
| `radius-xl` | Dialogs, sheets (inner corners only), the quick switcher |
| `radius-full` | Presence, unread dots, radios, switches and their knobs, progress bars, scrollbar thumbs, the date picker's day cells |

**Component radii.** Each D0 page gives a few components a corner of their own, off its ladder, and every detail a page shows is settled (owner, 2026-12-09). So these components have a radius token each. A part that draws one at a ladder radius sets the same value, so nothing it draws changes; a value of `radius-full` or more draws the component round, or a pill.

| Token | Used by |
|---|---|
| `radius-button` | Buttons with a label, in every style, and the select trigger; joined buttons' outer corners |
| `radius-icon-button` | Icon buttons: headers, panes, toasts, toolbars and the composer's tools |
| `radius-send` | The send button (`radius-full` or more: round) |
| `radius-row` | Nav, menu and line rows |
| `radius-file-tile` | The file tile in an attachment card |
| `radius-composer` | The composer and its read-only strip |
| `radius-toast` | Toasts (`radius-full` or more: a pill) |
| `radius-code` | Code blocks |
| `radius-mention` | Mention chips in text |

**Corners of avatars, tiles and pills.** These are drawn at many sizes, so they take a corner rather than a radius: a fraction of the size (a pill's height), with an optional limit in px. The corner is the smaller of the two: min(fraction × size, at most). A fraction alone keeps one shape at every size; a limit under half the smallest size keeps one corner at every size; 0.5 with no limit is round, the default. Each part's §4 gives both numbers, and the kit works out the px radius GPUI takes once per size.

| Token | Used by |
|---|---|
| `corner-avatar` | Avatars at every size, in stacks too, and the skeleton block that stands for one |
| `corner-tile` | Workspace tiles on the rail, the DM tile and the add tile |
| `corner-pill` | Chips, reactions, pills (the jump pill), the day-divider label |
| `corner-badge` | Count badges |
| `corner-presence` | Presence marks (round where the limit is none; square with this corner where presence-shape is square) |
| `corner-dot` | Typing dots |

Rules:
- **Concentric corners.** When a container holds a child close to its edge (8 px or less), the outer radius is the inner radius plus the gap: a menu (`radius-lg`, 8-px padding) around rows (`radius-row`); the composer (`radius-composer`) around its send button (`radius-send`). A part whose corners are sharp (its `radius-lg` under `radius-row` plus the gap) may keep them instead, and a part may keep the corners its D0 page draws; its §4 says so.
- **Per corner.** GPUI sets each corner on its own; use it rather than drawing tricks: the rail's active pill (right corners rounded, left square), a sheet (inner corners `radius-xl`, the edge it slides from square), the mention bar (right corners rounded), joined buttons in a group (outer corners only).
- **GPUI clips to rectangles, not to rounded corners.** A child that touches a rounded edge gets the matching corners itself: an image in a card, a header band in a dialog, a selected row at the top of a menu.
- **Window corners are the OS's.** Kizuna never draws its own window frame radius.

### Lines

Every line has a token: its colour is the shared token named here, its width is the identity's (each part's §4).

| Token | Colour | Used for |
|---|---|---|
| `line-edge` | `border-edge` | Every edge of a raised surface, and of chips and reactions at rest |
| `line-divider` | `border-subtle` | Dividers, pane edges, splitters at rest, table and header rules |
| `line-text` | the text's colour | Lines on text: a link's underline, a strikethrough, the input method's composition underline; also a key cap's edge, in border-subtle. Thin in every identity |
| `line-strong` | `border-strong` | Hovered cards and chips, the floating toolbar's edge, every raised edge in high contrast, the splitter on hover |
| `line-control` | `border-control` | Inputs, checkboxes, radios, switch tracks, the composer (≥ 3:1 against their surface) |
| `line-focus` | `focus-ring` | The keyboard focus ring, drawn inside the control; the splitter while focused or dragged |
| `line-halo` | `bg-app` | The halo between the focus ring and the control's edge, inside the control |
| `line-selected` | `accent-solid` | The selected tab's bar, the drop line while dragging, the drop zone's dashed edge |
| `line-mention` | `accent-solid` | The mention bar on a message that mentions you |
| `line-tone` | a tone | The left bar of a toast or toned panel; a banner has none (its fill and rule carry its tone) |
| `line-quote` | `border-strong` | The bar beside a block quote |
| `line-rail-pill` | `accent-solid` | The rail's active pill (the unread pill: the same width in unread-dot) |
| `line-badge-ring` | the surface | The ring round a count badge over a tile or avatar |
| `line-stack` | the surface | The ring round each avatar in a stack |
| `line-swatch` | `text-primary` | The ring round the chosen colour swatch |
| `line-caret` | `text-primary` | The text caret |
| `line-avatar` | `border-strong` | The outline around avatars of size-avatar-24 and up and workspace tiles, drawn inside the size, where the identity has one (0: none); never on smaller avatars or in a stack, where line-stack is the ring |
| `line-row-ring` | `accent-border` | The ring inside a selected nav row, where the identity has one (0: none) |
| `line-code` | `border-subtle` | The edge of a code block, where the identity has one (0: none) |
| `line-sent` | `accent-solid` | The edge on the left of every message you sent, in place of the fresh tint: accent-solid as you send it, settling to border-subtle and staying, where the identity has one (0: none) |
| `line-code-lead` | `border-strong` | A code block's leading edge, drawn over its line-code edge, where the identity has one (0: none) |
| `line-rail-edge` | `border-subtle` | The rule between the workspace rail and the sidebar, where the identity has one (0: none) |

- Lines are drawn **inside** an element's bounds in GPUI, so adding or thickening one never moves anything; a state change never changes a line's width (hover changes its colour only).
- Widths are logical pixels: on Retina one logical pixel is two device pixels.
- Dashed lines (GPUI `border_dashed`) are only for "add" places: the add-workspace tile, a drop zone.
- A labelled divider ("Today", "New messages") draws its rules at `line-edge` in `border-subtle`; where the label sits is the `day-divider` variant (§9.0): centred on a `corner-pill` chip (`bg-raised`, `border-edge`), or at the start with no chip.
- Text decorations stay thin whatever an identity's edges are (owner, 2026-12-09): a link's or the composition's underline is `line-text` in the text's colour, as is a strikethrough, and a key cap's edge is `line-text` too. Every part keeps `line-text` a hairline (checked, `geometry.TEXT_LINE_MAX`), so a part with thick edges never thickens text.

### 4.1 Depth: layers and one light source

Depth tells you what sits above what and what you can touch. Each level is a surface, an edge and a shadow; never blur behind a surface, never a glow.

- **One light source, straight above the screen.** Every drop shadow falls downwards: x offset 0, y offset > 0. Nothing is lit from the side or from below.
- **At most two drop layers per level,** plus the identity's rim. Layers are listed in **paint order, bottom first**: GPUI paints a box's shadows in slice order, so the first layer is the one underneath (CSS lists the top layer first, so the reference page reverses them).
- **An edge** (`line-edge` in `border-edge`) on every raised surface, so depth survives low-contrast displays and high contrast.
- **Tone climbs with the level.** Raised sheets are lighter than the page in light themes; in dark themes each level is a step lighter: `bg-rail` < `bg-sidebar` < `bg-app` < `bg-raised` < `bg-overlay`.

**Levels**

| Level | Token | Used by | Surface |
|---|---|---|---|
| 0 page | `shadow-0` | Panes, rows, messages, reactions, chips, inputs (sunken), code blocks (sunken) | `bg-app`, `bg-sidebar`, `bg-rail`, `bg-sunken` |
| 1 sheet | `shadow-1` | Cards, files, link previews and attachments in messages | `bg-raised` |
| 2 lifted | `shadow-2` | The composer, a hovered card, the "N new messages" pill, the floating message toolbar, a selected attachment | `bg-raised` |
| 3 overlay | `shadow-3` | Menus, popovers, tooltips, toasts, the selection toolbar, a sidebar or right panel over the main pane | `bg-overlay` |
| 4 modal | `shadow-4` | Dialogs, sheets and the quick switcher (over `scrim`); an item being dragged | `bg-overlay` |

**GPUI values.** Each layer is one `BoxShadow { color, offset, blur_radius, spread_radius, inset }`. GPUI's `blur_radius` is the Gaussian **sigma**, half of a CSS blur: the HTML reference doubles it. The colour is `shadow-ink` at the layer's opacity, and the shadow follows the element's own corner radii. Each part's §5 gives every level's layers in both base themes, bottom first, and whether it has a rim (an inset line along a raised surface's top edge, in `rim-light`).

**High contrast (light and dark)** has no soft shadows: they are not a reliable cue there. Instead:
- levels 1 and 2: the surface's edge turns `border-strong`;
- levels 3 and 4: the edge turns `border-strong`, plus an outline outside it in the same colour (a `BoxShadow` with blur 0 and a spread the part gives, cheap, and it moves no layout);
- no rim; the scrim is darker (`scrim`).

**Cost.** GPUI draws each layer as a quad covering the shape grown by three times its blur, so cost grows with blur and area. So:
- blur never above 12 (24 in CSS terms);
- at most two drop layers plus the rim per surface;
- **no blurred shadow on anything repeated in a list** (rows, messages, reactions): a list is level 0, and a message's attachments are the only level-1 sheets inside it. The one exception is `shadow-sticker`, at most one zero-blur layer (one crisp quad, no blur pass) under reaction chips and rail tiles where an identity draws them as stickers; none in high contrast;
- the theme builds each level's `Vec<BoxShadow>` once and hands out references; no view builds shadows while drawing.

**Materials and tactile details**

| Element | Treatment |
|---|---|
| **Sidebar and rail** | Opaque (`bg-sidebar`, `bg-rail`). No identity has window vibrancy or blur |
| **Buttons** | Primary and secondary rest at `shadow-button`. **Pressed:** the shadow flattens to `shadow-pressed` and the fill deepens, at once (§7) |
| **Stickers** | Reaction chips and rail tiles rest at `shadow-sticker` (empty in an identity without stickers). **Pressed:** `shadow-pressed`, at once |
| **Keyboard focus** | `ring-focus`: a `line-focus` ring in `focus-ring` over a `line-halo` halo in `bg-app`, drawn **inside** the control as inset shadows, so a neighbour can't cover it, a clip or scroll area can't cut it off, and no control needs spare padding round it. A bordered control's border takes `focus-ring` too. The composer uses the same ring (no glow) |
| **Composer** | `bg-raised`, `border-control`, `radius-composer`, `shadow-composer` at rest and while focused (focus adds the ring): level 2 as the identity draws its composer |
| **Cards and attachments** | Rest at level 1; hovered, level 2 and `border-strong` |
| **Modals** | Level 4 over `scrim` |
| **Dragged items** | Level 4. No scale: GPUI divs have no transform, and resizing a box would reflow it |

Rules: elevation always matches meaning (a menu is never level 1, a card never level 4). No glows, no gradients, no blur behind surfaces; shadows always fall downwards.

## 5. Layout

The window, left to right: the workspace rail, the sidebar, the main pane, and the right panel when open. Heights and widths below are tokens; **D** marks the ones that change with density (§6).

| Region | Token | Default | Range | Notes |
|---|---|---|---|---|
| Workspace rail | `layout-rail` | **D** | fixed | Workspace tiles (`size-rail-tile` **D**), `space-rail-gap` **D** apart, 12 from the top. Active: a `line-rail-pill` pill in `accent-solid` on the rail's left edge, 62 % of the tile tall, right corners rounded. Unread: the same pill 8 px tall in `unread-dot` |
| Title bar | `layout-titlebar` | 40 | fixed | Native traffic lights on macOS; the search field centred |
| Sidebar | `layout-sidebar` | **D** | 220–360, collapsible | Head as tall as the pane header, with the workspace name. Rows inset `space-sidebar-inset` **D**. Section headings in sentence case |
| Pane header | `layout-header` | **D** | fixed | `title` (§3), topic in `small` `text-muted` after a `line-divider` divider, actions on the right; padding `space-4-5` left, `space-3` right (§9.5) |
| Main pane | `layout-main-min` | flexible | min 480 | The message list, the typing line and the composer span the pane in its **reading column**: in `space-message-plate` **D** from the left edge, and on the right by the larger of `space-message-plate` and the scrollbar's track (`size-scrollbar`'s 12), so a plate never runs under the scrollbar. No reading cap, as in v1 (owner decision D1): `layout-reading-max` 860 caps only the threads inbox's cards, the forum's grid and the Gallery's specimens |
| Right panel | `layout-panel` | 360 | 320–520, closable | Threads, members, details, search results |
| Composer | n/a | one text line + its tool row | grows to 40 % of the pane | In the reading column (its sides line up with the plates'), `space-composer-edge` **D** from the pane's bottom; field padding `space-composer-field` **D** |
| Typing line | `layout-typing-line` | 24 | fixed | Between the list and the composer, in the reading column; always reserved, so the list never moves |
| Status bar | `layout-statusbar` | 24 | fixed | Along the window's bottom, under every region: connection, round trip, sync, slow down (§9.5) |

**Messages in the list.** Each message is a row with a rounded plate (`radius-md`) inset `space-message-plate` **D** from the pane's edges, with `space-message-x` **D** padding inside it, so content starts `space-message-plate` + `space-message-x` from the edge. Avatar column `size-avatar-message` **D**, `space-avatar-gap` **D** to the text; `space-message-y` **D** above and below each message (a continuation: below only, as every D0 page draws runs); `space-message-group` **D** more above a run by a new author. Continuations keep the avatar column empty. Day dividers sit `space-day` **D** above and below. The plate shows on hover, on a mention of you (with the mention bar) and at the keyboard's place while the keyboard moves (§11.2: a click into the list lights nothing).

Behaviour (as built in v1; kept for v2):
- **Who gives up width.** The main pane keeps 480 px whenever it can: the right panel narrows first (to 320), then the sidebar (to 220); if the panel still doesn't fit beside them, it overlays the main pane instead. The saved sizes never change by themselves: widen the window and the panes come back.
- **Splitters.** The edge between the sidebar or the right panel and the main pane is a `line-divider` line in `border-subtle` with an 8-px grab area (resize cursor; `border-strong` on hover, `focus-ring` while focused or dragged). It is a focusable separator: ← → move it 8 px, Home and End take the pane to its narrowest and widest, Enter collapses the sidebar and brings it back at its old width; dragging the sidebar below half its minimum (the `splitter_collapse_fraction` layout rule, 0.5) collapses it, and a double click restores the default width. A collapsed sidebar keeps its splitter beside the rail. The grab area and the key step are the `splitter_grab` and `splitter_key_step` layout rules.
- **Show and hide.** ⌘⇧D shows or hides the sidebar (compact windows: over the main pane); ⌘. the right panel (focus goes into it). Esc closes whichever is over the main pane. Panes over the main pane are level 3 (§4.1).
- **Saved.** Sizes, the collapsed sidebar and the open right panel are saved shortly after a change and restored at the next start. A saved width wins over the density's default; changing density never moves a pane the person has sized. They sync across the person's devices: the right panel opened on another device opens here too, and never moves focus (wherever it is: the composer, a dialog, Settings, the sidebar); a change from elsewhere during a drag keeps both, field by field (the drag's own fields win), and nothing heard is saved back.

### Overlay and dialog widths

| Surface | Width | Height | Padding |
|---|---|---|---|
| Tooltip | content, max 280 | content | 4 × 8 |
| Menu | 220–320 (lists 280) | up to 320, then it scrolls; a context menu (at the pointer, or Shift+F10 or the Menu key on a row) up to the window less 8 above and below, so a long one shows whole wherever there is room. Dropdowns and selects keep 320 | 8 |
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
| Settings rows with room (576 px or more inside the row) | Left column, 200 px (`size-label-column`), top-aligned with the field's first line | Flexible, up to 360 (`size-field-max`) | 16 |
| Settings rows with less room | Left column from 160 px (`size-label-column-medium`), growing toward 200 as the row has room | Flexible, at least 200, up to 360 | 16 |
| Settings rows too narrow for both, compact windows, and every dialog | Above the field | Full width (a settings row's field: up to 360, except in compact windows) | 8 (dialogs 6) |

- **A row reads its own width, never the window's.** The settings navigation beside a page, or a narrow window, leaves the page narrower than the window's class suggests, so a setting row lays itself out from the room it has: the name and the control side by side while both fit, the control dropping under the name when they don't. A text field's row always takes the label column; a switch, select or button sits at the row's end.

- A settings page is at most 720 px wide (`layout-content-max`) and centred; form sections are 24 apart, page sections 32.
- A hint or error under a checkbox, radio or switch lines up with its label, not with the control: its indent is `size-check` plus `space-2`.
- Controls in a row share `size-control`, so labels, fields and buttons align on one line.
- The permission matrix (§9.4) gives each role a column at least 96 px (`size-matrix-column`) wide; more roles than fit scroll sideways inside the matrix's panel (§5.1).

### 5.1 Adaptive layout (every window size)

Kizuna adapts its **layout** to the window, never by scaling the UI. Every screen is designed for all three width classes and must stay fully usable at the minimum window size.

| Size class | Window width | Layout |
|---|---|---|
| **Compact** | < 700 px (min 360) | One column. The sidebar collapses to the rail (opens as an overlay); the right panel, pickers and secondary panes open as bottom sheets 85 % of the window's height (§10; owner, 2026-12-21); multi-column grids reflow to one column; dialogs go full width with a 16-px margin; form labels go above their fields |
| **Medium** | 700–899 px | Sidebar beside the main pane; the right panel overlays the main pane instead of pushing it |
| **Wide** | ≥ 900 px | Full layout: rail, sidebar, main pane, pushing right panel; the message list and the composer span the main pane's reading column (§5), as in v1 |
| **Short** (height) | < 560 px | Tighter vertical rhythm whatever the density: headers at `layout-header`'s compact value, the composer at most 30 % of the pane, banners collapse to one line |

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

Two densities: **Comfortable**, the default, and **Compact**, tighter, in every identity. It is one setting for the whole app (Settings → Appearance), applied at once to every window and saved with the other appearance preferences (§0).

**Only space and size change.** Shapes, radii, colours, type families and weights, shadows, line widths, the icon weight, motion, the 24-px minimum target, breakpoints and layout behaviour are the same in both.

**How it is built.** The theme carries the density, and every **D** token resolves through it. Components never take a "compact" flag of their own (v1's `.compact()` and the list item's own `Density` enum go); a component that comes in sizes takes one `Size`, which is separate from density. The Gallery shows every component at both densities.

Every token that changes (each part's §6 gives both values):

| Token | Used for |
|---|---|
| `size-control` | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | Icon buttons in headers and toolbars |
| `size-send` | The composer's send button |
| `size-row-nav` | Sidebar and side-navigation rows |
| `size-row-menu` | Menu, list-box and mention-picker rows |
| `size-row-line` | One-line list rows with an avatar (members, people, search results) |
| `size-chip` | Filter and removable chips |
| `size-reaction` | Reaction chips |
| `size-check` | Checkbox box and radio circle |
| `size-typing-dot` | A typing dot |
| `size-presence-row` | Presence badge on size-avatar-row avatars: sidebar DMs, the account strip |
| `size-icon-control` | Icon buttons, header actions, composer tools |
| `size-icon-send` | The send glyph in the send button |
| `size-emoji-reaction` | Emoji in a reaction chip, in a fixed box of this size |
| `size-emoji-jumbo` | Emoji in a message that is only emoji (jumbo) |
| `size-avatar-message` | Avatar in the message column |
| `size-avatar-row` | DMs in the sidebar, avatar stacks |
| `size-rail-tile` | Workspace tiles on the rail |
| `layout-rail` | Workspace rail |
| `layout-sidebar` | Sidebar default width; collapsible |
| `layout-header` | Pane header height (also the sidebar head) |
| `space-rail-gap` | Between workspace tiles on the rail |
| `space-sidebar-inset` | Sidebar rows inset from the sidebar's edges |
| `space-row-x` | Padding in nav and menu rows |
| `space-row-icon` | Icon to label in rows |
| `space-row-gap` | Between nav rows |
| `space-section` | Above a sidebar section heading |
| `space-message-plate` | Message plate from the pane edge |
| `space-message-x` | Padding inside the message plate |
| `space-message-y` | Above and below each message; a continuation, below only |
| `space-message-group` | More above a new author's run |
| `space-avatar-gap` | Avatar to text |
| `space-day` | Above and below a day divider |
| `space-composer-edge` | Composer from the pane's bottom (its sides: the reading column) |
| `space-composer-field` | Composer field padding: top × sides × bottom |
| `space-typing-dot` | Between the typing dots |
| `space-button-x` | Button side padding |

| Text | Comfortable | Compact |
|---|---|---|
| Message text (§3 role) | `body` | `body-compact` |
| Sidebar row text (§3 role) | `label` | `label` (§3 has no compact row role: only message text changes size) |

- **Grouping window:** consecutive messages by one author within 5 minutes form a run, in both densities.
- **The compact message keeps its avatar column** (`size-avatar-message`, beside the text); it is never inline with the name as in v1.

## 7. Motion

Motion explains **cause and effect** (where something came from, where it went, that your action worked) and is never decoration. Frequent actions are instant. The one moment of play is a small burst when you add a reaction; each identity draws it with its own values (its part's §7).

Everything here is drawn within what GPUI can do cheaply. Boxes (divs) have no transform, so they change only **opacity, colour, size and offset**. Only SVG scales, rotates and moves, and an SVG `with_timed_transformation` costs no re-render. Every `with_animation` and `with_spring` re-renders its view and every view above it, each frame, so animated things are small leaf views under thin parents.

### 7.1 Principles

1. **Instant where it's frequent.** Hover, press, selection, focus, typing, scrolling, channel and workspace switches, resizing and theme, identity or density changes have no animation at all. They change within one frame. The one exception follows a hover, it doesn't animate it: once the hover has changed (at once), an animated emoji under the pointer may play (rule 7, §8.8.3).
2. **Fade first, move little.** Opacity and colour do most of the work. Movement is kept apart from fades and stays short: at most 16 px. The exceptions travel their own size (panes, sheets, the connection banner, gaps closing, the tab underline), plus the reaction burst and an item being dragged (§7.2.4).
3. **Ease in, then settle.** Entrances start quickly and land softly (`ease-enter`). Panels and other things that can be interrupted use springs that barely overshoot. Only the reaction emoji overshoots visibly (`spring-lift`), and only a little.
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

Choose the duration by how far something travels and how big it is. The exit is about two thirds of the entrance, and never slower. Each part's §7 gives the in and exit times.

| Token | Distance | Size of the thing | Used for |
|---|---|---|---|
| `duration-micro` | ≤ 4 px | ≤ 24 px: dots, checks, digits, tooltips | Count cross-fades, a badge appearing, check marks, tooltips, the pending note |
| `duration-small` | ≤ 8 px | ≤ 64 px tall: chips, menu items, a line of text | Menus, reaction chips, the typing line, a failed state, a pane's content fading in, the quick switcher |
| `duration-medium` | ≤ 16 px | up to about 480 px: a message, a popover, a toast, a dialog | Popovers, the emoji picker, dialogs, toasts, the "N new messages" pill |
| `duration-large` | an edge-to-edge travel or a size change over 200 px | panes, sheets, scrims | Scrims; the time `spring-settle` roughly takes (panes and sheets use the spring, not this duration) |
| `duration-page` | none (fade only) | a whole window's content | Signing in to the shell, onboarding steps. Rare by design |
| `duration-reduced` | none (fade only) | anything entering or leaving under reduce motion | The reduced fade (§7.2.5) |

Special durations (each part gives the value):

| Token | Used for |
|---|---|
| `duration-settle` | A tint fading back to the surface (colour only, nothing moves): a sent or arrived message, a jumped-to message, a dropped item |
| `duration-arrive` | A new message fading in, yours or another's (0: it appears in the same frame) |
| `delay-content` | A pane's content starts fading in this long after its surface starts to open (0: with it) |
| `duration-burst` | The reaction burst |
| `duration-loop` | One period of the typing wave |
| `duration-pulse` | One period of the skeleton pulse (there and back) |
| `duration-spin` | One turn of the spinner |

Shared durations and delays, the same in every identity:

| Token | Value | Used for |
|---|---|---|
| `duration-instant` | 0 ms | Hover, press, selection, focus ring, typing, scrolling, channel and workspace switch, resize, theme, identity or density change, presence |
| `delay-tooltip` | 500 ms | Pointer hover before a tooltip shows. Only the pointer waits: keyboard focus shows a tooltip at once, as in v1 |
| `delay-tooltip-swap` | 300 ms | For this long after a tooltip hides, the next one shows at once (moving along a toolbar) |
| `delay-pending` | 500 ms | A sending message waits this long before "Sending…" shows, so fast sends never flash it |
| `delay-toast` | 5000 ms | How long a toast stays before it leaves by itself. Errors stay until dismissed |
| `delay-toast-resume` | 2000 ms | How long a paused toast (hovered, or one of its buttons focused) stays after the pointer or focus leaves it |
| `delay-copied` | 1500 ms | Copy: how long the check stays (§8.6) |
| `icon-quiet` | 10000 ms | Inbox: at most one dip per this period (§8.6) |
| `delay-type-ahead` | 1000 ms | Type-ahead in a list, menu or radio group: a pause longer than this starts a new search (§11.2, *Roving focus*) |
| `delay-search` | 250 ms | Search as you type, in a field that asks the server (members, Discover, channels, people, messages): a pause this long sends the search, and each keystroke starts the wait again. Until the answer comes, the results already shown stay (no skeleton); the field's `search` icon sways only after `delay-pending` (§8.6). Enter sends at once. The search overlay also asks for the typing one search at a time and at most one a second (the server's limit), each for the field as it is by then. Input timing, not motion: reduce motion and the tests' zeroed motion keep it |
| `delay-list-settle` | 67 ms | The message list: once the reader has left it still this long (no wheel, bar, keys or glide), rows loaded mid-scroll get their height estimate, so the overdraw is laid out again in a frame nobody watches scroll (§9.6). Input timing, not motion: reduce motion and the tests' zeroed motion keep it |

#### 7.2.2 Easing curves

The kit implements each curve as `Fn(f32) -> f32` (a cubic-bezier solver) for `with_animation`. SVG timed transformations accept only GPUI's fixed `Easing` enum, so each part names each curve's nearest match beside its control points and character.

| Token | Used for |
|---|---|
| `ease-enter` | Everything entering: fades in, rises, the burst |
| `ease-exit` | Everything leaving |
| `ease-move` | Something on screen changing state in place: chip colour, a failed tint, a count |
| `ease-settle` | Tints settling (`duration-settle`), the typing wave, the skeleton pulse |
| `ease-linear` | The spinner, the reduced fade, determinate progress (`linear` in every identity) |

#### 7.2.3 Springs

Use a spring for anything that can be interrupted or retargeted: panes, sheets, the switch knob, the tab underline, the gap while reordering. A newly mounted spring starts at its target, so an entering element passes `SpringAnimation::from(start)` (the kit's `Presence` does this). Mass is always 1. The epsilon is 0.25 px for sizes and offsets and 0.005 for opacity, so springs stop asking for frames once the change is invisible. Each part gives stiffness, damping, the damping ratio, the overshoot and the settle time: `spring-settle` and `spring-snug` never overshoot visibly; only `spring-lift` does.

| Token | Used for |
|---|---|
| `spring-settle` | Panes and the sidebar opening, sheets, the toast stack closing a gap, the connection banner, scrolling to the latest message |
| `spring-snug` | Small controls and closing: the switch knob, the tab and category underline, the reorder gap, determinate progress, panes closing |
| `spring-lift` | **Delight only:** the reaction emoji you add |

Under reduce motion GPUI snaps every spring to its target; entrances then use the reduced fade.

#### 7.2.4 Movement apart from fades

What moves, how far, and how. Nothing else moves: messages, rows, typing dots, counts, badges and presence only fade or change colour.

| What | Moves | How far | How (GPUI) |
|---|---|---|---|
| Menus, popovers, the emoji picker | Away from their anchor, toward where they open | 4 px | Offset (`top` or `left`) on the overlay |
| Quick switcher | Up | 4 px | Offset |
| Dialog | Up | 8 px | Offset |
| Toast | Up from the window's bottom edge | `move-toast` (the part's §7) | Offset |
| "N new messages" pill | Toward its resting place, from the edge it is attached to | `move-pill` (the part's §7) | Offset |
| Pane over the main pane, sheet, compact sidebar | In from its window edge (compact sheets: from the bottom) | Its full width (or height) | Offset, `spring-settle` |
| Pane beside the main pane, the sidebar | Its surface widens inside its slot; its content stays at full width, clipped | Its width | Size, `spring-settle` |
| Connection banner | Grows down from under the title bar, pushing content | Its height (at most 40 px) | Size |
| Toast stack, when one leaves | The others close the gap | One toast's height | Offset, `spring-settle` |
| Reaction emoji you add | Grows in place from the burst's start scale in a fixed box, so nothing around it moves | At most the burst's growth (the part's §7) | Drawn size of the emoji, `spring-lift` |
| Reaction burst | A ring of dots expands | The burst's ring radii (the part's §7) | SVG scale |
| Switch knob | Across its track | The track's travel | Offset, `spring-snug` |
| Tab or category underline | To the new tab | The distance between tabs; its width changes to fit | Offset and width, `spring-snug` |
| Reorder gap | Rows after the gap shift to make room | One row's height | Size of a placeholder, `spring-snug` |
| Check mark | Grows in | From `icon-grow-from` to full size | SVG scale |
| Drag preview | Follows the pointer | Wherever it goes | No animation (GPUI's drag preview) |
| Icons | See §8 (task D5) | | SVG transforms only |

Two distances are each part's, because the D0 pages draw them differently (its §7 gives the values, each at most 16 px, checked):

| Token | Used for |
|---|---|
| `move-toast` | Toast: the rise from the window's bottom edge |
| `move-pill` | The "N new messages" pill: the travel toward its resting place |

#### 7.2.5 Reduce motion

GPUI already honours the OS setting: under it, `with_animation` draws its end state (or a loop's start state), springs snap to their targets, SVG timed transformations draw their `from` pose, and GIFs stop. The kit adds one thing: entrances that would otherwise pop in get the **reduced fade**, opacity only, `duration-reduced` (the part's §7), `ease-linear`.

GPUI skips `with_animation` entirely under reduce motion, so the kit drives the reduced fade itself. How the kit drives motion (task K4):

- **Caller-owned samplers** (`Transition`, `Spring`, `Presence`, `Tint` and the icon moments' player) for anything that is interrupted, retargeted or kept by a virtualised row (§7.1 rules 6 and 9). The view samples one while it renders; it asks for the next frame (`request_animation_frame`, or a timer at its frame cap) only while the value moves, and every run ends. They follow reduce motion themselves: the reduced fade, or the end at once.
- **Element-keyed `with_animation`** for leaves that play once and own nothing worth keeping (the typing dots' synced wave in its leaf view).
- **SVG timed transformations** for loops (spinner, skeleton, search sway): no re-render at all.
- **The emoji clock** (§8.8.3), a timer at `emoji-fps` that steps sprite frames.

No other frame loop is allowed: a view never asks for frames by hand.

| Under reduce motion | Becomes |
|---|---|
| Movement or size change of something entering (overlays, panes, sheets, toasts, the pill, messages) | The reduced fade, at the end position and size |
| Movement or size change of something leaving | The reduced fade out, where it is, then removed |
| Movement of something that stays (knob, underline, reorder gap, toast stack, scrolling) | Instant |
| Colour changes and cross-fades (chip colour, counts, failed tint) | Instant |
| A tint that carries meaning (a jumped-to message) | Shown at full strength for 1 s, then removed at once (a timer, not an animation) |
| A tint that only decorates (a sent or arrived message settling) | Not shown |
| `spring-lift` and the burst | None |
| An icon moment that moves the icon (§8.6 `send`, `inbox`, `bell`) | A tint: the icon turns `accent-text` over `duration-tint`, holds for `duration-tint-hold`, then turns back over `duration-tint`; it never moves (every D0 page draws this) |
| Animated emoji (§8.8.3) | Never start: each shows its still, the rest frame chosen at build time, never a frame from the middle. A play running when reduce motion turns on jumps to its rest frame at once. The **Animate emoji** switch (§8.8.3) does the same for emoji only; the pop and burst follow reduce motion alone |
| Loops (typing dots, skeleton, spinner) | Static: dots at 70 % opacity, skeleton at full opacity, the spinner's icon still with its text label |

### 7.3 Choreography catalogue

**Cost classes** (the "Cost" column), cheapest first:

| Class | What runs each frame | Allowed for |
|---|---|---|
| **None** | Nothing: the change happens in one render (GPUI may already redraw for a click, focus change or resize) | Anything |
| **GPU** | No render or layout: GPUI moves an SVG sprite in the scene it already has and presents it | Loops and icon motion |
| **Leaf** | A small view (an overlay, the pill, a toast, a burst) plus its thin parents; cached siblings are reused | One-shots; loops only with `with_max_fps(30)` |
| **Row** | The message list's frame, with every other visible row reused from its cache (rows that animate must be cached views, task K7). The views between the window and the list (the main column, the main pane, the channel screen, the list) are thin and uncached, so they only arrange again and the header, the typing line, the composer and the other rows are reused: GPUI draws every cached view inside a cached view that draws again. A thread in the right panel is the same at rest: the panel, the thread and its replies' screen thin, the reply composer and the other replies reused. The price: anything that draws the shell (a pane's frame, a keystroke in a composer) also draws those thin views and lays out the visible rows, reusing each row's drawing | One-shots up to `duration-settle` |
| **Region** | One cached region: the sidebar's list, the message list, the rail | One-shots up to `duration-page`, never loops, never on frequent actions, one at a time |
| **Pane** | A pane opening or closing: the pane's view and the shell's, and with them the main column's thin views (the main column, the main pane, the channel screen, the list) and a layout of the visible rows, each row's drawing reused; the pane's content, pinned and cached while it moves, is drawn once and reused | Rows 1–5 only; one per pane (two at once), so a region animating never makes a pane snap |
| **Window** | A full redraw every frame | Never |

The **GPUI method** column names the kind of drive: `with_animation` (timed, eased), `with_spring` (retargetable), `SVG timed` (`with_timed_transformation`) or "none". The kit runs timed and spring motion that can be interrupted or kept by a row on its caller-owned samplers, which drive the same way (§7.2.5). "Presence" means the kit keeps the leaving element mounted until its exit ends, because GPUI has no exit API.

| # | Moment | Element | What changes | Token | GPUI method | Cost | Reduce motion |
|---|---|---|---|---|---|---|---|
| **Panes, overlays and windows** | | | | | | | |
| 1 | Pane opens beside the main pane (thread, members, details) | Pane surface, its edge and content | The main pane narrows at once (one re-wrap). The surface widens from 0 to its width inside its slot, anchored to the outer edge, its inner edge (`line-divider`, `border-subtle`) moving with it; the splitter draws that line once the pane is at rest, in the same place. Its content, laid out at full width and pinned in the slot (drawn once, not each frame), is uncovered as the surface widens and fades in after `delay-content` | Surface `spring-settle`; content `duration-small`, `ease-enter` | `with_spring` (width), `with_animation` (opacity of a cover over the content) | Pane (the pane only; the main pane lays out once) | Reduced fade at full width |
| 2 | Pane closes beside the main pane | Pane surface, its edge and content | What it shows stays (it isn't swapped for anything else) while the content fades out and the surface narrows to 0, together, its edge moving with it, so no empty column waits; the splitter's slot stays until the pane has gone, then the main pane widens at once (one re-wrap) | Content `duration-small` exit; surface `spring-snug` | `with_spring`, Presence | Pane | Reduced fade out at full width, then removed |
| 3 | Pane opens over the main pane (narrow window), or the sidebar in a compact window | Pane, scrim | Slides in its full width from its window edge; the scrim fades in. Closing runs backwards | Pane `spring-settle`; scrim `duration-large`, `ease-enter` | `with_spring` (offset), `with_animation` (scrim opacity), Presence | Pane + Leaf (scrim) | Pane and scrim take the reduced fade together |
| 4 | Sidebar collapses or shows | Sidebar | Like row 1 and 2, from the left: the surface widens from the rail's edge over its pinned content, its edge moving with it. Dragging a splitter follows the pointer with no animation | `spring-settle` / `spring-snug` | `with_spring` | Pane | Instant, then the reduced fade on the sidebar's content |
| 5 | Sheet opens or closes (in a compact window the right panel is one, §5.1) | Sheet, scrim | Slides in its full width from the window's edge (compact: its own height, 85 % of the window, from the bottom); the scrim fades. Exit fades out with its scrim | In `spring-settle`; exit `duration-large` exit, `ease-exit` | `with_spring`, `with_animation`, Presence | Region (sheet; the right panel's: Pane) + Leaf (scrim) | Reduced fade |
| 6 | Dialog opens | Dialog, scrim | Scrim fades in; the dialog fades in and rises 8 px | Dialog `duration-medium`, `ease-enter`; scrim `duration-large` | `with_animation` (opacity, `top`) | Leaf (overlay layer) | Reduced fade |
| 7 | Dialog closes | Dialog, scrim | Both fade out where they are | `duration-medium` exit, `ease-exit` | `with_animation`, Presence | Leaf | Reduced fade out |
| 8 | Quick switcher opens; closes | Switcher | Fades in and rises 4 px. Choosing a result closes it at once (the destination is the feedback); Esc fades it out | In `duration-small`, `ease-enter`; Esc `duration-micro` exit | `with_animation`, Presence | Leaf | Reduced fade in; closing instant |
| 9 | Popover opens; closes (profile card, link preview, the emoji picker) | Popover | Fades in and moves 4 px away from its anchor; exits fade where they are | In `duration-medium`, `ease-enter`; out `duration-medium` exit, `ease-exit` | `with_animation`, Presence | Leaf | Reduced fade |
| 10 | Menu opens; closes (context menu, dropdown, select) | Menu | Fades in and moves 4 px from its anchor side; a submenu fades only. Choosing an item closes it at once; Esc or clicking away fades it out | In `duration-small`, `ease-enter`; out `duration-small` exit | `with_animation`, Presence | Leaf | Reduced fade in; closing instant |
| 11 | Tooltip shows; hides | Tooltip | Pointer hover: after `delay-tooltip`. Keyboard focus: at once, with no delay (as in v1). Either way it fades in with no movement. Moving to a neighbour within `delay-tooltip-swap` swaps it at once | `duration-micro` in and exit | `with_animation`, Presence | Leaf | Instant |
| 12 | Toast arrives | Toast | Rises `move-toast` from the bottom edge and fades in | `duration-medium`, `ease-enter` | `with_animation` (opacity, `bottom`) | Leaf (toast layer) | Reduced fade |
| 13 | Toast leaves (timed out or dismissed) | Toast, the stack | Fades out where it is; the toasts behind it close the gap | `duration-medium` exit, `ease-exit`; gap `spring-settle` | `with_animation`, Presence; `with_spring` (offsets) | Leaf | Reduced fade out; gap closes at once |
| 14 | Connection banner appears; goes | Banner, content below | Grows down from under the title bar, pushing content (never overlapping it); its text fades in after. Going: text fades, then it shrinks | `spring-settle`; text `duration-small` | `with_spring` (height), `with_animation` | Region (the list's viewport gets shorter; text doesn't re-wrap) | At full height with the reduced fade; going is instant |
| 15 | Files dragged over the window | Drop zone overlay | Fades in; its border is at full strength at once. Fades out on leave or drop | `duration-small` in and exit | `with_animation`, Presence | Leaf | Instant |
| 16 | Window resize | Everything | Nothing animates. Layout follows at once; a size-class change (a pane moving from beside the main pane to over it) happens at once and the pane stays open; a running pane animation jumps to its end | `duration-instant` | none | None beyond GPUI's own full redraw on resize | Same |
| 17 | Theme, identity or density change (light, dark, high contrast, from the OS or settings; another identity; the other density) | Whole window | Swaps at once in one full redraw. A cross-fade would need the window drawn twice per frame, which GPUI can't do cheaply | `duration-instant` | none | None (one full redraw) | Same |
| **Navigation** | | | | | | | |
| 18 | Switch channel (click, keyboard, quick switcher) | Message pane, header, composer, sidebar selection | Everything swaps at once; the selection highlight moves at once. No fade, no slide: this is the most frequent action | `duration-instant` | none | None | Same |
| 19 | Switch workspace | Rail selection, sidebar, main area | Swaps at once, like row 18 | `duration-instant` | none | None | Same |
| 20 | Content replaces a skeleton (a channel or list loading for the first time) | The list's container | Fades in once. Switching back to a loaded channel shows it at once (row 18) | `duration-small`, `ease-enter` | `with_animation` (opacity) | Region, once per load | Instant |
| 21 | Sign-in to the shell; onboarding steps | The window's content | The old screen goes, the new one fades in (never two screens mounted at once) | `duration-page`, `ease-enter` | `with_animation` | Region, rare | Reduced fade |
| 22 | Jump to a message (a reply, a search result, a pin, the first unread far away) | Target row | The list jumps there, the message in the middle of the window (as near it as the list's ends allow); a reply shows inside its thread in the right panel, and the thread's root in its channel when the root is known here (one never loaded shows only once the server can look up one thread, gap G86); the row shows the `bg-highlight` tint, which settles back to its surface | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row | Tint for 1 s, then removed at once |
| 23 | Scroll to the latest (the pill, End) | Message list | Within two screens: the scroll offset glides to the bottom. Farther: it jumps | `spring-settle` | `with_spring` on the scroll offset | Region | Jumps |
| **Messages** | | | | | | | |
| 24 | You send: the draft clears | Composer | The text clears at once. The send icon's nudge belongs to §8 (D5) | `duration-instant` | none | None | Same |
| 25 | You send: the message appears (pending) | Your new row | Room is made at once (the list follows its tail); the row fades in with the fresh tint (`accent-subtle`, §2) and keeps it while pending; where the part has a `line-sent` edge, the row carries that edge in `accent-solid` on its left instead of the tint. Queued while offline: the same, with the queued note | `duration-arrive`, `ease-enter` | `with_animation` (opacity) | Row | Reduced fade; no tint |
| 26 | Still pending after `delay-pending` | "Sending…" note | Fades in under the message | `duration-micro` | `with_animation` | Row | Instant |
| 27 | Confirmed (the server's ack) | Your row | The note goes at once; the tint settles back to the surface, starting when the fade-in has ended (a `line-sent` edge settles to `border-subtle` and stays on every message you sent) | `duration-settle`, `ease-settle` | `with_animation` (background colour) | Row | Instant (no tint was shown) |
| 28 | Sending failed | Your row | The tint turns to the danger tint (`danger-bg`, §2); the danger icon and "Couldn't send. Try again." appear. No shake and no movement | `duration-small`, `ease-move` | `with_animation` (colour, opacity) | Row | Instant |
| 29 | Try again | Your row | Back to row 25's pending state: the danger tint changes to the fresh tint | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 30 | A message arrives while you are at the bottom | New row | Like rows 25 and 27: room made at once, fades in with the fresh tint, the tint settles. If another arrived within the last second, the new one fades in with no tint, so a busy channel stays calm | `duration-arrive` + `duration-settle` | `with_animation` | Row | Reduced fade; no tint |
| 31 | A message arrives while you are scrolled up | Message list | Nothing moves: the list keeps its anchor. Row 32 counts it | `duration-instant` | none | None | Same |
| 32 | "N new messages" pill appears | Pill | Fades in and moves `move-pill` toward its resting place | `duration-medium`, `ease-enter` | `with_animation` (opacity, offset), Presence | Leaf (the pill is its own view over the list) | Reduced fade |
| 33 | The pill's count changes | Number | The old number fades out as the new one fades in, in the same place | `duration-micro`, `ease-move` | `with_animation` | Leaf | Instant |
| 34 | The pill goes (read, or scrolled to the bottom) | Pill | Fades out where it is | `duration-medium` exit, `ease-exit` | Presence | Leaf | Reduced fade out |
| 35 | A message is deleted | Row | Fades out, then the gap closes at once | `duration-small` exit, `ease-exit` | `with_animation`, Presence (owned by the list, K7) | Row | Removed at once |
| 36 | A message is edited | Row | The text and "(edited)" change at once | `duration-instant` | none | Row, once | Same |
| 37 | Someone starts or stops typing | Typing line (its space is reserved, so the list never moves) | Fades in; fades out when they stop, or just before their message fades in | `duration-small` in and exit | `with_animation`, Presence | Leaf | Instant |
| 38 | Typing dots | Three dots | An opacity wave, 35 % → 100 % → 35 %, each dot 180 ms behind the one before; the phase is shared app-wide. Where the `typing-dots` variant is `step` (§9.0): one dot lit at a time (100 %, the others 30 %), three steps a period, no easing | `duration-loop`, `ease-settle` | `with_animation` with `repeat_synced` and `with_max_fps(30)` in a leaf view. Moves to an SVG timed transformation (GPU) when GPUI gains a phase offset (§7.5) | Leaf, 30 renders a second while visible | Static at 70 % |
| **Feedback** | | | | | | | |
| 39 | Hover (rows, buttons, chips, cards, attachments) | Background, border, text colour | Changes at once; no lift, no movement | `duration-instant` | none (GPUI hover style) | None (GPUI re-renders the region once on enter and leave) | Same |
| 40 | Press | Fill and shadow | The fill deepens and the shadow flattens at once; back at once on release. No movement | `duration-instant` | none | None (a mouse-down already redraws the window) | Same |
| 41 | Focus ring | Ring | Appears and moves at once; never animates | `duration-instant` | none | None (a focus change already redraws the window) | Same |
| 42 | Switch toggled | Knob, track | The knob slides across; the track's colour changes. Only when the value changes, never on first appearance | Knob `spring-snug`; colour `duration-small`, `ease-move` | `with_spring` (offset), `with_animation` (colour) | Region (a settings page; not a hot path) | Instant |
| 43 | Checkbox or radio toggled | Check mark or dot (SVG) | Grows from `icon-grow-from` and fades in; unchecking fades it out. Only on a value change | `duration-micro`, `ease-enter` | `with_animation` driving the SVG's `with_transformation` | Leaf | Instant |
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
| 52 | You add a reaction: the emoji | Emoji in a fixed box | Grows from the burst's start scale with one small overshoot; nothing around it moves. Emoji are images or colour glyphs, which take no transform, so its drawn size changes | `spring-lift` | `with_spring` with `.from(start)` | Row | Instant, no growth |
| 53 | You add a reaction: the count | Number | Cross-fades | `duration-small`, `ease-move` | `with_animation` | Row | Instant |
| 54 | You add a reaction: **the burst** | The burst's dots in `accent-solid`, evenly on a ring, as one monochrome SVG centred on the emoji, drawn above the chip and outside its bounds, with no hit area | The ring grows and fades out as the part's §7 gives (its ring radii, scales and alpha). Plays once, only for your own add, never for others' reactions or on replay | `duration-burst`, `ease-enter` | `with_animation` in a leaf `Burst` view, setting the SVG's `with_transformation` (scale, alpha) each frame, `with_max_fps(60)`. GPU only once GPUI has one-shot timed transformations (§7.5) | Leaf, `duration-burst` at up to 60 fps | None |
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
| Pane | ≤ 3 ms | Two (the sidebar and the right panel); a third starts at its end state |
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
| Timed transformations take only the fixed `Easing` enum | The identity's curves are approximated on SVG (§7.2.2) | Nearest enum member | A custom easing function |
| Reduce motion skips `with_animation` entirely | No built-in way to keep a short fade under reduce motion | The kit's reduced fade (§7.2.5), run by its caller-owned samplers, which ask for frames only while the fade runs | A per-animation reduce-motion policy, such as "fade allowed" |
| No exit animations | Leaving elements vanish | The kit's `Presence` keeps them mounted until the exit ends | n/a (kit-owned by design) |
| No transform on boxes | Boxes can't scale or rotate (no dialog zoom, no chip pop) | Opacity, colour, size and offset only; the emoji's drawn size in a fixed box | n/a (designed around it) |
| No snapshot of a window or layer to cross-fade | Theme and screen changes can't cross-fade cheaply | Instant (rows 17–19) or fade-in only (row 21) | n/a (instant is the choice) |
| Timed SVGs are clipped by the bounds of their starting pose | A highlight can't travel across a skeleton | The synced pulse (row 62); no sweep is designed | n/a |

## 8. Iconography

Every identity draws its icons from one library, **Phosphor**, in the weight its part chooses (§8 of each part). Icons are one-colour SVGs, so they take any colour token, and they are the only things in the app that scale, rotate or move by transform (§7). A few of them move at a moment that matters (§8.6); the rest never move.

### 8.1 The set

| | |
|---|---|
| **Library** | `@phosphor-icons/core` **2.1.1**, MIT licence, © 2023 Phosphor Icons (github.com/phosphor-icons/core). Pinned: a newer release is taken only in its own commit, after its changed glyphs are checked in the Gallery |
| **Weights** | Thin, light, regular, bold, fill and duotone. An identity picks **one** outline weight for every icon (its part's §8); `fill` is only the active set, never an identity's weight |
| **Style** | The identity's weight everywhere. **Fill** only for the "on" state of a toggle the user sets on a thing: `pin` (pinned) and `bookmark` (saved), the **active set**. Status, navigation and actions are never filled |
| **Drawing** | Phosphor's grid: a 256 × 256 viewBox, every line a filled outline (no strokes), `fill="currentColor"`. Files keep upstream bytes; nothing is rewritten |
| **Not in the set** | Things the kit draws itself, never icons: presence marks (§2), the unread dot, badges, the checkbox box and radio dot, the switch, typing dots, skeleton bars, the reaction burst ring (§7.3 row 54) and the Kizuna mark on the launch screen. Emoji are §7.3 rows 51–61 and §8.8, not icons |
| **The Kizuna mark** | Tied K (the owner's choice, 2026-12-11): a cord wrapped once around a post makes the K. The kit's `Mark` draws `client/ui-kit/assets/mark/kizuna-mark.svg`, written by `docs/design/identity/mark.py` (never by hand): a 64 × 64 viewBox in one colour (`currentColor`), the gap where the cord crosses over cut by a mask, so the surface under it shows through on any background. It is drawn at `size-mark` (§4) in `accent-solid` on the launch screen (§9.5), and is hidden from assistive tech: the window is already named Kizuna |

**History.** The one-identity draft of v2.0 drew Tabler Icons 3.56.0 at three stroke bands (replacing v1's Lucide); D11 moved every identity to one library, Phosphor, so an identity changes only the weight.

**Mixing libraries is not allowed.** If a screen needs a glyph that Phosphor lacks, ask first; the answer is either a different Phosphor glyph or a new one drawn by us on Phosphor's grid in every weight, added to §8.4 with a note (`add-reaction` is one, approved by the owner on 2026-12-09: `docs/design/identity/draw_icons.py` draws it from Phosphor's own parts).

### 8.2 Sizes and weight

GPUI draws an SVG as an alpha mask, rasterised once per path and size at twice its device size (`SMOOTH_SVG_SCALE_FACTOR` times the scale factor, on every display) and sampled down, and caches the result in the sprite atlas. A weight's line is a fixed number of units on the 256 grid, so it scales with the icon: **on-screen line = units × size ÷ 256**.

| Weight | Line units (256 grid) | At 16 px |
|---|---|---|
| thin | 8 | 0.50 px |
| light | 12 | 0.75 px |
| regular | 16 | 1.00 px |
| bold | 24 | 1.50 px |
| duotone | 16, plus a second tone | 1.00 px |
| fill | none (solid) | n/a |

| Size token | px | Use (§4) |
|---|---|---|
| `size-icon-xs` | 12 | Section chevrons, the × in a chip |
| `size-icon-sm` | 14 | Inline with `small` text: reply quote, sent check, toned text |
| `size-icon-md` | 16 | Rows, menus, buttons with a label, inputs |
| `size-icon-control` | **D** | Icon buttons, header actions, composer tools |
| `size-icon-send` | **D** | The send glyph in the send button |
| `size-icon-lg` | 20 | Rail tiles, file tiles, toolbar emphasis |
| `size-icon-xl` | 24 | A spinner on its own |
| `size-icon-empty` | 32 | Empty and error states |

- **One weight at every size.** The line grows with the size, so large icons are bolder; each part's §8 lists its line at every size.
- **Duotone** draws a second layer (Phosphor's tone path, at 20 % opacity of the icon's colour) under the outline. The mask carries it as alpha, so the tone takes the icon's colour token like the line does. The 20 % is exact on macOS (Metal); on Linux and Windows (wgpu) the mask's contrast step lifts it to about 33 % with dark icon colours (to verify in K10).
- **Marks** (`check`, `x`, `plus`, `minus`, `dots`) use the identity's **mark weight** wherever they appear (in a control, the sent check, the copied check, the rail's add tile): regular when the weight is duotone, because their duotone tone is a box or bar behind the glyph; otherwise the weight itself.
- The active set (`pin`, `bookmark` when on) is always fill, whatever the weight.
- Density changes only `size-icon-control`; the weight stays the same.

### 8.3 Colour and optical alignment

**Colour is always a token.** An icon is a one-colour alpha mask painted in its element's text colour, so it has exactly one colour (a duotone's tone is the same colour, lighter). A view never gives an icon a raw colour.

| Where | Token |
|---|---|
| Beside text (rows, menus, buttons with a label) | The same token as its text: `text-secondary` in a sidebar row, `text-primary` when the row is selected or unread, `text-muted` beside muted text |
| Icon buttons at rest (header, composer, hover toolbar) | `text-secondary`, as every D0 page draws them; `text-primary` on hover (instant, §7.3 row 39) |
| A toggle that is on (pinned, saved, the open pane's button) | `accent-text`, in the fill weight where §8.1 allows it |
| On `accent-solid` (the send button, a selected rail tile) | `text-on-accent` |
| On `danger-solid` | `text-on-danger` |
| Status (banners, toasts, toned text, field errors) | `success-text`, `warning-text`, `danger-text`, `info-text` (never `-solid`, §2) |
| Empty and error states | `text-muted` |
| Disabled | `text-disabled`, with a tooltip saying why |

The accent never colours an icon for decoration, and a status colour never colours an icon that isn't about status (§2.3).

**Optical alignment.**
- **The icon box is the size token, and Phosphor's drawing fills about 81 % of it** (measured over the glyphs we use), so a `size-icon-md` icon sits well with `body` text and a `size-icon-control` one with a `title` header.
- **Centre on the line box, not the baseline.** Beside one line of text, the icon is centred on that line's height (a `size-icon-md` icon in a `label` line has whole pixels above and below). Beside two lines (a two-line row), it centres on the first line.
- **Whole pixels.** Icon sizes and control heights are even (§4), so icons centre on whole pixels and GPUI's bounds snapping never shifts them by half a pixel.
- **Icon buttons centre their icon:** `size-icon-control` in `size-icon-button`, with whole pixels each side in both densities (every part's §6 values are even).
- **Gaps** come from §4: `space-row-icon` **D** from icon to label in rows, `space-1` to a small label, `space-1-5` inside chips.
- **Swapped glyphs share one box** (bell and bell-off, copy and check, `pin` off and on, refresh and the spinner), so a swap never moves anything around it.
- **No per-icon nudges** by default. If the Gallery shows a glyph off-centre in its button, it gets a static `with_transformation(translate)` of at most 1 px, recorded in its row of §8.4. None is needed at the time of writing.
- **Direction.** v2 is left to right only. If right-to-left is ever added, `reply`, `send`, `chevron-left`, `chevron-right`, `logout` and `external-link` mirror; nothing else does.

**Accessibility.** Icons are decoration: the control they sit in carries the accessible name, and an icon is never the only carrier of meaning (§1.9). Every icon-only button has a tooltip with its name and shortcut. An icon's motion is never announced; when a moment carries meaning (copied, searching), its words go to the live region.

### 8.4 The icon list

One row per icon. **Our name** is the kit's name (kebab-case here, `Icon::PascalCase` in Rust, so `add-reaction` is `Icon::AddReaction`). **Phosphor** is the 2.1.1 glyph and **Fit** how close it is (exact, close or ours, with a note). **Replaces** records what each replaced: D10's glyph, then v1's ("new" means that set had none, as for the editor's command icons added in K8b; §8.1's history note names both libraries); all 55 of v1's are covered. The list is `docs/design/icons.py` (`MAPPING`), checked against this table.

**100 icons in all:** 99 bundled glyphs plus `star`, which stays listed but unbundled. Each ships in every filled identity's weight and mark weight, and `pin` and `bookmark` in fill as well (the active set, §8.5). `add-reaction` is ours. A row marked ◆ has a micro-animation (§8.6).



**Shell and navigation**

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `hash` | `hash` | exact | `hash` / `hash` | Channels in the sidebar, header, quick switcher, search results, inbox, create-channel modal, confirmations; admin channel pickers (moderation, retention) |
| `lock` | `lock-simple` | close: no keyhole | `lock` / `lock` | Private channels; the permission-denied state; legal holds; security; Settings' Privacy; channel access; a private forum: `lock` at `size-icon-xs` in `text-muted` after the channel's name (§9.5) |
| `dm` | `chat-circle` | exact | `message-circle` / `message-square` | The DM tile on the rail, the DM list, the new-DM picker; forum posts; "posted" in agent activity; integration posts |
| `threads` | `chats-circle` | exact | `messages` / `messages-square` | The Threads shortcut, a thread summary ("12 replies"), the thread panel, the threads inbox, the quick switcher; "created a thread" in agent activity |
| `forum` | `chat-centered-text` | close: a square bubble with two lines and a centred tail | `message-2` / new | Forum channels: their sidebar row, the channel header, the quick switcher, search results, the create-channel modal's Forum kind. `chat-centered-text` (a square bubble with lines of text: a post) stays apart from `chats-circle` (`threads`, two round bubbles), which sits beside forum rows in the sidebar, and `chat-circle` (`dm`, one round bubble) |
| `inbox` ◆ | `tray` | exact | `inbox` / `inbox` | The Inbox shortcut in the sidebar; inbox, audit log and agent empty states |
| `bookmark` ◆ | `bookmark-simple` | exact | `bookmark`, `bookmark` (filled) / `bookmark` | The Saved shortcut; saving a message (fill when saved) |
| `compass` | `compass` | exact | `compass` / new | Discover communities: the rail tile and first run |
| `users` | `users` | exact | `users` / `users` | The header's members button, the member list, group DMs, join by invite; admin members, roles, invites and agents |
| `user` | `user` | exact | `user` / `user` | Your menu and profile; "signed in" in security activity; an agent acting as a person (connect, consent); the emoji picker's People tab |
| `at` | `at` | exact | `at` / `at-sign` | The inbox's Mentions filter; the composer's mention button; the username field |
| `search` ◆ | `magnifying-glass` | exact | `search` / `search` | The sidebar's search trigger, the search overlay, the quick switcher, filters in the member list, DM list and admin members |
| `settings` | `gear` | exact | `settings` / `settings` | User settings (⌘,), workspace settings, the admin overview |
| `sidebar` | `sidebar-simple` | exact | `layout-sidebar` / new | Show or hide the sidebar (⌘⇧D), and the sidebar button in a compact window (§5.1) |
| `server` | `hard-drives` | close: two stacked drives (Phosphor has no server) | `server` / `monitor` (servers) | Server picker rows and its empty state |
| `chevron` ◆ | `caret-down` | close: a caret; in duotone a closed triangle | `chevron-down` / `chevron-down`, `chevron-right` (as a disclosure) | Collapsible categories in the sidebar (turned −90° when collapsed), the workspace header menu, select and dropdown triggers, the launch screen's details, expandable audit and agent-activity rows |
| `chevron-up` | `caret-up` | close: a caret; in duotone a closed triangle | `chevron-up` / `chevron-up` | The launch screen's "fewer details" |
| `chevron-left` | `caret-left` | close: a caret; in duotone a closed triangle | `chevron-left` / `chevron-left` | Back (settings pages, full profile), with Esc as its shortcut |
| `chevron-right` | `caret-right` | close: a caret; in duotone a closed triangle | `chevron-right` / `chevron-right` | Rows that open a page (settings and workspace-settings navigation). A collapsed disclosure uses `chevron` turned, not this |
| `arrow-down` | `arrow-down` | exact; in duotone a closed arrowhead | `arrow-down` / `arrow-down` | The "N new messages" pill and jump to present |
| `arrow-up` | `arrow-up` | exact; in duotone a closed arrowhead | `arrow-up` / `arrow-up` (unused in v1) | The pill when the first unread is above: jump to first unread |

**Messages and the composer**

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `send` ◆ | `paper-plane-tilt` | exact: points up and right | `send` / `send-horizontal` | The composer's send button (the plane points up and right) |
| `paperclip` | `paperclip` | exact | `paperclip` / `paperclip` | Attach a file; the search filter "has a file" |
| `smile` | `smiley` | exact | `mood-smile` / `smile` | The composer's emoji button, the custom status editor, the emoji picker's Smileys tab |
| `add-reaction` | `smiley-plus` | ours, approved by the owner (2026-12-09): Phosphor has no smiley-plus; drawn on its grid (draw_icons.py) | `mood-plus` / `smile-plus` | Add a reaction in the hover toolbar and at the end of the reactions bar; the inbox's Reactions filter; "reacted" in agent activity |
| `reply` | `arrow-bend-up-left` | exact; in duotone a closed, tinted arrowhead | `arrow-back-up` / `reply` | Reply in the hover toolbar, the reply quote, the composer's reply mode, the inbox's Replies filter |
| `pencil` | `pencil-simple` | exact | `pencil` / `pencil` | Edit a message, the composer's edit mode, edit profile and status; rename events in system messages |
| `trash` | `trash` | exact | `trash` / `trash-2` | Delete a message, the deleted tombstone, remove an integration, delete my account, delete a channel or role |
| `dots` | `dots-three` | exact | `dots` / `ellipsis` | "More" in the hover toolbar and every overflow menu (§5.1: overflow actions). A mark: in duotone its tone is a bar behind the dots, so it draws in the mark weight (§8.2) |
| `pin` ◆ | `push-pin` | exact | `pin`, `pin` (filled) / `pin` | The header's pins button, pin or unpin a message, the pinned marker on a message (fill), the pins panel, pinned forum posts; pin events in system messages |
| `copy` ◆ | `copy` | exact | `copy` / `copy` | Copy an invite link or code, the sign-in code, a message's text, a code block |
| `link` | `link` | exact | `link` / new | Copy a link to a message; the invite link; a link card's source |
| `file` | `file-text` | exact | `file-text` / `file` | Attachments in messages and the composer, the Files panel, eDiscovery export files |
| `photo` | `image` | exact | `photo` / `image` | Image attachments, the Files panel and search filters for images |
| `download` | `download-simple` | exact | `download` / `download` | Download an attachment, export my data, eDiscovery export, "Get the update" |
| `external-link` | `arrow-square-out` | exact | `external-link` / `external-link` | Anything that opens the browser: sign in, create an account, join, integrations, a link card, a search result's link |
| `phone` | `phone` | exact | `phone` / `phone` | The header's call button (later; "coming soon") |
| `clock` | `clock` | exact | `clock` / `clock` | "Sending…" (pending), retention, waiting approvals, a member timeout, forum post times, the emoji picker's Frequently used tab |
| `hourglass` | `hourglass` | exact | `hourglass` / new (v1 used `clock`) | The composer's slow-mode countdown, the status bar's "slow down", the slow-mode setting in moderation |
| `cloud-off` | `cloud-slash` | exact | `cloud-off` / `cloud-off` | A message or draft queued while offline |
| `wifi-off` | `wifi-slash` | exact; in duotone the tinted part is a wedge | `wifi-off` / `wifi-off` (unused in v1) | The connection banner and the status bar's connection pill when offline |
| `refresh` | `arrows-clockwise` | exact: two arcs | `refresh` / `refresh-cw` (unused in v1) | Try again (a failed send, error states, the launch screen's retry), "Reconnect now", the status bar's sync state at rest |
| `loader` ◆ | `circle-notch` | close: a ring of about 311° with a 49° notch | `loader-2` / new (v1's spinner was a canvas) | The spinner: buttons that are working, the status bar's sync, loading lists (§7.3 row 63) |
| `tag` | `tag` | exact | `tag` / new | Forum tags |
| `sort` | `arrows-down-up` | exact | `arrows-sort` / new | Forum sort; sortable table columns in admin |
| `filter` | `funnel` | exact | `filter` / new | Search filters |
| `text` | `text-t` | exact: a T | new / new | Turn into Text: the rich editor's `/` list (§9.3, *Pickers in the editor*) |
| `list-bullets` | `list-bullets` | exact | new / new | Turn into a bulleted list: the editor's `/` list |
| `list-numbers` | `list-numbers` | exact | new / new | Turn into a numbered list: the editor's `/` list |
| `quote` | `quotes` | exact | new / new | Turn into a quote: the editor's `/` list |
| `code-block` | `code-block` | exact | new / new | Turn into a code block: the editor's `/` list |
| `bold` | `text-b` | exact | new / new | Bold: the editor's `/` list |
| `italic` | `text-italic` | exact | new / new | Italic: the editor's `/` list |
| `strikethrough` | `text-strikethrough` | exact | new / new | Strikethrough: the editor's `/` list |
| `code` | `code` | exact: angle brackets | new / new | Inline code: the editor's `/` list |
| `cut` | `scissors` | exact | new / new | Cut: the editor's command registry (its menus) |
| `paste` | `clipboard` | exact | new / new | Paste: the editor's command registry (its menus) |
| `paste-text` | `clipboard-text` | exact: a clipboard with lines | new / new | Paste as plain text: the editor's command registry (its menus) |
| `select-all` | `selection-all` | exact | new / new | Select all: the editor's command registry (its menus) |

**Status and controls**

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `check` ◆ | `check` | exact; in duotone a smaller check on a 0.2 box | `check` / `check` | The checkbox mark, the chosen item in menus and selects, the chosen segment, the sent check on your message, save in the composer's edit mode, copied, mark as read, a confirmed sign-in |
| `circle-check` | `check-circle` | exact | `circle-check` / `circle-check` | Success banners and toasts, form rules that are met, approved (agents), a connected agent, a resolved moderation item |
| `alert-circle` | `warning-circle` | exact | `alert-circle` / `circle-alert` | Errors: a failed send, error states, field errors, a stopped agent, the kill switch |
| `alert-triangle` | `warning` | exact | `alert-triangle` / `triangle-alert` | Warnings: warning banners, a failed sign-in in security activity |
| `info-circle` | `info` | exact | `info-circle` / `info` | The header's channel details button (⌘.), info callouts, system messages, Settings' About |
| `help-circle` | `question` | exact | `help-circle` / `circle-question-mark` | Keyboard shortcuts and help |
| `x` | `x` | exact; in duotone on a 0.2 box | `x` / `x` | Close dialogs, panes and toasts; remove a chip; cancel an upload; dismiss; denied (agents) |
| `minus` | `minus` | exact; in duotone on a 0.2 box | `minus` / `minus` | The mixed checkbox, a form rule not met yet, a paused agent |
| `plus` | `plus` | exact; in duotone on a 0.2 box | `plus` / `plus` | Add or join a workspace (rail), create a channel or category, new message, connect an agent |

**Notifications**

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `bell` ◆ | `bell` | exact | `bell` / `bell` | A channel's notification level (the header button and the sidebar row menu), notification settings |
| `bell-off` | `bell-slash` | exact | `bell-off` / `bell-off` | Muted channels in the sidebar; the mute toggle when muted |
| `moon` | `moon` | exact | `moon` / `moon` (unused in v1) | Do not disturb (presence picker, DND schedule); the Dark theme option |
| `calendar` | `calendar-blank` | exact | `calendar` / new | The DND schedule; consent and invite expiry |

**Settings, admin and agents**

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `sun` | `sun` | exact | `sun` / `sun` (unused in v1) | The Light theme option |
| `device-desktop` | `desktop` | exact: a monitor on a stand | `device-desktop` / `monitor` | Desktop sessions, "new device" in security activity, the "Follow the system" theme option |
| `device-mobile` | `device-mobile` | exact | `device-mobile` / new | Phone sessions (the later Flutter client) |
| `world` | `globe` | exact | `world` / new | Web sessions; public communities (Discover, community settings) |
| `keyboard` | `keyboard` | exact | `keyboard` / `keyboard` | Keybindings settings |
| `text-size` | `text-aa` | close | `text-size` / new | Font size in Appearance |
| `accessible` | `person-simple-circle` | close: a figure in a circle | `accessible` / new | Accessibility settings |
| `eye` | `eye` | exact | `eye` / `eye` | The read-only composer ("You can read #x but not post"), "who can see" in channel access, "read" in agent activity |
| `eye-off` | `eye-slash` | exact | `eye-off` / `eye-off` (unused in v1) | Hidden channels in channel access; a community hidden from Discover |
| `logout` | `sign-out` | exact | `logout` / `log-out` | Sign out; revoke a session; "session revoked" in security activity |
| `shield` | `shield` | exact | `shield` / new | Roles and permissions, moderation, privacy, security activity |
| `ban` | `prohibit` | exact | `ban` / new | Bans; ban a member |
| `user-x` | `user-minus` | approximate: Phosphor has no user-x | `user-x` / new | Kick a member; remove from a channel |
| `user-plus` | `user-plus` | exact | `user-plus` / new | Invite people (workspace menu, invite modal); join events in system messages |
| `mail` | `envelope-simple` | exact | `mail` / new | Invites by email; email verification |
| `history` | `clock-counter-clockwise` | exact | `history` / new | Audit log |
| `plug` | `plug` | exact | `plug` / new | Integrations |
| `robot` | `robot` | exact | `robot` / new | Agents: the admin list, connect, activity, and the agent mark beside an agent's name |
| `power` | `power` | exact | `power` / new | The kill switch |
| `activity` | `pulse` | exact | `activity` / new | The agent activity feed; round-trip time in the status bar |
| `star` | `star` | exact; not bundled | `star` / `star` (unused in v1) | No v2 screen uses it. Listed so v1's set is fully accounted for; **not bundled** until a screen needs it |

**Emoji picker category tabs**, in the picker's order (§8.8.4): Frequently used, Smileys, People reuse `clock`, `smile` and `user`; then

| Our name | Phosphor | Fit | Replaces (D10 / v1) | Where used |
|---|---|---|---|---|
| `paw` | `paw-print` | exact | `paw` / new | Animals and nature |
| `food` | `fork-knife` | exact | `tools-kitchen-2` / new | Food and drink |
| `car` | `car` | close: a front view | `car` / new | Travel and places |
| `ball` | `soccer-ball` | exact | `ball-football` / new | Activities |
| `bulb` | `lightbulb` | exact | `bulb` / new | Objects |
| `heart` | `heart` | exact | `heart` / new | Symbols |
| `flag` | `flag` | exact | `flag` / new | Flags |

**Inventory check.** Every item of `docs/design/screen-inventory.md` is covered: each screen's icons are in the rows above, and screens with no icon of their own (day dividers, author grouping, code blocks, the presence picker's marks, badges) are drawn by the kit (§8.1). A new screen adds its glyphs here first.

### 8.5 How icons ship

- **Files.** `client/ui-kit/assets/icons/<weight>/<our-name>.svg`, upstream bytes from `@phosphor-icons/core` 2.1.1 (and ours, drawn on its grid), never edited. `regular/` always ships (the marks of a duotone identity, and the fallback), and so does every filled identity's weight and mark weight, because the identity switch is one redraw and every built-in identity is in the binary (today `regular/`; with D12 and D13, `duotone/` and `light/` too); `fill/` holds only the active set. `design-tokens.json` lists them (`shared.icons.ships`). The folder keeps a `README.md` (our name → Phosphor name, the version, how to add one), `manifest.json` (each file's SHA-256) and Phosphor's `LICENSE`.
- **Embedded** in the binary with `include_bytes!`, served through the app's `AssetSource`. Views draw `svg().path(path)` with a `&'static str` path from the `icons!` macro, such as `icons/regular/bell.svg`. They never use `svg().data(bytes)`: in gpui-pre 0.3.16 `Svg::data` hashes and copies the bytes and formats a path on every render (`elements/svg.rs:56-66`).
- **The `Icon` enum** (K1 or K2, per the port audit) has one variant per name, `ALL`, `name()` and `path(weight)`; the theme carries the identity's weight and mark weight, so `icon(Icon, token)` takes a size token and never a weight.
- **Tests** (plain Rust, no window):
  1. Every file has `viewBox="0 0 256 256"`, `fill="currentColor"`, no stroke attribute anywhere, and plain paths only (a duotone file: two, the first at opacity 0.2).
  2. Every upstream file matches its SHA-256 in `manifest.json`; our own drawings (`add-reaction`) match `draw_icons.py`'s output, recorded in the same manifest with their own hash.
  3. Every `Icon` has a file in every weight a filled identity uses (its weight and its mark weight), and the README's list matches `Icon::ALL`.
- **Licence.** Phosphor's MIT text ships in the app's notices (About → Open-source licences) as a bundled asset in `xtask/src/licences.rs`'s `BUNDLED` list: name "Phosphor Icons (icons)", version 2.1.1, MIT, `https://github.com/phosphor-icons/core`, `client/ui-kit/assets/icons/LICENSE`. `cargo xtask licences` regenerates `apps/kizuna-desktop/licenses.json`, and `just licences` checks it.
- **Adding an icon:** check that Phosphor 2.1.1 has it, add a row to `icons.py` and §8.4, fetch it in every weight (`docs/design/identity/fetch_icons.py` records the hashes), regenerate the tokens (`KIZUNA_UPDATE_TOKENS=1`, which adds it to `Icon`), run the kit's icon generator (`python3 -I docs/design/kit_icons.py`) and the kit's tests (`client/ui-kit/assets/icons/README.md`).

### 8.6 Micro-animations

Nine icons move, each at one moment that explains something: your message left, something landed in your inbox, a setting took, a thing opened, work is under way. Every movement is a transform of the icon's SVG (scale, rotate, translate, alpha), never of a box. Durations and curves are §7.2's tokens; the few distances and angles that are only for icons are below, as theme tokens beside §7's (task K1).

**How they run in GPUI 0.3.16** (§7.5):
- **One-shots** can't use an SVG timed transformation, which only repeats and is phase-locked to the app clock. They run in a small leaf view, the kit's **`IconMoment`** (K10), on a caller-owned `MomentPlayer` (K4): each frame the view samples the player and sets the SVG's `with_transformation` from it, asking for the next frame only while the icon moves. The player counts its plays, so a play starts from zero and plays once, and a row that scrolls out and back shows the moment's end, never a replay. The catalogue's `with_animation` and `with_animations` (two phases) name this kind of drive.
- **The cost of a one-shot is Leaf**: the moment's view and its thin parents re-render each frame (≤ 1 ms, §7.4), for its duration at 60 Hz (each part's §7 gives the frame counts). A moment inside a message row that is already animating rides on that row's re-render (Row).
- **Loops** (only while waiting) are SVG timed transformations: GPU, with no re-render.
- **Pivot.** GPUI rotates and scales about the icon's centre. A pivot elsewhere (the bell's top) is the rotation plus the translation (p − c) − R(θ)(p − c), where c is the centre and p the pivot; `IconMoment` computes it each frame.
- **Scale never goes above 1.** Moments grow into place: from below 1 to 1, never past it (`tokens.py --check` holds every part's `icon-grow-from` and `icon-press-from` below 1).
- **Clipping.** Movement stays within the icon's button or row, so no parent clips it: a shared limit of 4 px holds every part's `icon-nudge` and `icon-dip` (checked).

**Icon motion values** (tokens; tests zero the durations as §7.4 says). `icon-turn` is shared, because a chevron's collapsed angle carries meaning, and so is `icon-send-alpha`; each part's §7 gives the others:

| Token | Value | Used by |
|---|---|---|
| `icon-turn` | −90° | Chevron: its collapsed angle |
| `icon-send-alpha` | 0.85 | Send: the plane's alpha at the far end of its nudge |
| `icon-nudge` | the part's | Send: travel along the plane's heading |
| `icon-dip` | the part's | Inbox: the drop |
| `icon-swing` | the part's | Bell: the first swing's amplitude |
| `duration-swing` | the part's | Bell: the whole swing |
| `icon-grow-from` | the part's | Check: its starting scale (as §7.3 row 43) |
| `icon-press-from` | the part's | Pin and bookmark: their starting scale |
| `icon-press-turn` | the part's | Pin: its starting angle |
| `icon-sway` | the part's | Search: the sway while searching, either way (±) |
| `duration-tint` | the part's | Reduce motion: an icon moment's tint to accent-text, in and out (0: at once) |
| `duration-tint-hold` | the part's | Reduce motion: how long the tint holds |

`delay-copied` and `icon-quiet` are shared delays (§7.2.1).

**The catalogue** (§7.3 row 68 points here). As in §7.3, the **GPUI method** column names the kind of drive: the kit plays each one-shot moment on a caller-owned moment player, sampled like a transition (§7.2.5), so a row that scrolls out and back never replays it; under reduce motion the same player runs the tint, with frames only while it fades and one timer across its hold.

| Icon | Trigger | What moves | Duration and easing | GPUI method | Cost | Reduce motion |
|---|---|---|---|---|---|---|
| `send` | You send and the composer accepts it (Enter or the button; not when the send is refused or empty) | Translate `icon-nudge` along each of x and −y (the plane's heading, as the D0 pages draw it), alpha 1 → `icon-send-alpha`, then back to rest | Out `duration-small`, `ease-enter`; back `duration-medium`, `ease-move` | `with_animations` (two phases) → `with_transformation`, in `IconMoment` | Leaf | Tints instead (§7.2.5): `accent-text` over `duration-tint`, held for `duration-tint-hold`, back over `duration-tint` |
| `inbox` | A new mention of you, or a reply to you, reaches the Inbox while the window is focused and the shortcut is visible. Not for a page of the Inbox loading, not for muted channels unless you were mentioned, not while do not disturb holds alerts, and at most once per `icon-quiet` | Translate down `icon-dip`, then back: something landed in the tray | Down `duration-micro`, `ease-enter`; back `duration-small`, `ease-move` | `with_animations` → `with_transformation`, `IconMoment` | Leaf | Tints instead (§7.2.5): `accent-text` over `duration-tint`, held for `duration-tint-hold`, back over `duration-tint`; the count changing (§7.3 row 49) is the signal too |
| `bell` | You turn a channel's notifications back on (unmute, or from "Nothing" to a level that alerts). Muting swaps to `bell-off` at once, with no motion: going quiet is quiet | Rotate about the bell's top (pivot at 128, 24 on the 256 grid: where the bell hangs): θ(t) = `icon-swing` · (1 − t)² · sin(5πt), a swing that dies away (peaks at about 0.82, −0.50, 0.26 and −0.10 of `icon-swing`); where the `bell` variant is `tick` (§9.0), three equal ticks of `icon-swing` instead, linear | `duration-swing`, `ease-linear` (the curve is in θ) | `with_animation` → `with_transformation` (rotation plus pivot translation), `IconMoment` | Leaf | Tints instead (§7.2.5): `accent-text` over `duration-tint`, held for `duration-tint-hold`, back over `duration-tint`; the glyph swaps at once |
| `check` (confirm) | The server acknowledges your message (the sent check appears, §7.3 row 27); a checkbox or radio is ticked (§7.3 row 43); "Saved" after a setting is stored | Scale `icon-grow-from` → 1 and alpha 0 → 1. Going away (unticking) fades out with no scale | `duration-micro`, `ease-enter` | `with_animation` → `with_transformation`; in a message row it rides on row 27's animation, with no view of its own | Leaf (controls), Row (the sent check) | Appears at once |
| `copy` → `check` | A copy succeeds (the clipboard write returned) | `copy` swaps to `check` in `success-text`, which grows in as the confirm check does. After `delay-copied` it swaps back to `copy` at once. "Copied" goes to the live region and the tooltip | Grow `duration-micro`, `ease-enter`; the hold is a timer | `with_animation` → `with_transformation`, `IconMoment`; timer for the swap back | Leaf | Swaps at once, holds, swaps back |
| `chevron` | You collapse or expand a disclosure (a sidebar category, the launch details, an expandable row) | Rotate 0 ↔ `icon-turn` about its centre. At rest the angle is a static `with_transformation`, which costs nothing. A second toggle mid-turn jumps to the end and turns back from there (§7.1) | `duration-small`, `ease-move` | `with_animation` → `with_transformation`, `IconMoment`; static `with_transformation` at rest | Leaf | At the new angle at once (GPUI draws the end pose) |
| `pin` / `bookmark` | You pin or save a message; the marker appears on the row and the toggle turns on. Unpinning or unsaving swaps back at once | The fill glyph replaces the outline and scales `icon-press-from` → 1, pressed in like a pin; the pin also turns from `icon-press-turn` to 0 | `duration-small`, `ease-enter` | `with_animation` → `with_transformation`; the row re-renders for the marker anyway | Row (the marker), Leaf (a toggle button) | Filled at once |
| `search` | A search or member search has been waiting on the server for longer than `delay-pending`. It stops when results arrive. It takes the spinner's place in the search field and is the only spinner there | Rotate ±`icon-sway` about its centre, back and forth, while waiting (a loop only while in progress, §7.1) | `duration-loop` per sway there and back, `alternate()`, `Easing::EaseInOut` (`ease-settle`) | SVG timed (`TimedTransformation` from −`icon-sway` to +`icon-sway`, `alternate()`, `with_max_fps(30)`) | GPU | Still magnifier; "Searching…" in the field's live region |
| `loader` | Waiting is real: a button's action, the status bar's sync, or a list loading, each only after `delay-pending`. `refresh` never turns: when a retry is pending it swaps to `loader` in the same box, because a timed rotation starts at the app clock's phase, and a visible glyph would jump to a random angle | Turns clockwise (§7.3 row 63) | `duration-spin`, `ease-linear` (`Easing::Linear`) | SVG timed (`TimedTransformation::rotation`, `with_max_fps(60)`) | GPU | Still, with its text label |

**Not icon moments.**
- The reaction you add is §7.3 rows 51–54 (the emoji's pop and the burst), not an icon.
- `add-reaction` doesn't move. A D0 page's lift on hover is dropped, because hover is instant (§7.1).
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
- **A moment never re-renders cached content.** An icon that moves inside the sidebar, header or composer is its own `IconMoment` view. GPUI 0.3.16 marks every ancestor of a redrawn view dirty, so while it moves it re-renders only its own leaf and the thin views above it; the content beside it, in cached views, is never re-rendered, and the loops re-render nothing. The views above a moving icon stay thin and uncached, because a cached view that re-renders also re-renders every cached view inside it: a region's heavy content sits in cached views beside the icon, never above it. K10's render-count test proves exactly this.
- **One moment per icon at a time.** A trigger while a moment is playing is ignored. The chevron is the exception: it carries state, so it jumps to its end and turns from there.
- **Reduce motion:** GPUI draws a one-shot's end pose and a loop's `from` pose, so nothing moves without any extra code. The only kit work is the copy check's timer, which runs either way. No icon gets the reduced fade.

### 8.8 Emoji

Every identity's emoji are Google's **Noto** emoji: one set, round and friendly. Emoji are people's words, not icons, so this section is separate from the icon set. An emoji is drawn in one of two ways:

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
| **Animations** | Noto Animated Emoji: `fonts.gstatic.com/s/e/notoemoji/latest/<codepoint>/lottie.json` for every emoji in `noto-emoji-animation/data/api.json` (881 files, skin-tone variants included; the 874 for emoji in the picker data are bundled, the other 7 are newer than it). The path is `latest`, which moves, so the asset build fetches once and commits the gzipped files with a manifest (each file's URL, fetch date and SHA-256) and a copy of the licence statement from Google's FAQ page | **CC BY 4.0** (content, with attribution; see Attribution below) | 10.44 MB as gzipped Lottie (874 files, measured by the asset build; R1 estimated 5.3 MB from 0.60 MB per 100). Upstream's files have no whitespace to strip | Reactions, jumbo messages, the picker's preview, and their stills (the rest frame) |
| **Stills** | Noto Color Emoji, `googlefonts/noto-emoji` `2D/fonts/Noto-COLRv1.ttf` and `2D/fonts/LICENSE` | SIL OFL 1.1 (fonts); Apache-2.0 (the repository's tools and images) | 5.0 MB upstream (5,038,236 bytes); 2.85 MB deflated in the binary (measured) | The still of every emoji that can't animate where it is shown (§8.8.3). Read as data and rasterised by the kit (below); never put in the font fallback list |
| **Picker data** | `googlefonts/emoji-metadata` `emoji_16_0_ordering.json` (Emoji 16.0, owner, 2026-12-09) | Apache-2.0 | 0.65 MB upstream; the build keeps only the fields below, in one table with the names (`table.tsv`, 316 KB) | Categories and order (1,749 emoji in 9 groups), shortcodes, emoticons, skin-tone variants. Its `animated` flags aren't read (§8.8.3) |
| **Names and keywords** | Unicode CLDR annotations, English (`annotations/en.xml` and `annotationsDerived/en.xml`) | Unicode License v3 | In `table.tsv` (above) | Accessible names, the preview's name, search |
| **Emoji in text** | The OS: Apple Color Emoji, Segoe UI Emoji, Noto Color Emoji (Linux) | Not bundled | 0 | Every emoji inside text (§3.4) |

**Why the text emoji are the OS's for now, not a bundled Noto font.** The owner wants Noto everywhere, later (2026-12-09): the look is most even that way, but GPUI 0.3.16 can't draw a bundled Noto font on two of the three OSes (read in its source), so text emoji stay the OS's until it can:
- `NotoColorEmoji.ttf` (10.7 MB) is CBDT colour bitmaps. CoreText doesn't draw CBDT (Noto's README: "On macOS, only Chrome supports it"), and GPUI's DirectWrite path asks only for COLR layers (`gpui-pre-windows` `direct_write.rs`: "todo: support formats other than COLR"). Only Linux (cosmic-text and swash) would draw it.
- `Noto-COLRv1.ttf` (5.0 MB) is COLR version 1 (paint graphs with gradients). swash reads only version 0 layers, and GPUI's DirectWrite path translates only COLR layers, not paint graphs. CoreText wasn't checked.
- So a bundled font would give Noto on Linux and boxes or plain outlines elsewhere. The OS fonts are complete, hinted for text, and cost nothing. The trade-offs:
  - On macOS and Windows an emoji in text (Apple's or Microsoft's art) looks different from the same emoji in a reaction (Noto's). Where an emoji is large or animated, every identity gets Noto.
  - **Windows has no flags in text:** Segoe UI Emoji has no regional-indicator flags, so a flag inside text (a message, the composer) shows as its two letters (🇯🇵 as "JP"). A flag in a reaction, a jumbo message or the picker is Noto's.
  - On Linux, text emoji need the distribution's Noto Color Emoji package, a recommended dependency of the Linux packages (§3.4). Bundling `NotoColorEmoji.ttf` for Linux alone would add 10.7 MB for a case the package already covers, so it isn't bundled.
- **Text emoji move to Noto** as soon as GPUI can draw a bundled COLRv1 font on macOS and Windows (Linux follows the same change): then `Noto-COLRv1.ttf` goes first in `FontFallbacks` on every OS and text emoji become Noto too, the owner's "Noto everywhere, later" (tracked as the client work list's follow-up F-D6). K20's Gallery page shows the test line of §3.4 (it includes a flag) so the gaps stay visible until then.

**How the kit draws a still.** The same `vello_cpu` 0.5 that draws the Lottie animations (R1) has a `text` feature whose glyph painter (`glifo` 0.6, Apache-2.0 OR MIT) draws COLR version 1 glyphs through `skrifa`. The kit rasterises Noto stills with it on the background executor, at the exact device size. K20 checked it against Noto's own pictures: `just check-emoji-stills` draws all 3,755 stills at 136 px and compares each with the same emoji's bitmap in `NotoColorEmoji.ttf` (CBDT, the same commit), failing one whose mean difference is over 2% or whose visibly different pixels (a channel off by more than 64) are over 3%; a sample of 26 runs with the kit's tests, and the Gallery shows stills beside the PNGs. 20 are over and none is drawn wrong by the kit: in 3 (😱 😰 😶‍🌫️) the bitmap itself is wrong (see-through gradient stops came out black), and the repository's `png/128` at the same commit matches the kit; in 17 thin-line pictures (calendars, charts, a page, paperclips, a stethoscope, the toned merpeople, the Sark flag) the font's vector and bitmap builds sit about a pixel apart. Chrome, whose Skia is the reference COLRv1 renderer, draws all 20 as the kit does. The check keeps them as known, each with a ceiling. So the fallback (still sheets made at build time from Noto's PNGs, Apache-2.0, 4.95 MB for all 3,750 at 32 px) isn't needed.

**The rest frame.** An animation's first frame is not the still's pose (R1: 😀 starts on a slight smile). The build picks, for each animation, the frame closest to its Noto still (the smallest pixel difference at 64 px). That **rest frame** is the still of an animated emoji wherever it can play (reaction chips, jumbo messages, the preview), and every play starts and ends on it, so nothing jumps. Everywhere else (the grid, menus, the skin-tone choices, the status button) and for every emoji Noto doesn't animate, the still is the `Noto-COLRv1.ttf` glyph; since the rest frame is chosen to match it, the two differ very little.

**Attribution.** About → Open-source licences lists four bundled entries beside the crates. They go into `xtask/src/licences.rs`'s `BUNDLED` list for `kizuna-desktop` when v2's app is added back to its `BINARIES` (today the desktop is skipped and its `BUNDLED` entries are v1's). `BUNDLED` copies one licence file per entry into the notices, checks no licence and has no field for an attribution line, so each entry's file is a notice the asset build writes: the text below, then any copyright or credit line the sources carry (the font's name table, fields in `api.json` or the Lottie files), then the licence's full text. The animations are content, not software: like DB-IP's data (a `[[data]]` entry in `deploy/licence-register.toml`), they get an entry in that register naming the licence and the attribution, and K20 adds a check that every bundled entry's licence is OSI-approved or is this one CC BY 4.0 content entry. Cargo's `deny.toml` governs crates only and doesn't change.

| Entry | Licence | Text shown |
|---|---|---|
| Noto Animated Emoji (animations) | CC BY 4.0 | "Animated emoji by Google, from Noto Emoji (googlefonts.github.io/noto-emoji-animation), licensed under Creative Commons Attribution 4.0 International (creativecommons.org/licenses/by/4.0). Modified: Kizuna re-renders the animations as sprite frames at the sizes it shows. Provided as is, without warranties; see section 5 of the licence." Then any copyright notice supplied with the files (CC BY 4.0 §3(a)(1)(A)) |
| Noto Color Emoji (emoji images) | OFL 1.1 | The font's copyright line and the `LICENSE` file from `2D/fonts/` |
| Emoji metadata (picker order, shortcodes, skin tones) | Apache-2.0 | The repository's `LICENSE` |
| Unicode CLDR (emoji names and keywords) | Unicode License v3 | The licence text from the CLDR release |

#### 8.8.2 Sizes

Every emoji the kit draws has a size token. The kit rasterises each emoji at the exact device size of its box (logical px × the window's scale, rounded to a whole pixel), so an emoji is drawn one to one, never resampled. Boxes are whole logical pixels, so GPUI's bounds snapping keeps them on device pixels. The one exception is the reaction pop (§7.3 row 52), which draws the 100 % raster smaller (and at the top of its overshoot, a little larger) until the spring settles, about half a second. Kit emoji don't scale with the text-size setting, as icons don't (§4); text emoji do, with their role.

| Token | px | Device px at 1× / 2× | Where | Animated |
|---|---|---|---|---|
| `size-emoji-reaction` | **D** | 1× and 2× its value | Emoji in a reaction chip (`size-reaction` **D**), in a fixed box | Yes |
| `size-emoji-jumbo` | **D** | 1× and 2× its value | A message that is only emoji | Yes |
| `size-emoji-menu` | 20 | 20 / 40 | Menu rows: emoji autocomplete, status suggestions; the skin-tone button; the custom status editor's emoji button | No |
| `size-emoji-picker` | 24 | 24 / 48 | The picker's grid, the skin-tone choices | No |
| `size-emoji-cell` | 36 | 36 / 72 | A grid cell (the emoji centred, 6 px each side) | n/a |
| `size-emoji-preview` | 32 | 32 / 64 | The picker's preview footer | Yes |
| `size-emoji-picker-width` | 348 | n/a | 9 cells (324) and `space-3` each side; the right side holds the scrollbar's track | n/a |
| `size-emoji-picker-height` | 420 | n/a | The whole picker; the grid gets what is left (about seven rows). Short windows: the window's height less 16 | n/a |

- **Emoji in text:** no token. The glyph takes the role's size, sits on its baseline and never makes the line taller (§3.1). The composer is text, so emoji typed or picked into it are `body` glyphs.
- **Jumbo:** a message whose body is only emoji and spaces, with 1 to 10 emoji (counted as grapheme clusters), shows them at `size-emoji-jumbo`, `space-1` apart, wrapping. Only emoji the build knows count (sequences in the picker data, looked up in their fully-qualified form; a sequence counts without its U+FE0F too, as fonts draw it as emoji either way, but a lone character only with it: "©" or "♥" alone stays text). Eleven or more, an emoji the build doesn't know, or any other character (a word, a mention, a link), and they stay text. A jumbo body is still text underneath: selection, copy and the accessible name are the emoji characters. Edits re-check the rule.
- **Reaction emoji:** `size-emoji-reaction` centred in `size-reaction`, with whole pixels above and below in both densities.

#### 8.8.3 Still and animated

**Which emoji animate:** every emoji for which Noto ships an animation (a Lottie file listed in `api.json`, so one in the build), and no other (decided 2026-12-09). The picker data's `animated` flags are not read: the 16.0 file's flags are older than many of Noto's animations, a data artefact (the 17.0 file already flags 150 more of the same emoji). Counted from `api.json` as fetched on 2026-12-09 (881 files) against the pinned 16.0 picker data: 643 of the 1,749 picker entries animate (604 emoji, since 39 sit in two groups), mostly smileys (235 of 249), animals and nature (134), food and drink (69) and activities (60), and so do 270 skin-tone variants. That uses 874 of the 881 files; the other 7 are Emoji 17.0 emoji the 16.0 picker doesn't list. One emoji the 16.0 file flags, `:jack-o-lantern:`, has no animation, so it stays a still. The rest are always stills. The asset build counts per group from the files it bundles; if its counts differ, this paragraph and §8.8.4's table are corrected from it.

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
- **The Animate emoji switch** (Settings → Accessibility, on by default) stops emoji animation only: off, nothing plays and the clock never starts, as under reduce motion, but the pop and burst still play unless reduce motion is on. Accessibility settings sync to every device, so it is a synced preference beside `reduce_motion`. That needs a new field of `Preferences` in `contracts/catalog.toml` and its server slice first (contract-first); until both exist the switch is shown on and disabled, saying it is coming soon (owner, D4 and D14, 2026-12-18: a place the server lacks shows "coming soon" in place). The owner confirmed the switch, in Settings → Accessibility, on 2026-12-09.

**Emoji motion values** (theme tokens beside §7's and §8.6's; tests zero `emoji-fps`, which stops every play):

| Token | Value | Used by |
|---|---|---|
| `emoji-fps` | 30 fps | The emoji clock: frames a second for every playing animated emoji |
| `emoji-max-playing` | 8 | Animated emoji playing at once in a window: the clock's own cap, apart from §7.4's limits; the ninth shows its still |
| `emoji-hover-max` | 5000 ms | A hover loop starts no new cycle once the pointer has rested this long; the emoji then rests until the pointer leaves and comes back |
| `emoji-ask-max` | 1000 ms | A play asked for (a reaction added, a message arriving) waits at most this long for its art or its row to be drawn; a moment missed never plays later |

#### 8.8.4 The picker

The picker's frame (surface, tabs, grid, preview, skin-tone button) is in §9.9. It opens from the composer's `smile` button, from `add-reaction` (the hover toolbar, the add chip, the message's More menu), with + on the keyboard's message (§11.2), and from the custom status editor's emoji button. It anchors to its trigger like any popover and flips when there is no room. For a reaction it is named "Add a reaction"; from the composer, "Choose an emoji"; from the status editor, "Choose a status emoji", where picking sets the button's emoji and closes the picker (it counts in Frequently used like any pick).

**Categories and their order.** The grid shows every category in one scrolling list, in this order, each under its heading; a tab jumps the grid to its heading at once (row 59) and the underline follows the heading in view (row 44). The groups and the order inside each come from the picker data (Emoji 16.0), unchanged.

| # | Tab (§8.4) | Heading | Emoji | Animated |
|---|---|---|---|---|
| 1 | `clock` | Frequently used | Up to 16 | As theirs |
| 2 | `smile` | Smileys and emotion | 249 | 235 |
| 3 | `user` | People | 110 | 2 |
| 4 | `paw` | Animals and nature | 223 | 134 |
| 5 | `food` | Food and drink | 132 | 69 |
| 6 | `car` | Travel and places | 122 | 31 |
| 7 | `ball` | Activities | 117 | 60 |
| 8 | `bulb` | Objects | 266 | 51 |
| 9 | `heart` | Symbols | 260 | 57 |
| 10 | `flag` | Flags | 270 | 4 |

**Which Emoji version.** The build pins Emoji 16.0 (owner, 2026-12-09), a version the pinned Noto font and animations cover, and fails if any sequence in its table has no glyph in the pinned `Noto-COLRv1.ttf`. Emoji newer than the reader's OS font still show as Noto wherever the kit draws them (reactions, jumbo messages, the picker), but inside text they may draw as a box until the OS catches up. The build moves to a newer ordering file only when the owner decides to, and only to a version Noto's font and animations cover.

**Search** filters the local list as you type, with no delay and no sway (§9.3). It matches the start of any word of an emoji's CLDR name and keywords, any of its shortcodes (with or without colons) and its emoticons (`:)` finds 🙂); every word typed must match, ignoring case. Results are ranked: an exact shortcode, then a name that starts with the query, then a word of the name, then a keyword or shortcode; within a rank, frequently used first, then the picker's order. They replace the grid under one heading, "Results", and no tab is selected. None: "No emoji match "xyz"." in `small`, `text-muted`, centred in the grid. The result count goes to the live region politely ("12 emoji").

**Shortcodes** are the picker data's (Google's): `:party-popper:`, `:thumbs-up:` and `:+1:`, `:red-heart:`. The first is the one shown in the preview and the reaction tooltip. Common names from other apps (`:tada:`) are CLDR keywords, so search and autocomplete find them. In the composer, `:` opens the emoji menu (§9.3) with the best 8 matches when it starts a word (at the start of a line, or after a space or opening punctuation) and is followed by two characters, the first not a digit, so `10:30` and `http://` never open it. ↑ ↓ move, Enter or Tab inserts the emoji, Esc closes it, and typing the closing `:` of an exact shortcode inserts it at once. Emoticons are never replaced as you type. The app always sends the emoji character, never a shortcode; a status set elsewhere as `:shortcode:` (`identity.set_status` accepts either) is shown as its emoji, or as the text if the shortcode is unknown.

**Frequently used** is the first section, kept in `EmojiPrefs` on this device (catalog `[[local]]`, up to 16 emoji and the skin tone). Each entry keeps a use count and when it was last used; the section is ordered by count, then by the latest use. Picking an emoji (or a variant) counts one use. When the list is full, a new emoji replaces the least used one (the oldest on a tie). When any count reaches 50, every count is halved (rounded up), so old favourites fade. Until the first use it shows 👍 ❤️ 😂 🎉 😮 😢 🙏 👀. The catalog's purpose for `EmojiPrefs` still says "recently used emoji"; K20 changes that catalog line to "frequently used emoji (up to 16, with use counts and last use) and the skin tone" before building it (contract-first).

**Skin tones.**
- Six choices: the default (yellow), then light, medium-light, medium, medium-dark and dark (CLDR's names). The skin-tone button at the footer's end shows ✋ in your tone; it opens a popover of the six (row 60), a radio group. The chosen one has `accent-subtle`, a `line-swatch` ring in `text-primary` inside the cell's edge and a `check` at `size-icon-xs` in its lower corner, as a chosen swatch has (§9.2), so it never relies on colour; `ring-focus` when focused. The choices are named "Default skin tone", "Light skin tone" and so on, the chosen one checked.
- The tone you choose applies to all 155 emoji that take one, in the grid, search results and autocomplete. It is stored in `EmojiPrefs` on this device. Emoji showing two people take the same tone for both.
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
- The grid is a grid named "Emoji". Each heading is a row of its own holding one row header named by it. Each cell is a grid cell named by its CLDR name with its tone ("waving hand: medium skin tone") and its position in its group, and described by its category (the heading it is under). Shortcodes aren't spoken (a screen reader would read every colon and hyphen); the preview shows them.
- The preview footer is hidden from the tree (the focused cell already says it). The skin-tone button is "Skin tone: medium", with expanded state.

**Custom workspace emoji: none in v2.** The screen inventory and the catalog have none. The server takes any short string that isn't plain ASCII as a reaction (`messaging.add_reaction`: 1 to 16 characters, no spaces or control characters, at least one outside ASCII, else `NOT_AN_EMOJI`) and keeps `c:<id>` for later (docs/02, docs/03). When custom emoji come, they get a tab after Frequently used and are drawn as stills at these sizes; nothing here changes.

#### 8.8.5 Reactions

The chip's anatomy, colours and states are in §9.6 (reactions bar and reaction chip) and §10; its motion is §7.3 rows 51–56 and 61.

**Adding a reaction:**
1. **Open the picker** from the hover toolbar's `add-reaction`, the add chip (last in the bar once a message has reactions), the message's More menu, or + on the keyboard's message.
2. **Pick.** The picker closes at once (row 57). The chip changes at once, before the server answers: a new chip fades in, or an existing one turns "yours" (row 51); the count cross-fades (row 53). The app sends the emoji fully qualified (the picker data's form, with U+FE0F where Unicode gives one), so ❤ and ❤️ never become two chips that look alike.
3. **Pop and burst,** only for your own new reaction (rows 52–54): the emoji grows from the burst's start scale with `spring-lift` and the burst plays once (the part's §7 gives both). If Noto animates the emoji, it plays once too, inside the growing box. Never for others' reactions, never on replay, never under reduce motion.
4. **If the server refuses,** the chip goes back as it was and a toast says "Couldn't add the reaction. Try again." (or, for `TOO_MANY_REACTIONS`, "Couldn't add the reaction: this message already has 20."). A refused removal is the same the other way: your reaction comes back as it was, with "Couldn't remove the reaction. Try again.".
5. **Picking an emoji you already reacted with** changes nothing and plays nothing (the server takes it twice as once). Pressing your own chip removes your reaction (row 56).
6. **Offline:** adding and removing work as when online, and the command waits in the outbox (catalog `Outbox`) like a queued message, replayed when the connection is back. If it is too old to replay or is refused then, step 4's rollback and toast follow.

**From the keyboard.** On the keyboard's message, → moves into its reactions bar, a toolbar with roving focus (§11.2): ← → move between the chips and the add chip, Home and End jump to the first and last, Enter or Space toggles a chip (adds you, or removes your reaction) or opens the picker from the add chip, and Esc, or ← on the first chip, goes back to the message. A chip reached this way shows its tooltip at once and plays its emoji once (§8.8.3).

**Counts.** `caption` at its count weight, tabular. Exact up to 999, then "1k", "1.2k", "12k" (one decimal under 10k). Screen readers hear the exact number ("party popper, 1,204, you reacted").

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
| The burst (row 54) | Leaf | `duration-burst` at 60 Hz | Counts against the Leaf limit (8); emoji never take its place |
| Hover starts or stops a loop | None (the hover redraw, row 39) | n/a | n/a |
| First upload of a sprite sheet to GPUI's atlas (main thread) | Counted in the frame's 8 ms | 0.1 ms a sheet at 32 px, about 0.9 ms at 96 px (computed: opening the window with sheets minus the static baseline) | At most 2 new sheets a frame (estimated from 0.9 ms a 96 px sheet); others show the still until theirs lands |
| Stills: the grid's and menus' `Noto-COLRv1.ttf` glyphs, and rest frames | Rasterised on a background thread; the upload is counted in the frame's 8 ms | Not measured. A still is one cell, far smaller than a 32 px sheet of about 70 cells (0.1 ms, computed); K20 measures the time per still | Visible rows first, then the rest as the grid scrolls; a cap of new stills per frame that K20 sets from its measurement. A cell stays empty until its still lands, with no fade |
| Rasterising (Lottie parse, frames, rest frames) | Background thread | Parse 1.6–2.0 ms, frames about 4 ms at 32 px and 11 ms at 96 px per emoji (measured) | Deduped while in flight |

**Fifty animated emoji on screen** (ten messages with five reactions each, R1's bench) stay within budget, with room to spare:
- **Only 8 can play.** The other 42 are stills: one cell each, painted only when their row repaints, at no cost per tick.
- **Even with no cap,** all 50 changing frame every tick in one flat view measured **0.80 ms** median per tick (p90 0.92, p99 1.20) with sheets at 32 → 16 px, and **0.65 ms** (p99 0.97) at 96 → 48 px. Every tick is under the Row budget (2 ms), even at p99, and far under the 8 ms frame.
- **What a tick costs is the views it re-renders, not the emoji.** Notifying ten cached rows measured 0.62–0.68 ms. So the clock notifies only the views holding playing emoji, the rows around them must be cached views (K7), and it must never notify the message list itself (that would make every tick Region) or the window. Thinner leaf views might cost less again (estimated, not measured; `bench-emoji` checks it).
- **Sheets, not frames.** Separate 96 px frames for 50 emoji came to 107 MB, over GPUI's 64 MB budget for inactive atlas tiles, and were re-uploaded every tick (1.30 ms median, twice the sheets' cost). Sheets are painted every tick, so they stay active and never churn.
- **Memory:** a sheet is about 305 KB at 32 px and 2.7 MB at 96 px (measured). Up to 8 sheets are in use at once (while 8 play, about 3 MB for reactions or 22 MB for jumbo emoji); the LRU keeps others cached in one emoji share of 32 MiB (and 384 pictures) for all sizes, inside the app's 80 MiB picture cache (K22's), so replaying a recent emoji needs no new raster. Stills are one cell each (about 5 KB at 36 px).
- **Not GPUI's `img()`:** it decodes Noto's 512 px files at full size (62 MB each, measured) and re-renders its view at the display's rate (60–120 Hz), not 30.

#### 8.8.7 What the kit builds (K20)

The spike's write-up, [docs/design/spikes/r1-animated-emoji.md](design/spikes/r1-animated-emoji.md), has the measured details. K20 follows its "What the kit must build" list with this section's policy, which replaces three of its points: the static path (its item 4) is the OS emoji font for text and `Noto-COLRv1.ttf` glyphs drawn with `vello_cpu` for stills (rest frames where an emoji can play), not the Noto Color Emoji font; composer suggestions are stills and never animate; and `PlayMode` has no `Loop(n)` (hover loops are bounded by `emoji-hover-max`, keyboard focus plays once).

1. **The asset build** (Python, `docs/design/kit_emoji.py`, run once and committed with the pinned sources of §8.8.1; `--check` proves the committed folder offline): fetch the Lottie files (the 874 of §8.8.1) once into a committed, gzipped snapshot with its manifest (URL, fetch date and SHA-256 for each) and the licence statement; keep `Noto-COLRv1.ttf`; trim the picker data and CLDR names into one compact table (sequence → group, order, name, keywords, shortcodes, emoticons, tone variants, animation index), failing if a sequence has no glyph in the pinned font; pick each animation's rest frame (a kit tool, `client/ui-kit/src/emoji/raster/rest_tool.rs`, since it needs the rasteriser; it writes `rest.tsv`); print the counts per group (§8.8.3, §8.8.4); write the four notices, with any copyright or credit lines the sources carry.
2. **`EmojiAssets`:** rasterise on the background executor with `velato` (no default features) and `vello_cpu` (features chosen explicitly, `text` for the stills) into one sheet per emoji and device size, with a 1–2 px gutter per cell and the BGRA swap. In-flight dedupe, an LRU budget of the 32 MiB emoji share of §8.8.6, `window.drop_image` on eviction, at most 2 new sheets uploaded a frame, and a cap on new stills a frame. Stills come from the same rasteriser.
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
- **Structure variants.** A few components are drawn in a different structure by an identity's D0 page, not only with other values. Each is a named variant: the part picks one choice (its §4 or §7, and §0 lists every identity's), the kit switches on it, and screens read the choice, never the identity.

| Variant | Choice | What it draws | Where |
|---|---|---|---|
| `message-time` | `trail` | The time after the author's name, `space-2` after it on the same baseline | 9.6 Message row |
| `message-time` | `lead` | The time first in the name line, in a column `size-time-lead` wide, then the name | 9.6 Message row |
| `day-divider` | `chip` | The label centred between two rules, in a `corner-pill` chip | 9.6 Day divider |
| `day-divider` | `plain` | The label at the start of the line with no chip, then one rule to the end, `space-2` after it | 9.6 Day divider |
| `presence-shape` | `round` | Filled circle, crescent, circle with a bar, hollow ring | 9.7 Presence |
| `presence-shape` | `square` | Filled square, a square with its top-left half cut away, square with a bar, hollow square; corners `corner-presence` | 9.7 Presence |
| `workspace-hint` | `none` | The workspace name alone | 9.4 Sidebar |
| `workspace-hint` | `shortcut` | The quick switcher's shortcut as a key cap (9.7) after the workspace name, `space-2` after it | 9.4 Sidebar |
| `typing-dots` | `wave` | The opacity wave of §7.3 row 38 | 9.6 Typing indicator |
| `typing-dots` | `step` | One dot lit at a time, stepping with no easing: three steps per `duration-loop` | 9.6 Typing indicator |
| `bell` | `swing` | The decaying swing of §8.6 | 8.6 Micro-animations |
| `bell` | `tick` | Three equal ticks of `icon-swing` (one way, back, the first way again), then rest, linear, over `duration-swing` | 8.6 Micro-animations |

- **Every component** joins the kit with a Gallery page (every state, in all four themes, at both densities), an accessibility test, shots and a registry entry (kit rule 2).

### 9.1 Actions (K12)

#### Button

| Part | Tokens |
|---|---|
| Box | Height `size-control` (Default) or `size-control-sm` (Small). Side padding `space-button-x` (Default) or `space-3` (Small). `radius-button`. A `line-edge` edge in every style, so a style change never changes the size |
| Label | `body` at its button weight (§3.2). Never truncates or wraps: the button sizes to its label |
| Icon (optional, before or after the label) | `size-icon-md`, `space-2` from the label, in the label's colour |
| Spinner (loading) | `loader` at `size-icon-md`, centred where the label was |

| Style | Fill | Edge | Label and icon | Shadow | Hover | Pressed | Use |
|---|---|---|---|---|---|---|---|
| **Primary** | `accent-solid` | `accent-solid` | `text-on-accent` | `shadow-button` | Fill and edge `accent-solid-hover` | As hover; `shadow-pressed` | The one main action of a screen, dialog or card. At most one per view |
| **Secondary** | `bg-raised` | `border-strong` | `text-primary` | `shadow-button` | `bg-hover` layer | `bg-pressed` layer; `shadow-pressed` | Every other action beside a primary, and actions that stand alone in content: the quiet raised button |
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
| Box | Square: `size-icon-button` (headers, panes, toasts, dialogs), `size-control-sm` (composer tools), `size-tool` (floating and selection toolbars). `radius-icon-button`. No fill or edge at rest |
| Icon | `size-icon-control` in `size-icon-button` and `size-control-sm` boxes; `size-icon-md` in `size-tool` boxes. `text-secondary` at rest, `text-primary` on hover (§8.3) |
| Tooltip | Always: the button's name and its shortcut (9.9) |

- **Toggle on** (the open pane's button, pinned, saved): fill `bg-selected`, icon `accent-text`, in the fill weight where §8.1 allows (`pin` and `bookmark`, the active set).
- **Send** is the one filled icon button: a primary button (fill `accent-solid`, icon `text-on-accent`, `shadow-button`), at `size-send`, `radius-send` (square, or round where the part's `radius-send` is `radius-full`), `send` at `size-icon-send`.

Elevation: none (send: `shadow-button`). Density: the box, `size-icon-control`, `size-send` and `size-icon-send` are **D**. Motion: rows 39–41; §8.6 `send`, `bell`, `copy`, `pin` and `bookmark`. Icons: per use.

#### Link

| Part | Tokens |
|---|---|
| Text | The surrounding type role. **Accent link:** `accent-text`. **Plain link** (an author's name, a reply quote, a thread summary's time): the surrounding text colour |
| Underline | `line-text` in the link's colour (§4). Links inside message text and paragraphs are always underlined, so they never rely on colour alone (WCAG 1.4.1). Links that stand alone (a "View full profile" line) and plain links (an author's name, a reply quote, a thread summary) underline on hover and while pressed, and at rest too while **Underline links** is on (§11.1) |
| External mark | `external-link` at `size-icon-sm` after the text, when the link opens the browser |
| Focus gutter | `space-1` of padding round the text, given back by a negative margin, so `ring-focus` never touches the glyphs (v1, as built) |

Pressed: a `bg-pressed` layer behind the text, `radius-xs`. No visited colour. Elevation: none. Density: none. Motion: rows 39–41. Icons: `external-link`.

#### Hover toolbar (on a message) and floating toolbar

| Part | Tokens |
|---|---|
| Surface | `bg-raised`, `border-strong` at `line-strong`, `radius-lg`, `shadow-2`, padding `space-0-5` |
| Tools | Icon buttons at `size-tool`, `space-0-5` apart, `radius-icon-button`, icons `size-icon-md` in `text-muted` |
| Place (hover toolbar) | Over the message plate's top edge, its top `space-3` above it (the sample's), its right edge `space-4` in from the plate's right edge; it blocks the pointer from what is under it and lets the wheel through (§9.6) |

- **Hover toolbar tools,** in order: `add-reaction`, `reply`, `threads`, `pencil` (your own messages), `dots` (more).
- It appears at once when the row is hovered or is the keyboard's place (§7 row 39: hover is instant), and goes at once.
- Its tools are not Tab stops: the keyboard uses the message's shortcuts (+ react, R reply, T thread, E edit, Enter for the actions menu), which their tooltips name (v1, as built).
- **A floating toolbar** (one that isn't a hover toolbar) is one Tab stop with roving focus: ← → move between its tools, and Home and End jump to the first and last. A disabled tool stays reachable by the arrows so it can be read, but does nothing, as in menus and tabs (§10.3) and the WAI-ARIA toolbar pattern.

Elevation: level 2. Density: none (`size-tool` is fixed). Motion: rows 39–41. Icons: `add-reaction`, `reply`, `threads`, `pencil`, `dots`.

#### Action bar

The foot of a pane, page or sheet: a `line-divider` rule in `border-subtle` above, padding `space-3` × `space-4`, optional text on the left (`small`, `text-muted`), then buttons right-aligned `space-2` apart. It wraps when narrow. A page with one (workspace members) keeps its title and search at the top, its list filling the height between and scrolling, and the bar pinned at the foot naming who or what its buttons act on ("Choose someone to see what you can do." until then); a change from the bar that fails says why just above it. Elevation: none. Motion: none.

### 9.2 Choices (K13; select K15; slider and colour picker K21)

#### Checkbox

| Part | Tokens |
|---|---|
| Box | `size-check`, `radius-xs`, `border-control` at `line-control`, fill `bg-sunken` |
| Checked | Fill and edge `accent-solid`; `check` at `size-icon-xs` in `text-on-accent` |
| Mixed | As checked, with `minus` instead of `check` ("select all" over a partly chosen list; a click turns everything on) |
| Label | `body`, `text-primary`, `space-2` after the box; part of the target. The row is at least 24 tall |
| Hint or error under it | Lined up with the label: indent `size-check` + `space-2` (§5) |

Hover: an unchecked box's `bg-sunken` is replaced by `bg-hover` laid on the surface (contrast decides, §10.3); a checked one turns `accent-solid-hover`. Pressed is as hover. Elevation: none. Density: `size-check` is **D**. Motion: row 43; §8.6 `check`. Icons: `check`, `minus`.

#### Radio group

| Part | Tokens |
|---|---|
| Circle | `size-check`, `radius-full`, `border-control` at `line-control`, fill `bg-sunken` |
| Chosen | Fill and edge `accent-solid`; a centred dot of `size-dot` in `text-on-accent` |
| Label | As the checkbox's |
| Group | Options `space-2` apart in a column, or `space-4` apart in a row; the group's label in `small` above, `space-1-5` from the first option |

Hover and pressed as the checkbox. One Tab stop; arrow keys move and choose, wrapping (§11.2). Elevation: none. Density: `size-check` is **D**. Motion: row 43 (the dot grows like the check). Icons: none (the dot is drawn by the kit).

#### Switch

| Part | Tokens |
|---|---|
| Track | `size-switch` (36 × 22), `radius-full`, a `line-control` edge |
| Knob | 16 px, 3 px inside the track, `radius-full` (§4) |
| Off | Track `bg-sunken` with a `border-control` edge; knob `border-control` |
| On | Track and edge `accent-solid`; knob `text-on-accent` |
| Label | In a setting row, on the left with the switch at the row's end; elsewhere `body` after the switch, `space-2` apart |

Hover: an off track's `bg-sunken` is replaced by `bg-hover` laid on the surface (contrast decides, §10.3); an on track turns `accent-solid-hover`. Pressed is as hover. A switch is only for a setting that applies at once; anything that waits for a Save is a checkbox. Elevation: none. Density: none (`size-switch` is fixed). Motion: row 42. Icons: none.

#### Segmented control

| Part | Tokens |
|---|---|
| Track | Height `size-control`, fill `bg-control`, `radius-md`, inset `space-0-5` |
| Option | Equal widths, the track's height less the insets, `radius-sm`, padding `space-3`. Label `body` at its button weight in `text-secondary`; optional icon `size-icon-md` before it, `space-2` apart |
| Chosen | A `bg-raised` plate under the option with `shadow-button`; label `text-primary` |

Hover on an unchosen option: the `bg-hover` layer. It is a radio group to assistive technology. Used for mode (`sun`, `moon`, `device-desktop`), contrast, density and text size; the identity picker is a set of choice cards (9.8) (five steps, 90–130 %). Elevation: the plate at `shadow-button`. Density: `size-control` is **D**. Motion: row 44 (the plate moves to the chosen option, `spring-snug`). Icons: per option.

#### Tabs

| Part | Tokens |
|---|---|
| Bar | Height `size-tab`, a `line-divider` rule in `border-subtle` along its bottom across the whole width |
| Tab | Padding `space-3`, tabs `space-1` apart. Label `body` at its button weight: `text-secondary`, `text-primary` when selected. Optional icon `size-icon-md` or count (`caption` at its count weight, tabular) |
| Selected bar | A `line-selected` bar in `accent-solid` along the selected tab's bottom edge, as wide as the tab less its padding |

Every tab has the same weight, so selecting one never shifts the others; colour and the bar carry the choice. Hover: label `text-primary` and the `bg-hover` layer (`radius-sm`). Pressed: the `bg-pressed` layer; the selected tab keeps `bg-hover`, where its bar keeps 3:1 (contrast decides, §10.3). One Tab stop; ← → move and select (§11.2). Elevation: none. Density: none (`size-tab` is fixed). Motion: row 44. Icons: per tab.

#### Select

| Part | Tokens |
|---|---|
| Trigger | A secondary button (9.1): height `size-control`, `bg-raised`, `border-strong` at `line-strong`, `shadow-button`, `radius-button`, padding `space-3` |
| Value | `body` (its plain weight: it is data, not an action), `text-primary`, left-aligned, truncates; placeholder `text-muted` |
| Chevron | `chevron` at `size-icon-md`, `text-muted`, at the end, `space-2` from the value |
| List | A menu (9.9) under the trigger, at least as wide as it, the current choice marked with `check` |

Named "Label: value" for screen readers. While its list is open, focus is on the list (a list box) rather than the trigger: GPUI 0.3.16 announces an active descendant only under the focused node, and the list is drawn outside the trigger; it goes back to the trigger on close. Elevation: `shadow-button`; the list level 3. Density: `size-control` is **D**. Motion: row 10. Icons: `chevron`, `check`.

#### Slider (borrowed, later)

No v2 screen needs a slider yet: text size is a segmented control. The first is a later call-volume setting.

| Part | Tokens |
|---|---|
| Track | `size-progress` tall, `radius-full`, `bg-control`; the filled part `accent-solid` |
| Thumb | `size-check` round, `bg-raised`, `border-control` at `line-control`, `shadow-button` |
| Row | Height `size-control`; the value after the track in `caption` (tabular), `text-muted` |

**Wrapper sets:** the colours and sizes above from our theme; `ring-focus` on the thumb; the accessible name and value text ("Volume, 60 %"); keys ← → one step, Page Up and Page Down ten, Home and End the ends; no animation (the thumb follows the pointer and the keys at once). Elevation: the thumb at `shadow-button`. Density: `size-control` and `size-check` are **D**. Motion: none.

#### Swatch and colour picker

A swatch is a 20-px colour disc (`size-icon-lg`) centred in a round 28-px target (`size-tool`). The chosen one has a `line-swatch` ring in `text-primary` outside the disc and a `check` at `size-icon-xs` in `text-on-avatar` on it. A row of swatches is a radio group; each is named by its colour ("Moss"). The colours offered for roles are the first six person hues, `avatar-1` to `avatar-6` (role colours, slice 10.1); a person's own colour (Settings → Profile) is a select of all sixteen, in hue order (G39). A full colour picker (gpui-base's, copied) replaces the row only if a later slice needs custom colours; **Wrapper sets:** the same six colours as its presets, our popover surface (9.9) and `ring-focus`. Motion: row 43. Icons: `check`.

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
| Box | Height `size-control`, `bg-sunken`, `border-control` at `line-control`, `radius-sm`, padding `space-3` |
| Text | `body`, `text-primary`; placeholder `text-muted`; numbers in tabular figures when the field holds a number or a time |
| Caret and selection | A `line-caret` caret in `text-primary`; selection `text-selection` (when the field loses focus: `bg-control`) |
| Leading icon (optional) | `size-icon-md`, `text-muted`, `space-2` before the text |
| Trailing (optional) | A clear `x` (an icon button with a 24 × 24 hit area), a unit in `small` `text-muted`, or for secret fields a show or hide toggle (`eye`, `eye-off`) |
| Multi-line | Grows from three lines to its cap, then scrolls inside, keeping the caret in view |

- **Search field:** a text field with a leading `search` icon. When a search has waited on the server longer than `delay-pending`, the icon sways (§8.6 `search`) and "Searching…" goes to the field's live region; it stops when results arrive. It sways in the search overlay, the member list's filter, the DM list's filter, the new-DM picker, the admin members search and the invite dialog's people search (which asks after `delay-search`, Enter at once, shows "Still looking…" under the field once it sways, and says it then in place of "Searching…" (owner answer D14); a quicker search shows no line, and whose ↓ goes into its results). Fields that filter only what is already loaded (the emoji picker, the quick switcher's first results) never sway. Esc clears the field, and a second Esc closes what it is in.
- **Copy field:** a read-only text field (§10) holding something to copy (an invite link, a code), followed `space-2` later by a Small secondary button "Copy" with `copy`, which swaps to `check` in `success-text` (§8.6 `copy`) and says "Copied" to the live region. Codes use the `code` role. The button may name what it copies (the invites page's says "Copy link", and its live region "Link copied"). Workspace settings' invites page shows a new invite's link in one, under "Invite ABCD-EFGH-JKMN is ready" (a group heard as "Invite ABCD-EFGH-JKMN created"), focus on its Copy link; the panel goes when the form opens again, when that invite is revoked, or when a refetch no longer lists it; "Create invite" there opens a short form (Expires after, Max uses, starting at the workspace kind's defaults; Cancel, Create) above the list.
- **Rules checklist:** under a field, a list of `small` lines `space-1` apart, each with `check` in `success-text` (met) or `minus` in `text-muted` (not met yet) at `size-icon-sm`, `space-1-5` before the text; it ticks as people type and reads "6 to 8 digits: met" (v1, as built). Used by the username step.

Elevation: none (level 0, sunken). Density: `size-control` is **D**. Motion: rows 39–41; §8.6 `search`, `copy`. Icons: `search`, `x`, `eye`, `eye-off`, `copy`, `check`, `minus`, `alert-circle`.

#### Field trigger

A button drawn as a field, which opens the real one (the search overlay, the quick switcher):

| Part | Tokens |
|---|---|
| Box | `bg-sunken`, `border-subtle` at `line-edge`, `radius-sm`, padding `space-2-5`. Height `size-row-nav` in the sidebar, `size-control-sm` in the title bar (centred, up to `size-field-max` wide), `size-control` in pages |
| Content | `search` at `size-icon-md` in `text-muted`, `space-2` before the placeholder ("Search", `label`, `text-muted`); a key cap at the end ("⌘F", 9.7) |

Hover: edge `border-strong`. Elevation: none. Density: the heights are **D**. Motion: rows 39–41. Icons: `search`.

#### Composer

| Part | Tokens |
|---|---|
| Frame | `bg-raised`, `border-control` at `line-control`, `radius-composer`, `shadow-composer`. In the pane's reading column (§5: its sides line up with the message plates'), `space-composer-edge` from the pane's bottom. Grows with its text to 40 % of the pane (30 % in short windows, §5.1), then scrolls inside |
| Context bar (reply and edit modes) | At the frame's top: `reply` or `pencil` at `size-icon-sm` in `text-muted`; "Replying to **Aiko Tanaka**" or "Editing message" in `small`, `text-secondary` (the name `text-primary`); an `x` icon button (`size-tool`) at the end. Padding `space-1-5` × `space-3`; a `line-divider` rule in `border-subtle` under it |
| Attachment tray | Upload tiles (below) in a wrapping row, `space-2` apart, padding `space-2` × `space-3`, between the context bar and the field. Grows to two thirds of the frame's share of the pane, never less than one tile, then scrolls inside (its bar `space-1` further in, clear of the frame's corner); the tile the keyboard is on comes into sight |
| Field | The rich editor (below). Padding `space-composer-field`: more above than below, so the text sits close to its tool row, as every D0 page draws it. Text `body` in both densities (only message text in the list changes size, §6). Placeholder "Message #design" in `text-muted` |
| Tool row | Padding `space-1` above, `space-1-5` at the sides and below. Icon buttons at `size-control-sm`, `space-0-5` apart: `plus` (the Add menu, below); a `line-divider` divider in `border-subtle` `size-icon-md` tall with `space-1` either side; `at`, `smile` (the emoji picker opens over it), `paperclip`. Then status text, then send at the end |
| Status text | `caption`, `text-muted`, with an icon at `size-icon-sm`. **Slow mode:** `hourglass` and the countdown ("12 s", tabular). **Offline:** `cloud-off` and "Will send when you're back online" |
| Send | The send icon button (9.1). Disabled while the field is empty or slow mode counts down. In edit mode it becomes a Small primary button "Save" with `check`; Esc cancels. Only a message with files can be saved without words |
| Line over the frame | Why Enter was refused, as an inline error (9.8); or, in `small` `text-secondary`, "Scheduling…", then "Scheduled for" with the day and time. `space-2` above the frame; it goes at the next change |
| Dropping files | While files from another app are over the pane, a card covers it, `space-2` in from its edges, at `radius-lg`: `accent-subtle` with an `accent-text` edge at `line-strong`, `paperclip` and "Drop to attach to #design" in `label`. Where files can't go: `bg-sunken`, `border-subtle`, `eye` and why, in `text-muted` ("You can read #deploys but not post.", "Agree to the rules before you add files."); letting go there does nothing |

- **Focus:** `ring-focus` and the edge turns `focus-ring`; the shadow stays `shadow-composer` (no glow in any identity).
- **Read-only** (you may read the channel but not post): the frame is replaced by a strip with the same edge distances and radius: `bg-sunken`, `border-subtle` at `line-edge`, no shadow, `eye` at `size-icon-md` and "You can read #deploys but not post." in `small`, `text-muted`. It is text, not a Tab stop; F6 rests on it, with `ring-focus` round the strip, and it is read out.
- **Add** (`plus`): a menu (9.9) with "Attach files…" (`paperclip`) and "Schedule message" (`clock`), whose submenu is "In an hour", "Tomorrow at 09:00" and "Choose a time…" (`calendar`; a dialog with a date and a time, side by side, one over the other in a compact window, from a minute to 120 days ahead). A scheduled message is words alone: with files, in a reply, an edit or a new post, with nothing written, or offline, the item is disabled and says why ("A message with files can't be scheduled."). The words stay in the field until the server has them; Enter doesn't send them meanwhile. A refusal keeps them and says why.
- **Files:** from `paperclip`, dropped anywhere on the pane (a thread's or a new post's panel too), or pasted (a copied picture becomes "Pasted picture.png"). They go in the order given, up to 10 a message; a folder, a file that can't be read, one too large and those past the tenth are left out and named over the frame. Text is pasted as text when the clipboard has both. Files still being looked at as a thread's panel closes go in all the same, and wait in its tray for the next time it opens.
- **Drafts:** each conversation keeps its text and the message it replies to. A change is kept on this device within a second, however long the typing goes on, and goes to the server at the first pause while connected, so quitting, a crash or being offline loses no more than that second. The version changed last wins, an emptied one (its message sent) included: each time the app connects, what the server doesn't have yet is compared with the server's before anything is sent. The open conversation's draft is asked for again then, and as you open them the others', so what another device did while this one slept shows. What you type without having seen a newer draft (over an old one still in the field, or before the server has answered) goes after it on a line of its own: neither is lost while the conversation's composer stays open. A draft typed over an older one and kept from an earlier run (quit offline, say) doesn't know that yet: where it is the newer, it replaces the other device's instead (worklist S43). Whose clock decides: a change not on the server counts from when it was typed, by this computer's clock, and one on the server from when the server took it, by the server's; no offset between them is known, so a computer whose clock is wrong is wrong by as much here. A draft too long to sync stays on this device and says so once. Signing out removes them.
- **↑ in the empty field** edits your last message; while that message is still on its way, was refused or waits for review it says so instead ("Your last message is still sending. Edit it once it's sent."), never editing an older one.

Elevation: level 2 (`shadow-composer`). Density: `space-composer-edge`, `space-composer-field`, `size-control-sm`, `size-icon-control`, `size-send` and `size-icon-send` are **D**. Motion: row 24 (the draft clears at once); §8.6 `send`; rows 25–29 belong to the new message. Icons: `plus`, `at`, `smile`, `paperclip`, `send`, `reply`, `pencil`, `x`, `hourglass`, `cloud-off`, `check`, `eye`.

#### Upload tile (in the composer)

| Part | Tokens |
|---|---|
| Tile | `bg-sunken`, `border-subtle` at `line-edge`, `radius-md`, padding `space-2`, `space-2` between its parts |
| Preview | An icon tile (9.7) at `size-control-sm`: `file` or `photo` in `info-text` on `info-bg`; or the image itself, `radius-sm` |
| Name and size | Name in `small`, `text-primary`, middle-truncated (§3.5). Under it "1.2 of 4.8 MB" or "PDF · 2.4 MB" in `caption`, `text-muted` (tabular) |
| Progress | A progress bar (9.8) along the tile's bottom, inset `space-2`, while uploading; its fill `accent-text` on this sunken ground (§10.3) |
| Remove | An `x` icon button (`size-tool`): cancels an upload or removes the file |
| Failed | `alert-circle` and "Couldn't upload. Try again." in `caption`, `danger-text`; the bar's fill `danger-solid`; "Try again" is a link, which keeps `bg-hover` pressed (§10.3) |

Elevation: none. Density: `size-control-sm` is **D**. Motion: row 46. Icons: `file`, `photo`, `x`, `alert-circle`.

#### Rich text (the editor, and message bodies)

The same rendering in the composer, an edited message and message bodies in the list (9.6). No markdown markers are shown.

| Part | Tokens |
|---|---|
| Bold, italic | The text face's bold; its italic (§3.2, the part's §3) |
| Strikethrough | A `line-text` line through the text, in the text's colour |
| Inline code | The code face at the `code` role's size (§3.2), `code-inline-text` on `code-inline-bg`, `radius-xs`, padding `space-1` at the sides. Inline code has its own pair, apart from the block's `code-text` on `code-bg` (9.6), so an identity can put blocks on a dark card and keep inline code a light chip in running text |
| Link | `accent-text`, always underlined |
| Mention | A pill: `mention-pill-text` on `mention-pill-bg`, `radius-mention`, padding `space-1` at the sides, the surrounding role at its mention weight (§3.2). It is one atomic piece while editing. Channel links (`#design`) use the same pill |
| Spoiler | Hidden text on a `bg-pressed` fill (its words drawn in the fill's colour), `radius-xs`, until shown; the author always reads it. A click on its words shows it and another hides it; from the keyboard each has a Tab stop of its own beside the text, like a link's, named "Show spoiler" while hidden (its words aren't heard: the line is heard with "(spoiler)" in their place) and "Hide spoiler, …" with its words once shown, Enter or Space toggling it, with `ring-focus` round its words while the stop is focused. A link inside a hidden spoiler is pressed only once it shows. Shown stays shown while the message is on screen |
| Lists | Markers in `text-secondary` in a `space-6` gutter per level (• ◦ ▪; numbers count per level, tabular) |
| Quote | A `line-quote` bar in `border-strong`, text inset `space-3-5`, in `text-secondary` |
| Code block | As 9.6's code block |
| Input method | Text being composed is underlined (`line-text`, `text-primary`) |
| Emoji | In text, a glyph of the OS emoji font at the role's size, on its baseline, never taller than the line (§3.1). A message that is only emoji is jumbo (9.6, §8.8.2) |

#### Pickers in the editor

The `/` menu, the mention picker and emoji autocomplete are menus (9.9) anchored at the caret and opening above the composer. Mention rows: `size-avatar-20`, the name in `label`, the username in `small` `text-muted`; a role, @here and @channel have an `@` in the avatar's place, and "12 members", "Everyone online in this channel" or "Everyone in this channel" for the second line. Emoji rows (after `:` and two characters, §8.8.4): the emoji at `size-emoji-menu` (still), its shortcode in `label`, its name in `small` `text-muted`. Command rows: an icon, the command in `label`, its description in `small` `text-muted`. Group headings in `caption`, `text-muted`. Motion: row 10. Icons: per command; `at`, `smile`.

- **Who `@` lists** (up to 8): first who writes here, then the workspace's other members, found by the server as you type; the start of a name or username before its middle, then its letters in order; a nickname and the name it stands for both count. In a DM, the people in it and no one else. Roles you may mention; @here and @channel only where you may use them, after the names that start with what is typed. While members are looked for, whoever is known here is listed already. With no one to list it says "Searching members…", "No one seen here matches. You're offline." or "Couldn't search members.", heard as the field's description. The server is asked at a pause in the typing (`delay-search`), one search at a time, and not again for a few seconds after one fails. Moving the caret within a name asks for what is before it, as typing does. While a search for what is typed is on its way (for 5 s at most), or about to go, and no one is listed, Enter and Tab wait: they never send the message with a half-typed name. Once the answer is that no one matches, or the search fails or can't be made (offline), Enter sends as usual; Esc closes the list at any time.
- **Keys:** ↑ ↓ move, Enter or Tab picks, Esc closes the list alone (a reply or an edit stays). With nothing listed, they do what they always do.
- **An input method** composing a word keeps Enter, Tab, Esc and the arrows: nothing is sent, picked, closed or left halfway through a Japanese or Chinese word, and no list opens until the word is done.

#### Selection toolbar

| Part | Tokens |
|---|---|
| Surface | `bg-overlay`, `border-strong` at `line-strong`, `radius-lg`, `shadow-3`, padding `space-1` |
| Tools | `size-tool` buttons, `space-0-5` apart, `radius-icon-button`; glyphs drawn in their own style (**B**, *I*, ~~S~~, `mono`) and `link` for a link. A format that is on: `bg-selected` and `accent-text` |
| Place | `space-1` above the selection, below it when there is no room |

Reachable by keyboard as v1 built it (K8b). Elevation: level 3. Motion: row 10, fade only (it doesn't move). Icons: `link`.

#### Block handle

⠿ (a character, not an icon) in `small`, `text-muted`, in a `space-6` gutter left of the rich editor's text, one line tall. `bg-hover` on hover and an open-hand cursor. While dragging, a `line-selected` drop line in `accent-solid` shows where the block lands (§4). Blocks also move by keyboard (v1, as built). Motion: rows 64–67.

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
| Today | `line-edge` ring in `accent-border`, day in `accent-text` |
| Chosen | `accent-solid` with `text-on-accent` |
| Unavailable | `text-disabled` |
| Time field | Hour and minute segments in a text field, `body`, tabular; disabled while what it belongs to is off (§4) |

Hover: `bg-hover` on a day. **Wrapper sets:** the colours, radii, sizes and fonts above from our theme; our popover placement, `Presence` and focus return (K6); `ring-focus` on the focused day; the first weekday and formats from the locale; accessible names ("Choose a date, 12 December 2026") and the grid's arrow, Page and Home/End keys; no animation except the popup's (a month change is instant). Used by the DND schedule, member timeouts, consent expiry, legal holds, eDiscovery ranges and, later, scheduled messages. Elevation: level 3. Density: `size-control` and `size-row-menu` are **D**. Motion: row 9. Icons: `calendar`, `chevron-left`, `chevron-right`.

### 9.4 Rows and lists (K17; table K21)

#### List item

One component for every row of a list, list box, tree or navigation (v1's `list_item`), in four kinds:

| Kind | Height | Padding at the sides | Leading | Text | Radius | Used by |
|---|---|---|---|---|---|---|
| **Nav** | `size-row-nav` | `space-row-x` | Icon `size-icon-md`, or avatar `size-avatar-row`; `space-row-icon` to the text | `label` | `radius-row` | The sidebar, settings navigation, the sidebar's shortcuts |
| **Menu** | `size-row-menu` | `space-row-x` | Icon `size-icon-md`; `space-row-icon` to the text | `label` | `radius-row` | Menus, list boxes, pickers |
| **Line** | `size-row-line` | `space-row-x` | Avatar `size-avatar-row` or icon `size-icon-md`; `space-row-icon` to the text | `label`, then optional detail in `small` `text-muted` on the same line | `radius-row` | Members, people, the DM list, search's people results, the quick switcher, the server picker |
| **Tall** | Its content, with `space-2` above and below | `space-3` | Avatar `size-avatar-32` or an icon tile (9.7) | `label` over `small` `text-muted`, at most two lines | `radius-md` | The inbox, the threads inbox, sessions, agent activity, approvals |

| Part | Tokens |
|---|---|
| End slot | A count badge, unread dot, `bell-off`, a time (`caption`, `text-muted`) or row actions (icon buttons, shown on hover and when the row has focus). Right-aligned, so a weight change in the label never moves it |
| Member rows (workspace settings) | Line rows: the avatar, the name with "@username" as its detail, then in the end slot the roles held as tags (most senior first; "Member" with none), "Owner" and "You" tags, and "Timed out until 15:00" as a warning status. Each role tag starts with the role's colour dot (9.7). The row's name says all of it, so the marks are decorative. Line rows, not v1's two-line rows: the list is one Tab stop; ↓ from the search moves into it; ↑ ↓, Home, End and Page Up and Page Down (by the rows in view) choose a member, and the action bar under the list follows; Enter goes to that member's Roles button. In the Roles menu a role at or above your own is disabled and says "Only roles below your own can be given or taken." While a new search runs, the last results stay; with no match: "Nobody by that name", "Try a username, or part of a name." After a kick or ban, "Priya Raman was kicked." (or "was banned.") is said politely, the next member (the last, when it was the last) is chosen and the list takes focus |
| Gaps | Nav rows `space-row-gap` apart; menu, line and tall rows touch |
| Text colour | Nav rows rest in `text-secondary`; the others in `text-primary`. Icons take their text's colour (§8.3) |

Row states (§10): hover `bg-hover` (nav text turns `text-primary`); pressed `bg-pressed`; selected `bg-selected` with `text-primary` (a nav row also has a `line-row-ring` ring in `accent-border` inside it, where the identity has one); **current** (the keyboard's row while focus stays in a field, as in a list box or the quick switcher) `bg-hover`; nav rows only: unread `text-primary` at `label`'s unread weight and selected at its selected weight (§3.2), dimmed (muted channels, offline people) `text-muted`. Selected and current are separate states and never look alike (v1, as built). Elevation: none. Density: the heights, `space-row-x`, `space-row-icon`, `space-row-gap` and `size-avatar-row` are **D**. Motion: rows 39–41, 47–49, 64–67. Icons: per row.

**Compact sidebar rows.** Compact density keeps `label` in a `size-row-nav` row; every part's §6 values centre the text, a `size-icon-md` icon, a `size-avatar-row` avatar and a `size-badge` badge on whole pixels, and a larger text size grows the row (rows have minimum heights, §4). No compact text role is needed.

#### Section header

| Part | Tokens |
|---|---|
| Row | `size-row-section` tall, as every D0 page draws it: `caption`'s line, centred, with at least `space-0-5` above and below (every part's `caption` line height fits; checked), padding `space-row-x`, `space-section` above it, `space-0-5` below. The header's hit area is 24 tall, centred on the row, so it reaches into the space above and below and the target stays 24 (§4) |
| Chevron | `chevron` at `size-icon-xs`, turned to `icon-turn` while collapsed (§8.6); `space-1` before the label |
| Label | `caption` at its category weight, `text-muted`; on hover the label and chevron turn `text-secondary` |
| Add (optional) | A `plus` icon button at `size-icon-sm` with a 24 × 24 hit area at the end, shown on hover and focus ("Create a channel in Product") |

The header is a button with an expanded state; collapsed categories are saved (and synced). A **group label** (the member list's "Admins, 3") is the same row with no chevron and no button. Elevation: none. Density: `space-row-x` and `space-section` are **D**. Motion: row 45; §8.6 `chevron`. Icons: `chevron`, `plus`.

#### Side navigation (settings)

A column `layout-sidebar` wide on `bg-sidebar`, with a `line-divider` edge in `border-subtle` on its right and padding `space-sidebar-inset`: a "Back" nav row first (`chevron-left`, Esc), then nav rows under group labels. The selected page is a selected nav row. It narrows with the window so the page keeps its room: the smallest width the sidebar may take (§5) in a medium window, and in a compact one only its icons, `layout-rail` wide: the kit's nav row in its icon-only mode, the icon centred in the row (each page's name in its tooltip and heard as before; the group labels, the title and Back's key cap go). Under Back and the title, the pages scroll in a short window (with the scrollbar of 9.5). Elevation: none. Density: as nav rows. Icons: `chevron-left`, and an icon per page (Profile `user`, Sessions and devices `device-desktop`, Security activity `shield`, Privacy `lock`, Notifications `bell`, Appearance `sun`, Accessibility `accessible`, Keybindings `keyboard`, About `info-circle`, as built in S17; the three beyond the first list, Security activity, Privacy and About, stay open for the owner, F-S17 (7); admin: `settings`, `shield`, `lock`, `users`, `mail`, `ban`, `history`, `clock`, `download`, `plug`, `robot`).

#### Setting row

| Part | Tokens |
|---|---|
| Row | Padding `space-3` × `space-4`, at least `size-control` tall inside; rows in a panel (9.8) are split by `line-divider` rules in `border-subtle`. A panel of setting rows adds no padding of its own: each row pads itself, so the rules run the panel's full width |
| Text | The setting's name in `body`, `text-primary`; a line about it under it in `small`, `text-muted` |
| Control | At the row's end (a switch, select, segmented control or button), top-aligned with the name's line. In the label-column layouts of §5 the text takes the label column; in compact windows the control drops under the text, and a field's label goes above it, both the row's full width |
| Locked | When a policy or a role decides it: the control disabled, then `lock` at `size-icon-sm` and "Set by your admin" in `small`, `text-muted` |
| Error | A text field's error shows under the field, as a form field's does (9.3), announced as it appears, and goes as the text is fixed |
| Group | Several controls as one (the workspace icon: its preview, its colour and its picture's buttons), in the label-column layout; each control is disabled by what owns it |

Elevation: none (inside a level-1 panel). Density: `size-control` is **D**. Icons: `lock`.

**Workspace settings' Overview** (the sample's): the details (a one-line name, a description over several lines, "What is this workspace for?" while empty, the icon, the default channel) and, for a community, its Discover listing (who can join, category, language: the owner's alone, disabled with the contract's words for others) are saved together. Save is disabled with nothing changed ("Nothing has changed yet."); an empty name says "Give the workspace a name." under the field and nothing goes; once the server has it, "Changes saved." is said beside Save until the next change. The **workspace icon** is a 64-px preview of the icon as everyone sees it (its picture, or its initials on its colour), its colour (Default, the colour its ID picks, or one of eight: Grey, `bg-control` with initials in `text-secondary`; the accent hue; the six people hues, each named in the identity's words), and Upload picture: the picture is made square on the device (its centre, at most 512 px, a PNG under 512 KiB; pictures past 8192 px a side are refused before they are decoded) and put to use once uploaded, its percent shown as a progress bar while it goes; "Picture set." is said once the workspace shows it, and if the server won't use it, why, with Try again. Remove picture goes back to the initials (focus moves to Upload picture). The same face, in its chosen colour, is the workspace's tile on the rail and its card in Discover. The **owner** (a person, not a role) may Transfer ownership: a dialog finds a member who can manage the workspace (no one else is offered; while a page of members has no one who may be picked, the next is fetched); no one is picked at first and the danger "Transfer ownership" is disabled ("Choose who to make the owner.") until someone is; once chosen, "Make Ada the owner?" and what it means are said; once done, "Ada owns the workspace now." is said and focus moves to the Owner row. The **audit log's Export** writes the log for the filters chosen when it began (changing them later changes only the list shown) to a CSV file on the device (UTC times, a header row, formulas never run, a cell starting with `= + - @`, a tab or a line break, or their full-width forms, is quoted as text): the save panel, then the log asked for in its own pages of 100 (never the list shown), each written to a part file as it comes and the file put in place at the end, then "Exported 128 entries.", or why not with Try again (focus moves to it). Leaving the page while it runs stops it and says so. Busy buttons (Export, Upload picture) show their spinner and keep focus.

#### Expandable row

A tall row with `chevron` at its end, turned while collapsed (§8.6). Expanded, its details show under it in a well (9.8) inset `space-row-x`. It is a button with an expanded state. Used by the audit log, agent activity and the launch screen's details. Motion: row 45; §8.6 `chevron`. Icons: `chevron`, `chevron-up` (the launch screen's "Fewer details").

#### Table (borrowed)

| Part | Tokens |
|---|---|
| Container | A panel (9.8), or the full pane for long tables |
| Header row | `size-row-line` tall, `caption` in `text-muted`, a `line-divider` rule in `border-subtle` under it; stays on top while the body scrolls |
| Sort | `sort` at `size-icon-sm` after a sortable column's name: `text-muted`, `text-primary` on the sorted column; the header says "sorted ascending" |
| Body row | `size-row-table` tall, split by `line-divider` rules in `border-subtle`; cell padding `space-3` |
| Cells | Text `small`, `text-primary`; numbers and dates `caption`, tabular, right-aligned; a person as an avatar at `size-avatar-row` and the name in `label` |
| Row actions | A `dots` icon button in the last column; it (or Enter, or Shift+F10 on the row) opens the row's menu under that cell (invites: Copy link, which says "Link copied"; Revoke invite…) |
| Invites | Made by is a person cell. Revoking asks "Revoke invite ABCD-EFGH-JKMN?", "The link stops working at once. People who joined with it stay.", confirm "Revoke invite" (v1); once done, "Invite ABCD-EFGH-JKMN revoked." is said politely and focus goes to the next row (the last, when it was the last), or to Create invite when none are left. Empty: "No invites", "Create an invite to bring people in." While the list loads, its skeleton is as tall as the table it waits for (three rows), so nothing jumps when it arrives |
| Height | A table of a few rows is as tall as its header and rows (no empty frame under the last one), up to `layout-panel`; past that it scrolls inside |
| Sideways | Columns wider than the panel scroll sideways together with the header, with the sideways scrollbar (9.5) along the bottom edge |
| Resize handle | Shows a `line-strong` line in `border-strong` on hover, `focus-ring` while dragged |

Hover: `bg-hover`; selected: `bg-selected`. **Wrapper sets:** the colours, rules, fonts (our type roles, tabular figures) and row heights above; our scrollbar's look (9.5) where the widget lets us; `ring-focus` on the focused cell; AccessKit names for the table, its columns and cells and the sort state; grid keys (arrows, Home/End, Page Up/Down); no animation. G1 measures it with 100,000 rows. Used by the audit log, invites and legal holds (workspace members are line rows, below; bans and timeouts are panel lines). Elevation: inside a level-1 panel. Density: none (`size-row-table` is fixed). Motion: rows 39–41. Icons: `sort`, `dots`.

#### Permission matrix (grid of cells)

Roles across the top (`caption`, `text-muted`, each after its colour dot, 9.7), permissions down the side (`small`, `text-primary`, in the `size-label-column`, wrapping onto a second line rather than being cut), each cell a checkbox filling a `size-row-table` cell. Each role's column is at least 96 (`size-matrix-column`) wide: with more roles than fit, the grid scrolls sideways inside its panel (§5.1), with the sideways scrollbar along its bottom edge (9.5), and the keyboard's cell is kept in view. Only a sideways wheel or swipe scrolls the grid; up and down scroll the page. The permission names stay put while the roles scroll, on the panel's `bg-raised`. The grid is one Tab stop; its cursor cell shows `bg-hover` and `ring-focus`, and Space toggles it (v1, as built). The cell under the pointer shows `bg-hover` too, so an empty box there keeps its `bg-sunken` (contrast decides, §10.3). A column you may not change carries `lock` in its header. Icons: `lock`, `check`.

#### Reordering

Rail tiles, sidebar channels and categories, pins and role hierarchy rows reorder by dragging (§7.3 rows 64–67): the kit's `reorder` leaves the placeholder of §10.3 *Dragging* where the row was, the preview (the row's name) follows the pointer, and the row under it opens a gap one row high on the side it would land, on the reorder-gap spring (row 65), closing when the pointer leaves; the row that landed shows the drop tint (row 66); a row that can't move (above your role, the base role) can't be picked up or passed. Under the role hierarchy a hint says "Drag to reorder, or press ⌥⇧↑ / ⌥⇧↓. The owner is a person, not a role: they can always do everything." (v1). Hierarchy rows lead with the role's colour dot and end with `lock` when they can't move. Every one also has "Move up" and "Move down" in its menu, so no reorder needs a drag (WCAG 2.5.7). On the rail and in the role hierarchy, ⌥⇧↑ and ⌥⇧↓ move the focused row too, and focus follows it (v1, as built); elsewhere those keys keep their app-wide meaning (previous or next unread).

### 9.5 Shell (K9; rail tile K17 and K18)

#### Title bar

A band `layout-titlebar` tall across the window on `bg-rail`, with a `line-divider` rule in `border-subtle` under it. On macOS the native traffic lights sit at its left. A field trigger (9.3) for search is centred in it. Elevation: none. Density: none.

#### Workspace rail

| Part | Tokens |
|---|---|
| Rail | `layout-rail` wide, `bg-rail`, with a `line-rail-edge` rule in `border-subtle` on its right edge where the identity has one; tiles centred, `space-3` from the top, `space-rail-gap` apart |
| Tile | `size-rail-tile`, shaped by `corner-tile`, with a `line-avatar` outline where the identity has one: the workspace's picture (its uploaded icon, read through the session once its download link comes; the initials show until it is drawn and if it can't be), or two initials in the part's tile-monogram face and weight (§3.2; in the title face, the title fallback when it lacks a character) at the part's tile size factor in `text-on-avatar` on the workspace's colour (`avatar-1` to `avatar-6`, by a stable hash of its ID) |
| Selected | A tile of initials turns `accent-solid` with `text-on-accent` (§8.3); a picture stays as it is. In both, the active pill |
| Active pill | A `line-rail-pill` bar in `accent-solid` on the rail's left edge, 62 % of the tile tall, right corners rounded (§5) |
| Unread pill | The same bar, 8 px tall, in `unread-dot` |
| Mention badge | A count badge (9.7) over the tile's bottom-right corner, with a `line-badge-ring` ring in `bg-rail` |
| Direct messages tile | At the top: `dm` at `size-icon-lg` in `text-secondary` on no fill, with a `line-strong` edge in `border-strong`; a count badge for unread DMs |
| Separator | A `line-strong` line in `border-strong` half a tile wide, `space-0-5` above and below |
| Add tile | No fill, a dashed `line-strong` edge in `border-strong` (§4), `plus` at `size-icon-lg` in `text-secondary` |
| Discover tile | As the DM tile, with `compass` |

Hover: the `bg-hover` layer on the DM, Discover and Add tiles, their glyph turning `text-primary` (pressed: `bg-pressed`); a workspace tile, picture or initials, takes no layer, and pressing it only flattens its sticker (§10.3, *Rail tiles and chips: contrast decides*). Under the pointer, a tooltip to the tile's right with the workspace's name and unread state. Focus: `ring-focus` inside the tile. The workspaces are a list (each tile an option, "Acme, 3 mentions"); one Tab stop with roving focus (↑ ↓), held by the open workspace's tile. A muted workspace shows no unread pill; its mentions still count. While the workspaces load, the spinner (9.8) at `size-icon-md`, its words its name (the rail is too narrow to show them). Dropping a reordered tile shows no tint (a tile is already filled); the gap and the tile's new place are the feedback. Elevation: `shadow-sticker` (a picture or initials tile and the DM tile; pressed: `shadow-pressed`). Density: `layout-rail`, `size-rail-tile` and `space-rail-gap` are **D**. Motion: row 19 (switching is instant), rows 47–49, 64–67. Icons: `dm`, `plus`, `compass`.

#### Sidebar

| Part | Tokens |
|---|---|
| Column | `layout-sidebar` wide (220–360), `bg-sidebar`; its right edge is the splitter |
| Header | `layout-header` tall, padding `space-4`, a `line-divider` rule in `border-subtle` under it. The workspace's name in `title` at its workspace size (the title face, or the title fallback when the name has characters it lacks, §3.1), truncated; where the `workspace-hint` variant is `shortcut` (§9.0), the quick switcher's key cap (9.7) `space-2` after it; `chevron` at `size-icon-md` in `text-muted` after that. The whole header is a menu button for the workspace menu (9.9) |
| Search | A field trigger at `size-row-nav`, inset `space-sidebar-inset`, `space-2` above the shortcuts |
| Shortcuts | Nav rows: `inbox` Inbox, with its count at the end (`caption` at its count weight, `text-muted`, tabular); `threads` Threads, with the count of followed threads that have new replies and its unread weight; `bookmark` Saved; `hash` Browse channels |
| Sections | A section header (9.4) per category, then "Direct messages" |
| Channel rows | Nav rows with the channel's **kind glyph**: `hash` (a text channel), `forum` (a forum channel) or `lock` (a private text channel); a private forum keeps `forum` and adds `lock` at `size-icon-xs` in `text-muted` after the name. The same glyphs mark a channel everywhere: the sidebar, the channel header, the quick switcher and search results (an owner question: the icon weights page shows this and a trailing `lock` for every private channel); states below |
| DM rows | Nav rows with the person's avatar at `size-avatar-row` and presence (its ring takes the row's current fill); a group DM shows a stack of two faces. Unread, mentions and muted as the channel rows' states below (a timed mute ends on its minute) |
| Account strip | At the foot, a `line-divider` rule in `border-subtle` above it, padding `space-2-5` × `space-3-5`: your avatar (`size-avatar-row`, with presence, as every D0 page draws it) and, `space-2-5` later, your name in `label` at its name weight over your status in `small`, `text-muted`. It is an avatar button that opens the presence picker (9.9). When the sidebar is collapsed, your avatar moves to the foot of the rail |

Rows: the shortcuts, the sections, the channels and the DMs are one tree, "Channels and direct messages" (the shortcuts its first items at level 1, as in v1), in one virtual list: only the rows on screen are laid out, however many channels and DMs there are (rows not yet drawn count at a row's height), and only those near the screen are built; the focused row stays drawn when the wheel scrolls it away, and the keys reach every row (Home, End, ↑ ↓). F6 or Tab into the sidebar scrolls the open row into view, and Shift+F10 on a row scrolled away (or not built yet) brings it into view first, then opens its menu under it. The DMs' note (loading, a failure, Try again) is no tree item: it follows the tree, a polite status. The gaps are the column's: `space-2` above the shortcuts, `space-3` above the first channel row, `space-0-5` between rows, `space-2` under the last.

Inset: rows sit `space-sidebar-inset` from the column's edges. Elevation: none (level 3 with `bg-overlay` and `shadow-3` when it opens over the main pane in a compact window, §5.1). Density: `layout-sidebar`, `layout-header`, `space-sidebar-inset` and the row tokens are **D**. Motion: rows 3–4, 18, 45, 47–49, 64–67; §8.6 `inbox`, `chevron`. Icons: `inbox`, `threads`, `bookmark`, `hash`, `forum`, `lock`, `bell-off`, `chevron`, `search`, `plus`.

**Channel row states**

| State | Fill | Label | Icon | End slot |
|---|---|---|---|---|
| Read | none | `text-secondary`, `label` weight | `text-secondary` | none |
| Unread | none | `text-primary`, `label` unread weight | `text-primary` | none: the weight is the mark (§2.3) |
| Mentioned | none | `text-primary`, `label` unread weight | `text-primary` | A count badge |
| Selected | `bg-selected` | `text-primary`, `label` selected weight | `text-primary` | A badge if any |
| Muted | none | `text-muted`, `label` weight | `text-muted` | `bell-off` at `size-icon-sm`; a badge only if you were mentioned |
| Forum | as above | as above | `forum` instead of `hash` | as above |
| Private | as above | as above | `lock` instead of `hash`; a private forum: `forum`, then `lock` after the name | as above |

**The bell and the inbox (§8.6).** The `bell` icon appears in two places only: the channel header's notification button and the "Notifications" item of a channel row's menu. A muted row shows `bell-off` at its end and never a bell. When you turn a channel's notifications back on, the bell swings only in that channel's header, and only if the header is on screen; the menu closes at once and doesn't animate. A new mention of you, or a reply to you, dips the **Inbox** shortcut's `inbox` icon; the icon is its own `IconMoment` view (§8.7), so the sidebar's cached content is never re-rendered, and the count after it cross-fades (row 49).

#### Pane header (and the channel header)

| Part | Tokens |
|---|---|
| Bar | `layout-header` tall (always its compact value in short windows, §5.1), padding `space-4-5` on the left and `space-3` on the right (every D0 page), a `line-divider` rule in `border-subtle` under it |
| Leading (optional) | A back button (`chevron-left` icon button), or the pane's icon at `size-icon-control` in `text-muted`, `space-2` before the title |
| Title | `title` when it names a place (a channel, a workspace, a settings page); `heading` when it names a pane ("Thread", "Members", "Pinned messages", "Files", "Details"). Truncates |
| Count (optional) | `small`, `text-muted`, `space-2` after the title; heard with it ("Members, 14") |
| Subtitle (optional) | `small`, `text-muted`, after a `line-divider` divider in `border-subtle` with `space-2-5` on its left: a channel's topic, or "#design" for a thread. Truncates; the full text is in its tooltip and the channel's details |
| Actions | Icon buttons at the end, `space-0-5` apart; in the right panel, `x` (close) is last |

**The channel header** is a pane header with: the channel's kind glyph before the name (`size-icon-control` in `text-header-glyph`, `space-2` before the `title`; a private forum's `lock` after it, as in the sidebar); the topic as its subtitle; then the actions:
- **Members:** a ghost button holding three faces (`size-avatar-20`, a stack, 9.7) and the count in `caption` at its count weight (`text-secondary`, tabular), named "Members, 12".
- **Pins:** `pin`, a toggle for the pins pane.
- **Notifications:** `bell` (`bell-off` while muted), opening the level menu; it swings on unmute (§8.6).
- **Call:** `phone`, disabled, "Coming soon" in its tooltip.
- **Details:** `info-circle`, a toggle for the details pane (⌘.).

A toggle that is on is `bg-selected` with its icon in `accent-text`. Elevation: none. Density: `layout-header`, `size-icon-button` and `size-icon-control` are **D**. Motion: row 18; §8.6 `bell`. Icons: `hash`, `forum`, `lock`, `pin`, `bell`, `bell-off`, `phone`, `info-circle`, `x`, `chevron-left`.

#### Right panel

`layout-panel` wide (320–520). Beside the main pane it is `bg-app` with the splitter on its left edge; over the main pane in a medium window it is level 3: `bg-overlay`, `shadow-3`, sliding in from the right; in a compact window it rises from the bottom as a sheet 85 % of the window's height (§5.1's size-class table), level 4: `shadow-4`, its top corners `radius-xl`. It holds a pane header and one of the thread, members, details, pins, files or full profile; its landmark is named after what it holds ("Thread", "Members", "Details", "Pinned messages", "Files", "Profile", "New post"), also while it closes. Motion: rows 1–3 and 5. Density: none.

**The thread** in the right panel: its pane header is titled "Thread", with the place and the reply count as its subtitle ("#design · 12 replies": the replies themselves once all are loaded, unless the root's summary is newer than them, else the root's summary, a forum post's head, then the threads inbox's row; only the place while the count isn't known, never a wrong "0 replies"), then **Follow thread** (a toggle icon button, pressed while you follow it: `bell`, else `bell-off`; shown once it is known whether you follow it: a page of its channel says which of its threads you follow, and the toggle's answer or another device's change updates it) and Close thread. Under it the root leads the replies (9.6), then the composer and "Also send to #design". A **forum post** shows the same way, headed by its title ("Post" until its forum has said it), with no root and no "Also send to"; who may change it finds **Post actions** (`dots`) beside Follow thread: "Edit post…" and "Pin post" or "Unpin post" (9.8).

**A new post** in the right panel, headed "New post" with the forum as its subtitle: the title, the forum's tags as filter chips ("Choose up to 5."), and the composer ("Start a post"). While the post goes, the composer's place says so ("Posting…", "Will post when you're back online", "Your post is waiting for a moderator's review."); refused, it says why with **Try again**, **Edit** (its title, tags and words back in the form) and **Discard**; turned down by a moderator, Edit and Discard. The panel closes once the server has the post. Closed half way, the form comes back as it was (New post again, or ⌘.), for as long as the app runs (the words, as the forum's draft, on every device). A post still on its way or refused as the panel closed shows over the form the next time, under "Not posted yet", with the same actions; Edit waits until the form is empty ("Send or clear the post you're writing first."), and is disabled, with why, for a post whose files the form would lose.

**Pinned messages** are cards (`space-2` apart, inset `space-3`): the author's face (`size-avatar-20`), name and time, then the words, three lines at most; a pinned picture or file without words says what it is ("1 image"). The cards are one Tab stop (↑ ↓, Home, End). Enter or a press shows the message in the conversation, which takes focus; a panel over the conversation closes first. Unpin (`pin`, over the card's corner) is the next Tab stop; Delete unpins too, and focus goes to the card now in its place, or to Close.

**Files** lists what was sent in the channel or DM, newest first: a "Show" select (All files, Images, Videos, Audio, Documents and other files), then one row for each file: who sent it and when (a line row; Enter or a press shows the message), over the file's card as its message shows it (9.6 "Attachments"), always the card, never the grid. The heading counts them once all are loaded ("Files, 12"). It loads a page at a time as the end nears, and a picture is only ever its small preview, asked for where the scrolling stops. Empty: "No files yet", or "Nothing of this kind".

**A DM's details:** the person's face (`size-avatar-64`) with their presence, name, username, and how they are ("Away · 🎧 Heads down"); a group's name, how many are in it, and its people as line rows (a press opens the profile). Then their buttons: View full profile, Pinned messages, Files, Add people and, in a group, Rename group and Leave group.

#### Splitter

A `line-divider` line in `border-subtle` with an 8-px grab area (`space-2`) and the resize cursor; `border-strong` on hover; `line-focus` in `focus-ring` while focused or dragged. It is a focusable separator with its value (keys in §5). Dragging follows the pointer with no animation (row 4). Motion: rows 1–4.

#### Scrollbar

| Part | Tokens |
|---|---|
| Track | `space-3` wide along the right edge (the bottom edge for sideways scrolling); no fill |
| Thumb | `size-scrollbar` wide (6, 8 while hovered or dragged), `space-0-5` in from the edge, `radius-full`, at least `space-8` long, sized to how much is visible. `border-strong` at rest; `text-muted` while hovered or dragged |

A scroll area scrolls only up and down: a sideways wheel or swipe over a matrix, table or code block inside it scrolls that, never the page. It shows only while the content overflows, and has no fade; with nothing to scroll it takes no pointer, so the row under its track keeps its hover and clicks. Drag the thumb, press the track to jump, or use the wheel over it. Pointer-only: keyboard and screen-reader users scroll by moving focus (v1, as built). Elevation: none. Density: none. Motion: none.

**Contrast (owner, 2026-12-10; F-T2).** The resting thumb shows where you are; it is not what you operate, since the wheel, the keys and moving focus scroll every pane without it. So it is decorative and needs no minimum, like a raised edge at rest (§2.3); high contrast still draws it strongly, in its own `border-strong`. The thumb you grab, hovered or dragged, is `text-muted`, which meets 3:1 on every surface a scroll area sits on (WCAG 1.4.11).

A **scroll area** (K11) is any pane, page body or well that scrolls: the content scrolls vertically and this bar sits over its right edge. It takes its size from its container, or grows with its content up to a height its caller gives (a log in a well). Nothing in the UI scrolls sideways but code blocks, wide tables and images (§5.1), so it has no sideways bar yet. A scroll area inside another one keeps the wheel to itself (`contain`), as a list in a dialog does.

#### Status bar

| Part | Tokens |
|---|---|
| Bar | Along the window's bottom, `layout-statusbar` tall (`caption`'s line, centred, with at least `space-1` above and below; checked per part), `bg-rail`, a `line-divider` rule in `border-subtle` above, padding `space-3` at the sides; items `space-4` apart |
| Item | An icon at `size-icon-sm` and words in `caption`, `text-muted`, `space-1` apart |
| Connection | A status dot (9.7): `success-solid` "Connected", `warning-solid` "Reconnecting…", `danger-solid` with `wifi-off` "Offline", `danger-solid` "Can't connect" (it stopped trying by itself after failing again and again: only Retry starts it again) |
| Round trip | `activity` and "42 ms" (tabular) |
| Sync | `refresh` and "Synced" at rest; `loader` and "Syncing…" while syncing, after `delay-pending` |
| Slow down | `hourglass` and "Slow down" in `warning-text`, while the server is limiting you |

It is a `Status` region: changes are announced politely. Elevation: none. Density: none. Motion: row 63 (`loader`). Icons: `wifi-off`, `activity`, `refresh`, `loader`, `hourglass`.

#### Connection banner

A banner (9.8) under the title bar, across the main area, at most 40 tall (§7 row 14): the warning colours, `wifi-off`, "You're offline. Messages will send when you're back." and a Small soft button "Reconnect now" with `refresh`. While reconnecting, `loader` and "Reconnecting…". When the app stopped trying by itself (the connection failed again and again in a short time), the danger colours, `alert-circle`, "Can't connect to the server. Messages will send once it's back." and "Retry" with `refresh`; a restart picks the session up where it was. In every state it is read out politely (a status, §11.3), "Can't connect" too: news, not an interruption. Content below stays readable and is pushed down, never covered. Motion: row 14. Icons: `wifi-off`, `alert-circle`, `refresh`, `loader`.

**This device's saved copy can't be opened.** When the copy the app keeps on this device (what it shows before the server answers, and messages waiting to send) can't be opened (its key is missing from the keychain, or the file can't be read), a warning banner (9.8) sits under the connection banner, saying what it means for the person whatever the reason: "Kizuna can't open what it saved on this device, so new messages are kept only while it's open." with a Small soft button "Start fresh" with `refresh`. Start fresh asks first, in an alert dialog (9.9, §12.2): "Start fresh?" "Messages waiting to send on this device are deleted." with Cancel (focused) and the danger button "Start fresh". The copy is never deleted unless the person confirms; kept, the banner comes back at the next launch (the key may come back with the keychain), and a launch signed out keeps it too: the banner shows at that person's next sign-in. Before saying so, the app asks the keychain again twice, briefly. It can't be exported: without its key nobody can read it.

#### Drop zone

While files are dragged over the window, a panel covers the main pane (or the thread pane, whichever is under the pointer), inset `space-4`: `bg-overlay`, a dashed `line-selected` edge in `accent-solid`, `radius-xl`. In its centre: `paperclip` at `size-icon-empty` in `accent-text`, "Drop to share in #design" in `heading`, and the size limit in `small`, `text-muted`. Elevation: none (it covers the pane, not the window). Motion: row 15. Icons: `paperclip`.

#### Launch screen

The Kizuna mark (the kit's `Mark`, §8.1: `kizuna-mark.svg` at `size-mark` in `accent-solid`) centred on `bg-app`; under it, `space-6` apart, what it is loading in `small` `text-muted` with a `loader` at `size-icon-md`. After a while: "Taking longer than usual." with "Try again" (secondary, `refresh`) and "Work offline" (ghost), and an expandable "Details" row whose well lists what happened in `code`. **The mark** fades in once and then stays still (§7.3 row 69): no breathing, pulse or loop. Waiting is shown only by the `loader`, after `delay-pending`. Motion: rows 21, 63, 69. Icons: `loader`, `refresh`, `chevron`, `chevron-up`.

### 9.6 Messages (K7 for the list; the rows are built from kit parts)

#### Message list

| Part | Tokens |
|---|---|
| List | `bg-app`. Full width, in the pane's reading column (§5; no cap, as in v1). Newest at the bottom; only rows on screen (plus the layout rule `list_overdraw`, 800 px, either side) are laid out; rows not yet laid out count at the mean height of the rows on screen, so the scrollbar is near right before they are measured |
| Ends | At the bottom it stays there as messages arrive; scrolled up, nothing moves and the jump pill counts what arrived. Older history loads a page at a time as the reader nears the oldest loaded message, and what is on screen doesn't move (v1, as built) |
| Keyboard place | The plate of the keyboard's message shows `bg-hover` and `ring-focus` inside it, so the text never shifts |
| Typing line | Its `layout-typing-line` is reserved under the list (§5), so the list never moves when someone starts typing; in the reading column, its content where the plates' starts |

Elevation: none. Density: through its rows. Motion: rows 22–23, 30–35. Icons: through its parts.

#### Message row

| Part | Tokens |
|---|---|
| Plate | `radius-md`, inset `space-message-plate` from the list's edges, padding `space-message-x` at the sides and `space-message-y` above and below (a continuation: below only). No fill at rest |
| Run | Messages by one author within 5 minutes form a run (§6). The first of a run gets `space-message-group` more above it |
| Avatar | `size-avatar-message`, top-aligned with the first line, `space-avatar-gap` from the text column. Yours is `avatar-self` when it is initials |
| Name | `body-strong`, `text-primary`; `name-1` to `name-6` (yours `name-self`) when **Colour names by person** is on (§2.3). A plain link that opens the profile popover |
| Marks after the name | An agent: `robot` at `size-icon-sm` and an "Agent" tag; a role tag where the workspace shows one. `space-1-5` apart |
| Time | `caption`, `text-muted`, tabular, its tooltip giving the full date; placed by the `message-time` variant (§9.0): `space-2` after the name on the same baseline, or first in the line in a `size-time-lead` column |
| Marks after the time | Your message, once the server has it: `check` at `size-icon-sm` in `text-muted`. Pinned: `pin`, active; saved by you: `bookmark`, active (both `size-icon-sm`, `text-muted`). Edited: "(edited)" in `caption`, `text-muted`, whose tooltip gives the time. `space-1-5` apart |
| Reply quote (optional) | Above the body (below) |
| Body | `body` (`body-compact` in compact density), `text-primary`; rich text as 9.3. `space-0-5` under the name line. A body of only emoji (1 to 10, with spaces) is **jumbo**: each at `size-emoji-jumbo`, `space-1` apart, wrapping, drawn by the kit (§8.8.2) |
| After the body | Attachments, link cards, the reactions bar, then the thread summary, each `space-1-5` under what is above it |
| Continuation | A later message in a run: no avatar, no name line and no padding above, so a run reads as one block. Its avatar column holds the time on hover or at the keyboard's place only: `micro` at its gutter-time weight in `caption`'s face (§3.2), `text-muted`, tabular, right-aligned on the first line. With no name line to carry them, its marks (pinned, saved by you, "(edited)", as after the time) sit in a line under its body, `space-0-5` below it |

**Comfortable and compact.** The parts and their order are the same; the **D** tokens change (§6): the avatar, the plate's inset and padding, the space round a message, the run gap and the avatar gap get their compact values, and the text `body` becomes `body-compact`. The compact row keeps its avatar column (§6).

**Row variants and states**

| Variant | Plate | What else shows | §7.3 |
|---|---|---|---|
| Rest | none | | |
| Hovered | `bg-hover` | The hover toolbar (9.1); a continuation's time | 39 |
| Keyboard place | `bg-hover` and `ring-focus` inside the plate | The hover toolbar | 41 |
| Mentions you | `mention-bg`, with a `line-mention` bar in `accent-solid` on the plate's left edge (right corners rounded, §4); hovered, `bg-hover` over it | | |
| Jumped to (a link, search result, pin, reply) | `bg-highlight`, settling back to the plate's resting fill | | 22 |
| Yours, pending | `accent-subtle` (the fresh tint) while pending | After `delay-pending`: `clock` at `size-icon-sm` and "Sending…" in `caption`, `text-muted`, under the body | 25–26 |
| Yours, sent | The tint settles to the resting fill; where the part has a `line-sent` edge, the edge settles to `border-subtle` and stays | The sent check grows in (§8.6 `check`) | 27 |
| Yours, failed | `danger-bg` | `alert-circle` at `size-icon-sm` and "Couldn't send." in `small`, `danger-text`, then the links "Try again" and "Delete" | 28–29 |
| Yours, queued offline | `accent-subtle` | `cloud-off` and "Will send when you're back online" in `caption`, `text-muted` | 25 |
| Arrived from someone else, at the bottom | `accent-subtle`, settling; no tint if another arrived within the last second | | 30 |
| Deleted while on screen | Fades out; the gap closes at once | | 35 |
| Deleted, in history | A tombstone in the body's place: `trash` at `size-icon-sm` and "Message deleted" in `small`, `text-muted`; no reactions and no hover toolbar | | |
| Edited while on screen | Text and "(edited)" change at once | | 36 |
| Only emoji (jumbo) | As its kind (rest, yours, arrived) | The emoji at `size-emoji-jumbo`; those Noto animates play once when the message arrives live or you send it, and loop while hovered (§8.8.3) | 61 |
| System message (joins, pins, renames, channel events) | As a continuation's plate, with no name line | The event's icon at `size-icon-md` in `text-muted`, right-aligned in the avatar column (`user-plus`, `pin`, `pencil`, otherwise `info-circle`); the sentence in `small`, `text-secondary`, people's names in `text-primary`; the time in `caption`, `text-muted` | |

**A message's actions menu** opens from the hover toolbar's `dots`, a right-click on the message, and Enter, Shift+F10 or the Menu key on the keyboard's message (§11.2), at the pointer (from the keyboard: in from the plate's right edge by a menu's least width, 220 (§5, overlay and dialog widths), `space-2` below its top). It shows whole wherever the window has room: as a context menu it may stand as tall as the window less 8 above and below (an overlay's window margin) before its rows scroll (§5). In order: **Add a reaction** (a submenu: the quick reactions, then "More emoji…", the picker), **Reply**, **Reply in thread** (not among a thread's replies: threads don't nest), **Edit**; then **Pin to channel** or **Unpin**, **Save for later** or **Remove from saved**, **Copy text** (its lines kept, mentions by name; "Copied the message's text." is said politely), **Copy link**, **Mark unread** and **Forward**; then **View profile** (the author's name its second line); then **Delete message**, danger, which asks first in an alert dialog: "Delete this message?", "It will be gone for everyone in the conversation. This can't be undone.", Cancel and Delete message. As in the sample, what you can't do shows disabled and says why: Edit on someone else's message "You can only edit your own messages.", and on yours where you can't post (the server's edit needs it) "You can't post in this channel."; Delete message on someone else's "You can only delete your own messages." unless you manage messages there; Reply and Reply in thread "You can't post in this channel." (Reply in thread stays enabled when it opens a thread already there); Pin "You can't pin messages in this channel."; Add a reaction at 20 different emoji (§8.8.5). Copy link, Mark unread and Forward are disabled, "Coming soon: the server can't do this yet.", until the server has them (owner decision D5). Yours that failed to send has its own menu: "Couldn't send", then Retry sending (unless the server turned it down) and Delete message. It is only those two (the sample's menu had the rest under them) because the message has no id on the server yet: nothing else can act on it until it is sent. The shortcut of each item that has one shows on its right.

**The quick reactions** (the toolbar's `add-reaction`, + on the keyboard's message, and the menu's Add reaction): a menu of eight, each its emoji and its name: 👍 Thumbs up, ❤️ Heart, 😂 Laughing, 🎉 Party, 👀 Eyes, ✅ Done, 🙏 Thanks, 🔥 Fire; then "More emoji…", which opens the picker by where the menu opened. Picking one you already reacted with takes yours back, as its chip does.

**Reply in thread** opens the thread under the message in the right panel; with none yet it starts one ("Starting a thread…" said politely) and opens it once the server has it ("Couldn't start the thread. Try again." if it fails). **Reply** and **Edit** put the composer in reply or edit mode, focused; a role, @here, @channel or a channel not known here stays a pill in the field, so saving keeps it. One that went meanwhile says "This message can't be edited." ("This message can't be replied to any more.").

**The hover toolbar's place** (as the sample's): its top `space-3` above the plate's top edge, its right edge `space-4` in from the plate's, over the row above. Like everything drawn over other content, it blocks the pointer from what is under it (the row above isn't hovered or clicked through it) and lets the wheel through, so the list still scrolls under it. While the pointer is on it its own row stays hovered; that hold goes when the pointer leaves it, and whenever the toolbar can no longer be under the pointer (its row deleted or left without actions, scrolled, or moved by a change above it). Where you can't post, its Reply, Reply in thread (unless it opens one) and Edit show disabled, saying why, as the menu does. A row keeps its toolbar while its own menu is open.

**A thread's root** leads its replies in the thread panel, as in v1: it is the first row of the replies' list, one list item: the root's plate, then under it (outside the plate) a divider (the day divider's `chip` look) saying how many replies there are ("12 replies"; "Replies" while the count isn't known). It scrolls with them, and the list's keys reach it as v1's row 1 of N: Home and Page Up go to it, ↓ from it to the first reply, ↑ from the first reply back to it, End to the newest; scrolled out of view while focused, it keeps the list's focus. Before any reply is loaded, or with none, it stands alone at the top of the panel (its arrows stay on it) and joins the list, keeping focus, when the first reply comes. A thread opened from a notification whose root nothing loaded has fetches the root on its own: one the server says is not there is gone and never asked again; any other failure shows "Couldn't load the message this thread started from." with Try again in the root's place, and it is asked again after a reconnect. It acts as a message in a list: a Tab stop, its plate showing under the pointer and while focused (`ring-focus` from the keyboard), its hover toolbar (without Reply in thread), right-click, Enter, Shift+F10 or the Menu key for its actions, and the message keys, for its own channel. Reply goes to the thread's composer (a reply in the thread answers the root); Edit goes to the thread's composer too, as in the sample (it edits the root in the root's channel, which the main pane may not show).

Elevation: none (no blurred shadow on anything repeated in a list, §4.1). Density: as above. Motion: rows 22, 25–30, 35–36, 39–41, 61; §8.6 `check`, `pin` and `bookmark`. Icons: `robot`, `check`, `pin` and `bookmark` (active), `clock`, `alert-circle`, `cloud-off`, `trash`, `user-plus`, `pin`, `pencil`, `info-circle`.

#### Day divider and "New messages" divider

| Part | Tokens |
|---|---|
| Rules | `border-subtle` at `line-edge`: on either side of the label, or after it where the `day-divider` variant is `plain` (§9.0) |
| Label | Text `caption` at its day-divider weight and line height (§3.2), `text-muted`. `chip`: centred, on a `corner-pill` chip: `bg-raised`, `border-edge` at `line-edge`, padding `space-3` at the sides. `plain`: at the start of the line, no chip, `space-2` before the rule |
| Space | `space-day` above and below; the rules line up with the plate's content (`space-message-plate` + `space-message-x` from the list's edges) |
| New messages | The same shape: label "New messages" in `text-primary`, rules `border-strong`. Unread is ink, not the accent (§2.3), so no colour is added |

Elevation: none. Density: `space-day`, `space-message-plate` and `space-message-x` are **D**. Motion: none (it is placed with the rows). Icons: none.

#### Jump pill ("N new messages", "Jump to present")

| Part | Tokens |
|---|---|
| Pill | A Small button: `size-control-sm` tall, `corner-pill`, `shadow-2` instead of `shadow-button`. Centred, `space-4` above the list's bottom edge |
| Style | "12 new messages" is primary (it needs you); "Jump to present" (far up with nothing new) is secondary |
| Content | `arrow-down` at `size-icon-md`, then the label in `body` at its button weight with tabular figures for the count (§3.3) |
| Up | When the first unread is above the screen: `arrow-up` and "Jump to first unread", `space-4` under the list's top edge. Pressed (or Enter on it), the page around the first unread loads in one go (never older pages one at a time) and the list lands on that message as its keyboard place, focus on the list, saying "New messages: …" politely; a page that can't load is said ("Couldn't load the first unread message.", §12.2); the reader moving the list or leaving calls the jump off |

Elevation: level 2. Density: `size-control-sm` is **D**. Motion: rows 23, 32–34. Icons: `arrow-down`, `arrow-up`.

#### Reply quote

One line above the body: `reply` at `size-icon-sm` in `text-muted`, the original author's face at `size-avatar-16` (decorative) and name in `small`, `text-secondary`, then the excerpt in `small`, `text-muted`, clamped to one line (§3.5); `space-1-5` between the parts and `space-1` under the line. The whole line is a plain link that jumps to the original (row 22). If the original was deleted: "Original message deleted" in `small`, `text-muted`. Icons: `reply`.

#### Thread summary

| Part | Tokens |
|---|---|
| Row | A link-button at least 24 tall, `space-1-5` under what is above it; parts `space-1-5` apart |
| Faces | Up to three repliers in a stack (9.7) at `size-avatar-20` |
| Count | `threads` at `size-icon-sm` and "3 replies" in `small` at its thread weight, both `accent-text`; underlined on hover |
| Last reply | "Last reply 2 h ago" in `small`, `text-muted` |

Opens the thread pane (T, too). Motion: rows 1, 39–41. Icons: `threads`.

#### Reactions bar and reaction chip

| Part | Tokens |
|---|---|
| Bar | Chips in a wrapping row, `space-1-5` apart, `space-1-5` under the body |
| Chip | `size-reaction` tall, `corner-pill`, padding `space-2` at the sides, a `line-edge` edge |
| Emoji | `size-emoji-reaction`, in a fixed box of that size, so the pop (row 52) moves nothing around it. Noto's art drawn by the kit; animated per §8.8.3 |
| Count | `caption` at its reaction weight, tabular, `space-1` after the emoji. Exact up to 999, then "1k", "1.2k" (§8.8.5) |
| Others' reaction | Fill `bg-raised`, edge `border-edge`, count `text-secondary` |
| Yours | Fill `accent-subtle`, edge `accent-edge`, count `accent-text` |
| Add chip | The same chip holding `add-reaction` at `size-icon-md` in `text-muted`, last in the bar when the message has reactions (otherwise the hover toolbar has it) |
| Burst | Eight `accent-solid` dots on a ring, drawn above the chip (row 54) |

Hover: the edge turns `border-strong` (yours: `accent-solid`), and a tooltip names who reacted ("Aiko, Mateo and you reacted with :party-popper:", §8.8.5); the same sentence, with the emoji's name, is the chip's accessible description. Pressed: the `bg-pressed` layer. A chip is a toggle button, pressed when the reaction is yours. The bar is a toolbar with roving focus, entered with → from the keyboard's message (§8.8.5, §11.2). A message takes at most 20 different emoji; at 20 the add chip, the hover toolbar's `add-reaction` and the More menu's Add reaction are disabled, each saying why (§8.8.5). An emoji the build doesn't know is drawn as text in the same box (§8.8.5). Elevation: `shadow-sticker` (pressed: `shadow-pressed`). Density: `size-reaction` and `size-emoji-reaction` are **D**. Motion: rows 51–56, 61. Icons: `add-reaction`.

#### Attachments

| Part | Tokens |
|---|---|
| File card | `bg-raised`, `border-edge` at `line-edge`, `radius-md`, `shadow-1`, padding `space-2-5` (`space-3` on the left), parts `space-3` apart, at most `size-attachment-max` wide |
| File icon | An icon tile (9.7) at `size-control`, its corners `radius-file-tile`: `file` in `info-text` on `info-bg` |
| File name and details | Name in `small` at its file-name weight, `text-primary`, middle-truncated; "PDF · 2.4 MB" in `caption`, `text-muted`, tabular |
| Download | A `download` icon button at the end. While the file comes down: the details say how far ("1.2 of 4.8 MB"), a progress bar (9.8) runs along the card's bottom, and the button is an `x` ("Stop downloading report.pdf"). Saved: the details say where it went by its folder ("Saved to Downloads"; "Saved to aiko" when there is no Downloads folder and it went to the home folder) followed by a "Show in Finder" link ("Show in folder" off macOS), and the button is `external-link` ("Open report.pdf"), which opens it with its app. A kind that could run something (an app, installer, disk image, archive, script, `.webloc`/`.fileloc`/`.inetloc` shortcut, or a file with no extension) is never opened from here: its button is "Show setup.dmg in Finder" and shows it in its folder. Failed: `alert-circle` and why ("Couldn't download.", "This file isn't available.", "Couldn't save it to Downloads." — also when the disk is full) in `caption` `danger-text`, then a "Try again" link where trying again can help. The card is the same height in every state |
| Preview (macOS) | An `eye` icon button before Download ("Preview report.pdf"), and Space on the card or image, open the system's Quick Look on the file (GPUI's `preview_file`: one file at a time, no arrows between a message's files); Space or Esc closes it, and focus is still on the card. The button is the card's first Tab stop (the card is a group, never one itself); a click on the card gives it focus, so Space previews what was clicked. A held Space previews once; a file that arrives while it is held opens as it is let go. The file comes to the app's cache first (a saved copy, or one kept, is shown at once; one being downloaded is waited for; a Download takes the kept copy): meanwhile the button is an `x` ("Stop getting a preview of report.pdf") and a progress bar (9.8) runs where the download's does ("Getting a preview of report.pdf"). Asking for another file replaces the one on its way; leaving the channel or thread, or closing the window, stops it. Scrolled out of view it goes on, and the card shows how far when it is back. It opens only if focus is still on that card's Preview in the window in front; otherwise nothing opens and "report.pdf is ready to preview." is said politely (the file is kept, and opens at once when asked for again). A Download says how it ended first: a preview that fails while the file downloads shows no failure of its own. Failed: the details line as Download's, in place of where a Download went ("Couldn't get a preview.", "This file isn't available.", "No room for a preview on this computer."), "Try again" where it can help, and said aloud. On an image it shares Download's corner, the two one above the other on a picture too narrow for both. Windows and Linux have no such previewer: no button, no shortcut |
| Video and audio | A file card: a video's poster (its preview, 11.2) covers the file icon's box; the details add its length ("MP4 · 12.4 MB · 1:23"); a disabled ghost "Play" button says "Playing videos in the app is coming soon." (or "…audio…"): the server can't stream them yet. Download works |
| Image | Its own aspect ratio, within `size-attachment-max` × `size-attachment-max`, `radius-md`, a `line-edge` hairline in `border-subtle`, its box sized from the message before it loads so the list never jumps. While it loads: its BlurHash (11.2) where it has one, else a skeleton block (9.8) at its final size; if it fails: a well with `photo`, "Couldn't load the image." and "Try again". An animated GIF or WebP plays (stopped under reduce motion and while the window isn't in front). Its download button (`size-tool`, on `bg-raised` at level 1) sits at its top-right corner `space-1` in, see-through until the image is hovered or the button has focus, and shown while a download is under way, saved or failed; while one is under way a progress bar runs along the image's bottom, `space-2` in. Its file name sits at its bottom-left, `space-2` in, in a neutral tag (`size-badge` tall, `space-1-5` at the sides, `radius-xs`, `micro`, `text-secondary` on `bg-control`, cut in the middle), as v1 had (hidden while the bar runs). Once saved or failed, the file card's details line sits under the image, `space-1` below it: where it went with "Show in Finder", or why with "Try again"; in a narrow cell it wraps rather than cutting its words |
| Several images | A grid of two columns, `space-1` apart, `size-attachment-max` wide, of square cells that cover their pictures; the last of an odd count spans both columns; only the grid's outer corners are rounded (`radius-md`, §4). In a pane narrower than `size-attachment-max` the grid takes the pane's width and every box shrinks with it, its shape kept |

Hover on a card or image: level 2 and `border-strong` (§4.1). The keyboard's chosen attachment is level 2 too. Images are decoded and scaled off the main thread (K22). Elevation: level 1. Density: `size-control` is **D**. Motion: rows 39–41. Icons: `file`, `photo`, `eye`, `download`, `x`, `external-link`, `alert-circle`.

**Previewed files on disk.** Quick Look reads the file itself, so a previewed file is kept **decrypted** in the app's cache folder (`~/Library/Caches/<app>/files`), marked as from the internet. What limits that: at most 1 GiB, 7 days untouched, and all of it gone when the person signs out or their session ends, when the app quits without a session kept, and at a launch with nobody signed in. GPUI has no way to close an open preview, so one left open at sign-out stays until it is closed.

**Which picture shows.** Your own file sent from this device shows from where it was sent. Otherwise from the server: a GIF or WebP up to 8 MB is read whole, to play; else the preview its sender's app made (11.2); else the original, read whole, when it is a kind the app decodes and up to 8 MB. An image with none of these is drawn as a file card. Your own picture moved or deleted since it was sent is read from the server instead. A picture is asked for (its download link) when its row is built, never as it is drawn; a link past its time is asked for again, and one the server turns away is asked for anew and read once more. A picture whose row has left the screen stops reading. Each image is heard as v1 said it, "Image beach.jpg, 1200 by 800", and each other file as "File report.pdf, PDF · 2.4 MB" ("Video …", "Audio …"), with how its download stands; a message's label ends with how many it has ("2 images, 1 file").

**Names from other people.** A file's name is shown and saved without the invisible characters that reorder or hide text (right-to-left overrides, isolates, zero-width marks: Unicode's format characters) or control characters, so "invoice" + U+202E + "fdp.exe" reads, and saves, as "invoicefdp.exe". Saved, it is also kept to 200 bytes (its extension kept), never hidden, never a Windows device name ("CON") and never ending in dots or spaces.

**Downloads on this device.** A file comes down into a temporary file of its own beside where it goes, is marked as from the internet (macOS: the quarantine attribute naming the app, so Gatekeeper asks before anything in it runs; Windows: the Mark of the Web), and is placed under a name nobody has ("report (2).pdf") only once whole, never over another file. Two downloads of one name, or one begun again after a stop, never write into each other. A download that doesn't finish leaves nothing; temporary files a crash left are swept at the next start.

**Previews on the sender's device (11.2).** Before a picture uploads, the composer makes its preview off the main thread: upright, at most 640 px on its longer side (at least 32, or the picture's own size), JPEG (PNG where it is see-through), within 256 KB, and its BlurHash; it goes up beside the file. A file the app can't decode goes without. Every file given (picked, dropped or pasted) shows its tile at once ("Preparing…"), and begins uploading as its own preview is done, in the order given; they are looked at one at a time off the main thread, and a file's bytes are read only as they go up; the tile then shows that preview (never the original). Previews are made in the app's own cache folder, the person's alone, never a shared temporary folder; a pasted picture, which has no file of its own, is kept there too. Neither is encrypted (the upload reads them from there), so neither stays: each is deleted once its message is sent or its tile removed; the folder is emptied at every sign-out, on quitting without a kept session, and at a launch with nobody signed in; and what a crash left goes after a day, never one still in a tray.

**Bounded decoding.** Pictures come from other people: none is decoded past 8192 px on a side or a 128 MB canvas (checked from its header before anything is made), no file over 100 MB is read, and an animation stops at its first frame once its frames add up to 256 M pixels.

#### Link card

| Part | Tokens |
|---|---|
| Card | `bg-raised`, `border-edge` at `line-edge`, `radius-md`, `shadow-1`, padding `space-3`, at most `size-attachment-max` wide |
| Site | The site's icon at `size-icon-md` (or `link` at `size-icon-sm`) and its domain in `caption`, `text-muted` |
| Title | `body-strong` in `accent-text`, a link that opens the browser, clamped to two lines |
| Description | `small`, `text-secondary`, clamped to two lines |
| Image | Under the text, the card's full inner width, `radius-sm`; or, for a small image, `size-control` square at the card's right |
| Remove | For the message's author, an `x` icon button at the card's top-right on hover and focus |

Hover: level 2 and `border-strong`. Elevation: level 1. Motion: rows 39–41. Icons: `link`, `external-link`, `x`.

#### Code block

| Part | Tokens |
|---|---|
| Block | `code-bg`, `border-subtle` at `line-code` where the identity has an edge, and a leading edge in `border-strong` at `line-code-lead` where it has one; `radius-code`, padding `space-2-5` × `space-3` |
| Text | `code`, `code-text`; `code-keyword`, `code-string` and `code-comment` for syntax. No wrapping: the block scrolls sideways with its own scrollbar (9.5) |
| Language | `caption`, `code-muted`, at the top right, shown with the copy button |
| Copy | A `copy` icon button (`size-tool`) at the top right, shown on hover and focus; swaps to `check` (§8.6 `copy`). It sits on `code-bg`, so its icon is `code-muted` at rest and `code-text` on hover and press (over `bg-hover` and `bg-pressed`); its focus is `ring-focus`, whose `bg-app` halo carries it on any card |
| Scrollbar | As 9.5, except the thumb is `code-muted` while hovered or dragged |

**Highlighter (borrowed `highlighter`, if G1 approves it). Wrapper sets:** its scopes mapped to `code-keyword`, `code-string` and `code-comment`, everything else `code-text`; no other colours. Elevation: none. Motion: §8.6 `copy`. Icons: `copy`, `check`.

#### Typing indicator

A line `layout-typing-line` tall (§5) between the list and the composer, in the reading column (§5), starting where the plate's content starts: three dots, each `size-typing-dot` across with `corner-dot` corners, `space-typing-dot` apart, in `text-muted`, looping as the `typing-dots` variant says (§9.0); then `space-2` later "**Aiko** and **Mateo** are typing…" in `small` at its typing size and typing weight, `text-muted`, with the names at its typing-name weight in `text-secondary` (every D0 page sets the line at `caption`'s size, in the text face, which `small` always is). It is exposed as text but not announced (it would interrupt). When the last person stops, the line fades out with the words it had (row 37), then its space stays empty. Motion: rows 37–38. Icons: none (the dots are drawn by the kit).

### 9.7 People, marks and labels (K18; dot and pill K17)

#### Avatar

| Part | Tokens |
|---|---|
| Shape | `corner-avatar` at every size, `size-avatar-16` to `size-avatar-96`; a `line-avatar` outline in `border-strong`, inside the size, where the identity has one, from `size-avatar-24` up, never in a stack (there `line-stack` is the ring) |
| Picture | Wherever a person's avatar is drawn (messages, threads and replies, member lists, the profile card and full profile, the account strip and the rail, DM rows and the DM header, the people and mention pickers, search, reply quotes, pinned and saved messages, admin tables, header faces; G39): the kit's avatar asks the app's people book, by account ID as it draws, for the person's picture, colour and whether it is you, so a screen builds a face from an ID and a name alone. Decoded and scaled off the main thread at the avatar's own side in device pixels (K22), one cache entry per picture and size. Its download link is asked for in one batch for all the avatars drawn (`media.authorize_downloads`, up to 100 at a time), never one per row or per frame, and the picture is read only once its link is known: until then, the initials. While it reads: the initials still, which the picture then replaces at once (a picture that never had to wait for a link: a `bg-control` block in the avatar's shape, `corner-avatar`). Its bytes are read once, whatever sizes it is drawn at; if it fails: initials, and it is read again once a new link comes or the connection is back |
| Initials | One initial below 28 px, otherwise the first and last words' initials. the avatar initials of the part's §3 (face, weight and size factor), `text-on-avatar`, on the colour they chose, else `avatar-1` to `avatar-16` by a stable hash of the account ID, or `avatar-self` for you |

| Size | Where |
|---|---|
| `size-avatar-16` | The reply quote |
| `size-avatar-20` | Stacks in the channel header and thread summaries, chosen-people chips, the mention picker, search results, pinned and saved messages |
| `size-avatar-row` (**D**) | Sidebar DM rows, line rows, table cells |
| `size-avatar-32` | The account strip, tall rows |
| `size-avatar-message` (**D**) | Messages |
| `size-avatar-64` | The profile popover |
| `size-avatar-96` | The full profile, profile settings |

Screen readers hear "name, presence" unless the name is already beside the avatar. Elevation: none. Density: `size-avatar-row` and `size-avatar-message` are **D**. Motion: none. Icons: none.

#### Presence

A mark at the avatar's bottom-right, sized by §4's table (8 px, the part's `size-presence-row`, or 12, 14 or 18 px) with a ring (2 or 3 px) in the colour of the surface behind it. The mark hangs a quarter of its size (rounded) past the avatar's right and bottom edges, as the identity pages draw it (3 px for a 12-px mark), so it sits on the corner and never covers the initials; its ring is composited with the row's state layer so a hovered, pressed or selected row keeps a clean cut. Each colour holds 3:1 (4.5:1 in high contrast) on every one of those grounds (§2.3).

| Presence | Shape (`round`) | Shape (`square`) | Colour |
|---|---|---|---|
| Online | Filled circle | Filled square | `presence-online` |
| Idle ("Away") | Crescent | A square with its top-left half cut away | `presence-idle` |
| Do not disturb | Circle with a bar across it (the bar in the ring's colour) | Square with a bar across it | `presence-dnd` |
| Offline | Hollow ring | Hollow square | `presence-offline` |

The shape is the `presence-shape` variant (§9.0); square marks take `corner-presence`.

Drawn by the kit, not icons (§8.1). Never colour alone: the shape differs, and the person's accessible name includes it ("Mei Chen, online"). Motion: row 50 (instant). The presence picker uses the same marks at 12 px.

#### Avatar stack

Faces at `size-avatar-20` (or `size-avatar-row`), each overlapping the one before by a quarter of its size, each with a `line-stack` ring in the surface colour. Up to three faces; more are counted beside the stack in `caption` at its count weight, `text-secondary`. Decorative: the control holding it is named instead ("Members, 12").

#### Avatar button

A button the shape of its avatar, its corner the avatar's plus the gutter (concentric corners, §4), with `space-1` of gutter round the avatar, so `ring-focus` (drawn inside) sits in the gutter, never on the picture (v1, as built). Hover: the `bg-hover` layer on the gutter.

#### Count badge and unread marks

| Mark | Tokens |
|---|---|
| Count badge | Height and minimum width `size-badge`, padding `space-1-5` at the sides, `corner-badge`. `micro` (tabular) in `badge-text` on `badge-bg`. "99+" above 99; screen readers hear the exact count. Over a tile or avatar, a `line-badge-ring` ring in the surface colour |
| Unread dot | `size-dot`, `radius-full`, `unread-dot` (a badge without a count) |
| Rail unread pill | §5: a `line-rail-pill` × 8 `unread-dot` bar on the rail's edge |
| Plain count | Where a number is information, not a call (the Inbox shortcut, a tab's total): `caption` at its count weight, `text-muted`, tabular, no pill |

One badge tone: counts of mentions, DMs and things waiting on you (agent approvals) are all `badge-bg` (§2.3). Motion: rows 47–49. Icons: none.

#### Tag and status

| Mark | Tokens |
|---|---|
| Tag | Height `size-badge`, padding `space-1-5` at the sides, `radius-xs`, `micro`. Neutral: `text-secondary` on `bg-control` (checked on every surface a tag sits on, §2.3; on a hovered, pressed or selected row, and on a hovered tinted message, the tag drops its fill and keeps its text). Toned: a status's `-text` on its `-bg` (success, warning, danger, info). Used for "Agent", "Bot", "Owner", "Admin", "Private", "Coming soon", "Expired", file kinds, forum tags. A role's tag starts with its **role dot**: `size-dot`, round, in the role's colour, or `border-strong` for a role with none. A chosen colour is drawn as saved, so when it falls under 3:1 against the surface under the dot, and always in the high-contrast themes, the dot gets a `line-edge` ring in `border-strong` (a per-identity swatch set comes with the role colour picker); the same dot leads the role in the hierarchy and the permission matrix's header. It is decoration: the role's name is always written |
| Forum tag | A neutral tag; its emoji, when it has one, comes first in its text, `space-1` before the name, as an OS emoji glyph at the tag's text size (§8.8). A tag's emoji is free text up to 32 characters, so whatever it holds is drawn as text. Forum tag filters are filter chips (9.7 Chips) with the emoji the same way |
| Status | A `size-dot` dot in a status's `-solid`, then a word in `small`, `text-secondary`, `space-1-5` apart: "Active", "Paused", "Revoked" |

Tags never truncate. Motion: none. Icons: none.

#### Key cap

Minimum width and height `size-badge`, padding `space-1` at the sides, `radius-xs`, `bg-control` with a `line-text` edge in `border-subtle`; `micro` in `text-secondary`. Keys are written the way each OS writes them (§11.2) and spoken as words ("Command K"). Used in tooltips, the shortcut sheet, field triggers and the quick switcher's footer. Built in K16 (`shortcuts::KeyCap`): where its control carries the keys (`aria-keyshortcuts`: tooltips, field triggers) a cap is only drawn; where nothing else names them it is a label spoken as words (`KeyCap::spoken`). The shortcut sheet's rows are options named with their keys in words ("Show keyboard shortcuts, Command Slash"), so their caps are only drawn (K23, 2026-12-10).

#### Chips

| Part | Tokens |
|---|---|
| Chip | Height `size-chip`, `corner-pill`, padding `space-3` at the sides, a `line-edge` edge; text `small`; an icon or face `space-1-5` before the text |
| Filter chip, off | `bg-control`, edge `border-edge`, text `text-secondary` |
| Filter chip, on | `accent-subtle`, edge `accent-border`, text `accent-text`, and `check` at `size-icon-xs` before the text (colour and shape). On a chip with an icon the check takes the icon's place, in its `size-icon-sm` box: one leading glyph, so the chip keeps its width and nothing shifts when it toggles. A chip in a row of short ones without icons (the days of the do not disturb schedule) can keep the check's room while off, for the same reason, and be heard by a longer name than it shows ("Mon", heard "Monday") |
| Picker chip (its value is picked from what it opens: From, In, Date) | As a filter chip, off until something is picked, then on with its value after its label ("From: Mei Chen"), truncated past a menu's least width (§5); `chevron` at `size-icon-xs` at its end, no check. Heard with what it is without one ("From: Anyone"), and that it opens something |
| Removable chip (a chosen person, a chosen role) | `bg-control`, edge `border-edge`, text `text-primary`, a face at `size-avatar-20` first; `x` at `size-icon-xs` at the end. The whole chip is the target that removes it; Backspace in the field before it removes the last |

Hover: `bg-pressed` and edge `border-strong` (§2.2, §4). A filter chip is a toggle button; a picker chip opens a menu or a popover under it. Used by the search overlay's filters, forum tag filters, the inbox's filters and the new-DM picker. Elevation: none. Density: `size-chip` is **D**. Motion: rows 39–41. Icons: `check`, `chevron`, `x`, `filter`, `paperclip`, `calendar`, `at`, `reply`, `add-reaction`.

#### Icon tile and monogram

An **icon tile** is an icon centred on a rounded square: a status's `-text` on its `-bg`, or `text-secondary` on `bg-control` when neutral. Sizes `size-control-sm` or `size-control` (icon `size-icon-md`, `radius-sm`), 40 and up (icon `size-icon-lg`, `radius-md`), per §4. The size decides, not the token: in an identity whose control height reaches 40, a tile at `size-control` takes the large look (owner, 2026-12-10). A **monogram** is letters on a colour (an integration or an agent with no picture): the avatar's initials on a rounded square, `radius-md`. Elevation: none.

### 9.8 Surfaces and feedback (K11, K19)

#### Card, panel and well

| Surface | Fill | Edge | Radius | Shadow | Padding | Use |
|---|---|---|---|---|---|---|
| **Card** | `bg-raised` | `border-edge` | `radius-md` | `shadow-1` | `space-3`, parts `space-3` apart | One thing you can open or act on: a forum post, a pinned message, a thread in the threads inbox, an integration, an approval |
| **Choice card** | As a card; chosen: `accent-subtle` | Chosen: `accent-solid` | `radius-md` | `shadow-1` | `space-3` | A radio option drawn as a card: first run's "Create" or "Join", a channel's kind, an identity |
| **Panel** | `bg-raised` | `border-edge` | `radius-md` | `shadow-1` | `space-3` × `space-4` | A block that only holds others: setting rows, a table, a profile section |
| **Well** | `bg-sunken` | `border-subtle` | `radius-md` | none | `space-3` | Recessed: details under an expandable row, logs, read-only text |
| **Toned panel** (callout) | A status's `-bg` | Its `-border`, and a `line-tone` left bar in its `-solid` | `radius-md` | none | `space-3` | The one block that warns or informs inside content: the kill switch, a legal hold, "Messages here are kept for 30 days" |

- **Clickable cards:** hover lifts to `shadow-2` with a `border-strong` edge (§4.1); pressed adds the `bg-pressed` layer and drops back to `shadow-1`; focus draws `ring-focus` inside. An image at a card's top takes the card's top corners (§4).
- **A card's header** (optional): `heading`, an optional line in `small` `text-muted`, and a `line-divider` rule in `border-subtle` under it.
- **Toned panel parts:** an icon at `size-icon-md` in the `-text` colour (`info-circle`, `circle-check`, `alert-triangle`, `alert-circle`), the text in `small`, `text-primary`, and optional Small soft buttons. A neutral toned panel is `bg-sunken` with a `border-subtle` edge, a `text-muted` bar and a `text-secondary` icon; an accent one `accent-subtle` with an `accent-border` edge, an `accent-solid` bar and an `accent-text` icon (lead, K19, 2026-12-10).
- **A forum post card:** the title in `body-strong`, an excerpt in `small` `text-secondary` clamped to two lines, its tags, and a meta line in `caption` `text-muted` ("👍 14 · 12 replies · 3 h ago": the votes, a 👍 on the first message, §8.8.5, then replies and time); `pin`, active, when pinned. Its menu (a right-click, Shift+F10, the Menu key) has "Open post", then what you may do: "Edit post…" (its author, or who manages the forum) and "Pin post" or "Unpin post" (who manages it), each announced once the server has it.
- **The forum's grid:** two cards to a row in `layout-reading-max`, one in a compact window, `space-2` apart; only the cards near the screen are drawn. The next page loads near the end and goes under what is shown; a post made, moved, pinned or gone moves no other on screen (at the very top, the newest shows). "Loading more posts…", or "Couldn't load more posts." with Try again (never asked again by itself), under the cards. It holds 1,000 posts, then says "These are the first 1,000 posts. Choose tags or another sort to find the others." Who manages the forum has **Manage tags** (`tag`) in the bar, before the sort, once the forum's tags are known. A tag deleted while the grid filters by it leaves the filter. Keys: §11.2, *Card grids*.

Elevation: cards and panels level 1, hovered cards level 2, wells and toned panels level 0. Density: none. Motion: rows 39–41. Icons: per use.

#### Stat tile and chart

A **stat tile** is a card holding a label in `small` `text-muted`, the value in `heading` with tabular figures (numbers are never in the title face, §3.3; while it loads, a skeleton bar at the value's line height, so the tile keeps its height, heard "Members: loading"), and an optional change in `caption`, `success-text` or `danger-text`, with `arrow-up` or `arrow-down` at `size-icon-sm`. **Charts** (borrowed `chart`, workspace overview). **Wrapper sets:** one series in `accent-solid` and a comparison in `border-strong` (people and status colours are not decoration, §2.3); grid lines `border-subtle`; axis labels `caption` `text-muted`, tabular; no animation; and a table of the same numbers for screen readers. Elevation: level 1.

#### Banner

| Part | Tokens |
|---|---|
| Bar | The full width of its pane or window, at least `size-control` tall, padding `space-1` × `space-4`. Fill a status's `-bg` (neutral: `bg-sunken`; accent: `accent-subtle`), a `line-divider` rule in its `-border` (neutral: `border-subtle`; accent: `accent-border`) under it, and above it when it isn't under the title bar |
| Icon | `size-icon-md`, the status's `-text` (neutral: `text-secondary`; accent: `accent-text`) |
| Message | `small`, `text-primary`, `space-2` after the icon; wraps. In short windows (§5.1) it keeps one line, and the full message is its accessible name and tooltip |
| Action (optional) | A Small soft button at the end |

A banner has no `line-tone` bar: its fill and rule carry its tone (lead, K19, 2026-12-10). Announced when it appears: politely, or assertively for danger. Elevation: none. Density: `size-control` and `size-control-sm` are **D**. Motion: row 14 (the connection banner). Icons: `info-circle`, `circle-check`, `alert-triangle`, `alert-circle`, `wifi-off`.

#### Empty state

| Part | Tokens |
|---|---|
| Frame | Centred, at most `size-field-max` wide, with `space-10` round it (`space-12` for a whole window, onboarding) |
| Icon | `size-icon-empty`, `text-muted` (§8.3) |
| Headline | `display` when the state fills a main pane or window; `heading` inside a panel, card or the right panel. `space-3` under the icon |
| Sentence | One, `body`, `text-secondary`, `space-3` under the headline |
| Action | One primary button `space-6` under the sentence; optionally a ghost button beside it |

**An empty conversation** says v1's words for every kind, under one messages glyph (`dm`, standing for v1's `MessagesSquare`): "No messages yet", then "This is the start of #general. Say hello!". A DM or a group DM is named by its title ("This is the start of Aiko Tanaka. Say hello!"; a group by its name, else its people), never a channel's name; a channel not known yet says "this conversation".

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
| Block | A monochrome SVG rectangle sized by layout, `bg-control`, `radius-xs`; `corner-avatar` where it stands for an avatar |
| Shape | Like what it stands for: a message is an avatar block at `size-avatar-message`, a name bar and two text bars at 60–90 % of the line; a chart is its rows (a label bar in the label column, a bar, a value bar); a bar is as tall as its role's font size, centred in the role's line height |
| Group | A container named for what is loading ("Loading messages"), marked busy |

It appears only if loading takes longer than `delay-pending`, so fast loads go straight to content. Skeletons pulse, they never sweep (§7.3 row 62). Elevation: none. Motion: row 62. Icons: none.

#### Spinner

`loader` (§8.6): `size-icon-md` in buttons, rows, fields and the status bar; `size-icon-xl` when it stands alone, always with a text label beside or under it (`small`, `text-muted`); where there is no room for the words (the workspace rail), `size-icon-md` alone, the words its accessible name. Its colour is the text colour where it sits (`text-muted` alone). It appears only after `delay-pending`, and is never full-screen. Motion: row 63. Icons: `loader`.

#### Progress bar

| Part | Tokens |
|---|---|
| Track | `size-progress` tall, `radius-full`, `bg-control` |
| Fill | `accent-solid`, `radius-full`; `accent-text` on a `bg-sunken` ground; `danger-text` when it failed (contrast decides, §10.3) |
| Value (optional) | `caption`, `text-muted`, tabular ("45 %") |

Named, with its value as a percentage. Determinate only: when the length is unknown, use the spinner (v1's sweeping bar is gone). Elevation: none. Motion: row 46.

#### Live line

One line saying what just happened ("Changes saved."), in `small` in a status's `-text` with its icon at `size-icon-sm`; it is a `Status` region, announced politely in every tone, a failure too (lead, K19, 2026-12-10). Motion: none. Icons: `circle-check`, `alert-circle`.

#### Divider

A `line-divider` rule in `border-subtle` across its container. A labelled divider centres a chip label between two rules (as 9.6's day divider).

#### Coming soon

The control is disabled (§10), a neutral tag "Coming soon" follows its label (`space-1-5` after it), and its tooltip says what it will do ("Voice calls are coming soon"). On a choice card the tag sits at the card's top right. Never hidden (owner's rule).

### 9.9 Overlays (K16; menus K15; shortcut sheet K23; emoji picker K20)

| Overlay | Surface | Edge | Radius | Shadow | Padding | Width (§5) | §7.3 |
|---|---|---|---|---|---|---|---|
| Menu | `bg-overlay` | `border-edge` | `radius-lg` | `shadow-3` | `space-2` | 220–320 (lists 280), up to 320 tall (a context menu: the window's height less 8 above and below) | 10 |
| Popover | `bg-overlay` | `border-edge` | `radius-lg` | `shadow-3` | `space-3` | 220–360 | 9 |
| Tooltip | `bg-overlay` | `border-edge` | `radius-xs` | `shadow-3` | `space-1` × `space-2` | up to 280 | 11 |
| Toast | `bg-overlay`, or a status's `-bg` | `border-edge`, or its `-border` | `radius-toast` | `shadow-3` | `space-3` × `space-4` | 360 | 12–13 |
| Dialog | `bg-overlay` over `scrim` | `border-edge` | `radius-xl` | `shadow-4` | `space-6` | `size-dialog-sm`, `size-dialog-md`, `size-dialog-lg` | 6–7 |
| Sheet | `bg-overlay` over `scrim` | `border-edge` on its inner edge | `radius-xl` on its inner corners | `shadow-4` | `space-6` | `size-sheet` | 5 |
| Quick switcher | `bg-overlay` over `scrim` | `border-edge` | `radius-xl` | `shadow-4` | none (its parts pad themselves) | `size-dialog-lg` | 8 |

**Shared behaviour** (`ui-kit::overlay`, as built in v1 and moved onto `Presence`, K6): placed against their anchor and flipped when there is no room, staying 8 px inside the window (toasts `space-4`); focus moves in and returns to the trigger on close; Esc closes the topmost; nothing behind is hovered or scrolled while one is open; a closing overlay is closed at once (inert, out of the Tab order) while it fades (§11.2). In compact windows (§5.1) dialogs go full width less `space-4` each side and sheets come from the bottom.

#### Menu (context menu, dropdown, list box)

| Part | Tokens |
|---|---|
| Rows | Menu rows (9.4): `label` in `text-primary`; icons in the same colour, in a `size-icon-md` column (kept empty when a row has no icon, so labels line up) |
| Chosen | `check` in the icon column |
| Second line (optional) | `small`, `text-muted` (the row becomes tall) |
| Shortcut | At the row's end in `caption`, `text-muted` (plain text, not key caps) |
| Submenu | `chevron-right` at `size-icon-sm` in `text-muted` at the end; it opens beside its row and fades without moving |
| Destructive row | Label and icon `danger-text`; highlighted and pressed it stays `bg-hover` (`danger-text` on `bg-pressed` misses 7:1 in high-contrast dark) |
| Separator | A `line-divider` rule in `border-subtle` with `space-1` above and below, as wide as the rows |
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
| Reason | A disabled control's: why it is disabled (§10.3), on a second line in `small` `text-secondary` |
| Place | `space-1` below its control, centred; above it at the window's bottom |

On pointer hover it shows after `delay-tooltip`; on keyboard focus it shows at once, with no delay (as in v1; §7 row 11). Moving to a neighbour within `delay-tooltip-swap` swaps it at once (the one it replaces goes at once too: one tooltip, never two). Esc hides one (WCAG 1.4.13: dismissible without moving the pointer or focus): the first Esc hides the tooltip and stops there, whether it came from the pointer or from keyboard focus, and the next Esc does what Esc does there (closes the dialog, sheet or menu). A press on its control hides it until the pointer and focus have both left. It never holds controls or takes the pointer. Screen readers don't hear the tooltip itself: its control already carries the same name, keys (`aria-keyshortcuts`) and reason (its description), so it is not an accessibility node. Every icon-only button has one, and every truncated label's tooltip is its full text. Elevation: level 3. Motion: row 11.

#### Dialog and alert dialog

| Part | Tokens |
|---|---|
| Header | Title in `title`; an `x` icon button (`size-icon-button`) at its end (not on alert dialogs) |
| Body | `body`, `text-secondary`; fields per 9.3; sections `space-6` apart. It scrolls between a fixed header and footer, with a `line-divider` rule in `border-subtle` under the header and over the footer only while it scrolls. What finds things in it (the search overlay's field and filters) may stay pinned over it, under the header; the row the keyboard moves to scrolls into view. So does the control focus comes to, by the least scroll that shows it with its label, its hint and what it found (from the top, when they don't all fit); it does so again when those or the body's own height change, and never otherwise, so the wheel isn't fought. A control pressed with the pointer stays under it. When the server refuses what was asked, focus goes from the button to the field it is about, and stays where it is if the person has moved on |
| Notice | Why an action didn't go, or what changed meanwhile, in its tone's `-text`: under the body and over the buttons (`space-4` from each), only while there is something to say. It never scrolls, so it is in sight however long the body is; the body gives it the room. A live region |
| Footer | Buttons right-aligned, `space-2` apart, the primary last |
| Width | `size-dialog-sm` (a question), `size-dialog-md` (a form or a setting), `size-dialog-lg` (pickers, invites); up to 85 % of the window tall |

- Focus starts on the first field, or on the safe choice (Cancel) when the dialog asks a question.
- An **alert dialog** asks one question: `size-dialog-sm`, no ×, a click on the scrim doesn't close it, and a destructive confirmation is a danger button named with its verb ("Leave workspace").
- A busy action keeps the dialog open until it finishes (the loading button, 9.1).
- Workspace settings' held messages ask before either answer, each with an optional reason (the server records it for both): "Approve the message from Tom?", "It's posted in its channel.", confirm "Approve" (primary); "Reject the message from Tom?", "It won't be posted.", confirm "Reject" (danger). Once done, "The message from Tom was approved." (or "rejected.") is said politely and focus moves to the next held line (the last, when it was the last), which shows `ring-focus` like any focused control, or to the list when none are left.
- Dialogs in v2: invite people (a copy field, a people search, invites by email with `mail`), create a channel or category (the name with a `hash` prefix, kinds as choice cards: Text, Forum and Announcement, each saying what it is (an announcement channel, who posts there: "Only admins and moderators post; everyone reads and reacts.", or with Private on "Only you and admins post; the people you add read and react."), and a Private switch, which shows the people picker for its first people), confirmations, the custom status editor (an emoji button, a text field, a "Clear after" select, suggestions as menu rows), the search overlay (below), Edit post and Manage tags.
- **Edit post** (`size-dialog-md`): the title and the tags, as in New post. Save sends only what this person changed (what someone else changed meanwhile stays), and closes at once when that is nothing.
- **Manage tags** (`size-dialog-md`): the forum's tags in their order, each a row of its emoji (a button that opens the emoji picker), its name and a `dots` menu (Move up, Move down, Remove emoji, Remove tag); **Add tag** puts one more at the end, up to 20; "Removing a tag takes it off its posts." Save sends the whole list, or closes at once when nothing was changed; the first name that breaks a rule is marked and focused, and nothing goes. When someone else changes the tags while it is open, "Someone else changed the tags. Save keeps their changes too." shows over the buttons (the dialog's notice, politely), and Save makes this person's changes to the list as it is then: a tag they never saw stays, and only those they removed go. A changed list goes only while the app is connected and knows the tags as they are now; it never waits to be sent later, since an old list would delete what someone added meanwhile. Otherwise the dialog stays open with what was typed and says why (the dialog's notice, an alert in place of the line above, gone once the tags are known again): "You're offline, so the tags aren't saved. Your changes stay here: save again once you're back."; just back, until the forum's page is in, "The tags aren't saved yet: someone may have changed them while you were away. Checking now; save again in a moment." (Save asks for the page again if it failed); and when the connection drops before the answer, "The connection dropped, so the tags may not be saved. Your changes stay here: save again." A move is announced ("Bug, 2 of 6").
- **The people picker** (one for all: a new message, a group's people, Add people to a private channel, a private channel's first people): the search field, those chosen as chips under it (each with its `x`), then a list box of the people found. Why someone couldn't be added ("Mateo: That person has left the workspace.") shows over the dialog's buttons (its notice): the first two, then how many more. A name too long for its chip ends in "…", its `x` always in reach. For a channel only the workspace's members are found, by the names they have there; when everyone found first is in it already it says "Type more of the name to find them." Where those added join what was said before (a group, a private channel), it says above the field that they can read everything already said. The search waits for the typing to pause (`delay-search`) and Enter asks at once; Enter chooses the person at the keyboard's place, Backspace in the empty field drops the last chosen, and Enter in the empty field is the dialog's primary action. Adding goes one person at a time: those added leave the picker, those refused stay with why, and the dialog closes once all are in ("Added Mei.").

Elevation: level 4. Density: none. Motion: rows 6–7. Icons: `x`, `hash`, `lock`, `mail`, `copy`, `user-plus`.

#### Sheet

| Part | Tokens |
|---|---|
| Panel | `size-sheet` wide, full height, from the window's right edge; in compact windows from the bottom, full width and 85 % tall, its top corners `radius-xl` |
| Header | The title in `title`, an `x` icon button, a `line-divider` rule in `border-subtle` under it |
| Content | Scrolls between the header and an optional action bar (9.1) |

The **shortcut sheet** (⌘/) is a sheet: a filter field at the top, groups under `caption` `text-muted` headings, each row the action in `label` and its keys as key caps at the end (`space-1` apart; chords joined by "then" in `caption`); the foot links to Settings → Keybindings. Elevation: level 4. Motion: row 5. Icons: `x`, `search`, `keyboard`.

#### Toast

| Part | Tokens |
|---|---|
| Toast | As the table. Bottom right, `space-4` from the window's edges; a stack, `space-2` apart, newest at the bottom. In the app's window it stands clear of the status bar and of the composers: it never covers what is being typed |
| Tone (optional) | Fill a status's `-bg`, edge its `-border`, and a `line-tone` left bar in its `-solid` (§4); its icon at `size-icon-md` in its `-text`. A neutral toast has no bar and no icon |
| Message | `body`, `text-primary`; wraps |
| Title (optional) | `label`, `text-primary`, one line, over the message, which is then `body` in `text-secondary`, two lines at most |
| Face (optional) | `size-avatar-32` first, for a toast about a person |
| Action (optional) | A Small soft button ("Undo", "View"); at most two, the lesser first as a ghost button ("Mark as read", "Reply"). A toast with a title is itself pressed for what it is about |
| Close | An `x` icon button (`size-tool`) |

Timing (v1, as built): it leaves after `delay-toast`, paused while hovered or while one of its buttons has focus (and `delay-toast-resume` more after), and errors stay until dismissed; at most three, the oldest giving way. It never takes focus; its buttons come last in the Tab order, and Esc on one of them closes the toast and gives focus back. Announced politely (errors assertively), once. **A notification's toast** is the OS notification's stand-in while the app is in front and in use (the keys or the pointer within the last minute): the person's face, "Mei Chen in #design", the message's first two lines, Mark as read and Reply. One notification is shown in one of the two, never both, under the same rules (do not disturb, mutes, levels, the open conversation), and turning Desktop notifications off turns off both. Elevation: level 3. Motion: rows 12–13. Icons: `x`, `circle-check`, `alert-triangle`, `alert-circle`, `info-circle`.

#### Quick switcher

| Part | Tokens |
|---|---|
| Place | A fifth of the window's height from its top, centred |
| Field | `search` at `size-icon-control` in `text-muted`, then the input in `body` with no box of its own (the surface is the field); padding `space-3` × `space-4`; a `line-divider` rule in `border-subtle` under it |
| Results | Line rows (9.4) with padding `space-2` round the list: a channel's kind glyph (§9.5, a private forum's `lock` after its name) or a face, the name in `label`, the workspace in `small` `text-muted`, an unread dot or count badge at the end. Groups ("Recent", "Channels", "People") under `caption` `text-muted` headings. The current row is `bg-hover`, and is scrolled into view as ↑ ↓ move it. "Recent" is kept from one run to the next |
| Footer | Hints in `caption` `text-muted` with key caps ("↑ ↓ to move · ↵ to open · esc to close"), padding `space-2` × `space-4`, a `line-divider` rule in `border-subtle` above |

Choosing a result closes it at once (row 8). Elevation: level 4. Density: `size-row-line` is **D**. Motion: row 8. Icons: `search`, `hash`, `forum`, `lock`.

#### Search overlay

A dialog at `size-dialog-lg`, up to 85 % of the window tall:
- **Field:** a search field (9.3) whose icon sways while it waits. It searches as you type (`delay-search`), one search at a time and at most one a second, and at once with Enter, a filter or a recent search, which take the place of the one on its way. The field and the filters stay over the results as they scroll.
- **Filters:** a row of chips under it, `space-2` apart, which read and write the field's own words (`from:@mei in:#design has:link after:2026-12-01`), so the two never disagree. Picker chips: "From" (`user`: you, or a person found by name), "In" (`hash`: a channel or a conversation found by name) and "Date" (`calendar`: Any time, Today, This week, This month, or after or before a day in a calendar). Filter chips: "Has a link" (`link`), "Has a file" (`paperclip`), "Has an image" (`photo`) and "Mentions me" (`at`: coming soon, disabled with why, until the server can search for it). `filter` ("More filters") opens the rest: From me, Is pinned, Clear filters.
- **Nothing typed:** "Recent searches", the last ones this person made on this device (each a row that searches again, `history` before it), then a tip on how searching works. They are kept from one run to the next, are never sent, and go at sign-out.
- **Results:** grouped by channel under a heading row (`hash` and the channel in `label`, the date in `caption` `text-muted`). Each result is a tall row: a face at `size-avatar-20`, the author in `small`, the time in `caption` `text-muted`, and the excerpt in `small` clamped to two lines, with matched words marked on `bg-highlight` (`radius-xs`). The current result is `bg-hover`, and is scrolled into view as ↑ ↓ move it. **More results** loads the next page, up to 200 results, then the end says to narrow the search.
- **Opening a result** jumps to the message in context (row 22: in the middle of its list, a reply inside its thread) and closes the overlay.
- **No results:** an inline empty line ("No results for "rail spacing". Try fewer words."; with filters alone, "No messages match these filters. Try fewer of them."), and Clear filters when filters are on.

Elevation: level 4. Motion: rows 6–7, 22; §8.6 `search`. Icons: `search`, `filter`, `user`, `hash`, `paperclip`, `calendar`, `at`.

#### Emoji picker

A popover (row 9), `size-emoji-picker-width` wide and `size-emoji-picker-height` tall (in short windows, the window's height less 16), padding `space-3`, holding, top to bottom:
- **a search field** (no sway: it filters a local list), focused when the picker opens;
- **category tabs:** icon tabs at `size-tool`, `space-0-5` apart (`clock`, `smile`, `user`, `paw`, `food`, `car`, `ball`, `bulb`, `heart`, `flag`, §8.8.4) with the selected bar of 9.2's tabs (row 44); each tab's tooltip and accessible name is its category;
- **the grid:** 9 columns of `size-emoji-cell` cells, each emoji at `size-emoji-picker` (stills), under a heading per category (`caption`, `text-muted`, `space-2` above and `space-1` below). Hover and the keyboard's cell: `bg-hover`, `radius-sm`, at once (row 58); the keyboard's cell also shows `ring-focus`. It fills the height left and scrolls;
- **a preview footer:** a `line-divider` rule in `border-subtle` above, padding `space-2`; the hovered or keyboard emoji at `size-emoji-preview` (looping while the pointer rests on its cell, or playing once when the keyboard reaches it, §8.8.3), its name in `small` and its shortcode in `caption` `text-muted`; with nothing hovered, the first emoji of the grid;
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
| Name emphasis | Unread: `text-primary` at `label`'s unread weight (nav rows). Dimmed: `text-muted` (muted channels, offline people) |

Any role can be made a screen-reader label with an ID (`text::readable`). Quote, code block and key cap are 9.3, 9.6 and 9.7.

#### Headings

| Heading | Type and colour | Level |
|---|---|---|
| Page title | `title`, `text-primary`; an intro under it in `small` `text-muted`, `space-1-5` apart | 1 |
| Section | `heading`, `text-primary`; an optional line in `small` `text-secondary`; the section is a named group | 2 |
| Group label | `caption`, `text-muted`, lined up with its column (over list rows, inset like the rows' text) | none (it names its group) |
| Onboarding headline | `display`, `text-primary` | 1 |

#### Pages

- **A settings page:** at most `layout-content-max` wide and centred, with `space-8` above and below and `space-6` at the sides; form sections `space-6` apart and page sections `space-8` (§5).
- **Onboarding screens** (server picker, sign in, username, join by invite, first run, update required): a centred column `size-dialog-md` wide on `bg-app`, `space-16` from the top in any window that isn't short (560 px high or more), `space-12` in a short one (§5.1). A `display` headline; one or two `body` sentences in `text-secondary`; then the primary action, full width.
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
| Join by invite: accept; sign in then join; an invite link opened from outside the app (`kizuna://<server>/invite/<code>` or the server's own `https://<server>/invite/<code>`, whose page offers "Open in Kizuna" and "Get Kizuna"), or one for another server, said under the field | Onboarding page, card with a workspace tile, buttons; in the main pane, "Create a workspace"'s join section is the same join, its preview card before Accept invite |
| First run: create, join or discover (Browse communities opens Discover); Not now | Onboarding page, choice cards (`plus`, `user-plus`, `compass`), secondary button (`compass`), ghost button |
| Workspace rail: icons, unread dot, mention badge, drag to reorder, add or join | Rail (9.5), tile, unread pill, count badge, reordering (9.4) |
| Sidebar: header menu, search trigger, shortcuts, categories, channels, DMs with presence | Sidebar (9.5), menu, field trigger, nav rows, section header, count badge, avatar, presence, account strip |
| Main pane | Message list, pane header |
| Right panel: thread, members, details, pins, files, profile | Right panel (9.5), pane header, message rows, line rows, group labels, cards, file cards, panels, avatar |
| Status bar: connection pill, RTT, sync state, slow down | Status bar (9.5), status dot, spinner |
| Channel header: name, topic, members count, pins, call (later), details | Channel header (9.5), avatar stack, icon buttons, coming soon |
| Message list: day dividers, "New messages", grouping, hover toolbar, edited, deleted, system messages, reply quote, thread summary, reactions, attachments, link cards, code blocks, mentions, jump to present | 9.6: every entry; hover toolbar (9.1); rich text (9.3) |
| Typing indicator | Typing indicator (9.6) |
| Composer: rich text, mentions, emoji, attachments with progress, edit and reply modes, slow mode, no permission, offline queued; rules screening's "Before you post" step in its place until the newcomer agrees | Composer, rich text, pickers, upload tile, progress bar (9.3, 9.8); the step: a region with an accent callout (`shield`), a secondary button (`hash`, Open #rules) and the primary Agree to the rules, an inline error |
| Thread panel; threads inbox | Right panel, message rows; cards or tall rows, tabs |
| DM list; new DM or group DM picker | Line rows, search field; dialog, removable chips, list box |
| Forum channel: posts, tags, sort; edit post, manage tags | Cards (forum post), tags, filter chips, select (`sort`); dialogs, text fields, emoji picker, menu |
| Member list: grouped by role, lazy | Line rows in a fixed-height list, group labels, presence |
| Profile popover; full profile | Popover; right panel, avatar 96, panels, buttons |
| Custom status editor; presence picker | Dialog, emoji button, text field, select; menu (9.9) |
| Quick switcher | Quick switcher (9.9), key caps |
| Search overlay with filters and results in context | Search overlay (9.9) |
| Emoji picker | Emoji picker (9.9, §8.8.4) |
| Invite modal; create channel or category; confirmations | Dialogs, copy field, choice cards, coming soon, switch; alert dialog |
| Inbox: mentions, replies, reactions; invites received ("Mei invited you to Tea Circle", View invites) with their list, Accept and Decline | Pane header, filter chips (`at`, `reply`, `add-reaction`), "Preview a notification" (a ghost button, `bell`: a sample toast), the actions under the chips where one row is too narrow and as icon buttons in a compact window, tall rows of one height in a virtual list that loads older pages as it is scrolled (up to 5,000 rows, then it says so), plain count, empty state; an accent callout (`user-plus`) over the list, a large dialog of cards with a workspace tile, Accept (primary) and Decline (secondary), skeletons, an inline error and empty state |
| OS notification | Drawn by the OS; while the app is in use, a toast (9.9). It names the person, or where it happened while their name isn't known, never "Someone". Pressed, it opens the message in its place, centred and marked, in its thread if it is a reply; Reply also puts the keys in that composer. What can't be opened (deleted, left, offline, signed out) opens the Inbox with a warning toast saying why, never another channel |
| DND schedule | Settings page, setting rows, switch, time fields, a filter chip for each day (one Tab stop, ← → between them); times, days and urgent mentions are disabled while it is off; a Save that didn't go says why over the buttons and keeps the form |
| Settings, user: profile (picture made square and small on the device then uploaded, with its progress; "Picture saved." once the profile has it, then drawn from the server's copy; an upload given up on or a picture the profile refuses says why with Try again; the initials' colour from a select, "Your initials on teal"; the avatar's initials follow the name as it is typed; display name, pronouns, title; the username read-only with Copy; time zone from a list with each zone's offset now; Save sends only what changed, each field checked beside it, and edits made while it is on its way are kept), sessions (revoke), notifications (with the email digest: never, daily or weekly at 8:00 local, synced), appearance (identity, mode, contrast, density, font size), accessibility, keybindings (two-key sequences), privacy (export with its download's progress bar and "X of Y", delete, consents), security activity | Side navigation, pages, panels, setting rows, switches, selects, segmented controls, avatar, tall rows (`device-desktop`, `device-mobile`, `world`), key caps, alert dialogs, danger buttons, expandable rows |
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
5. **The focus ring:** `ring-focus`, inset, when focus came from the keyboard, or after a click too while **Always show focus rings** is on (§11.1).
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
| **Focus-visible** | Focus came from the keyboard | `ring-focus`: a `line-focus` ring in `focus-ring` over a `line-halo` halo in `bg-app`, inside the control; a bordered control's edge turns `focus-ring` too. Never shown for a pointer click, unless **Always show focus rings** is on (§11.1): then any focus shows it, under the pointer and pressed too | Row 41: instant |
| **Selected** | The current item of a set (the open channel, a chosen row) | `bg-selected` with `text-primary`; nav rows at `label`'s selected weight | Instant (row 18) |
| **On, chosen, checked** | A toggle's or choice's value | Checkbox, radio, switch: `accent-solid` with `text-on-accent`. Toggle buttons: `bg-selected` with `accent-text`. Filter chips, your reaction, choice cards: `accent-subtle` with `accent-border` (your reaction `accent-edge`, choice cards `accent-solid`) and `accent-text`. Segmented: the raised plate. Tabs: the bar | Rows 42–44, 51 |
| **Current** | The keyboard's row in a list whose focus stays in a field | `bg-hover`, never `bg-selected` | Instant |
| **Disabled** | It can't be used now | Text and icons `text-disabled`; edges `border-subtle`; primary and danger fills fall back to `bg-control` (the other styles keep their fill); no shadow, no hover, no ring; the not-allowed cursor | Instant |
| **Loading** | Its action or content is on its way | Controls: busy, the label hidden (width kept), `loader` after `delay-pending`, presses ignored, focus kept; a busy control keeps hover and its tooltip but never shows pressed, and takes the arrow cursor. Content: skeletons after `delay-pending`. Search fields: the sway | Rows 62–63; §8.6 `search`, `loader` |
| **Error** | Its value or action failed | Fields: edge `danger-solid`, the error line (9.3). A failed message: `danger-bg` tint. A failed upload: `danger-solid` fill. Inline errors in `danger-text` with `alert-circle`, under the part the failed change came from (a list, a section, an editor, a form, or just above an action bar), never only at the top of a long page | Row 28 |
| **Read-only** | It can be read and copied but not changed | Fields keep `bg-sunken` with a `border-subtle` edge (not `border-control`, which says "editable"); text `text-primary`, selectable; still a Tab stop; a copy button where copying helps. The composer becomes its read-only strip (9.3) | None |
| **Dragging** | An item is being moved | In its place: a placeholder, `bg-control` in the item's shape and radius, its content hidden. The preview under the pointer: the item drawn on `bg-overlay` with a `border-subtle` edge at `shadow-4`, no scale. Where it will land: the gap opens (lists) or a `line-selected` drop line in `accent-solid` (editor blocks). A group it would join (a category) shows the `bg-hover` layer | Rows 64–65, 67 |
| **Dropped** | The item has landed | **The drop tint:** `accent-subtle` on the item's row, settling back to its resting fill (or `bg-selected` when it is the open channel). Rail tiles show no tint (they are filled) | Row 66 |

### 10.3 Per family

What each state looks like in each family. "Layer" means the `bg-hover` or `bg-pressed` state layer; "ring" means `ring-focus`.

| Family | Hover | Pressed | Focus | Selected or on | Disabled | Loading | Error | Read-only |
|---|---|---|---|---|---|---|---|---|
| Primary and danger buttons | `accent-solid-hover` / `danger-solid-hover` | Same fill; `shadow-pressed` | Ring | n/a | `bg-control`, `text-disabled`, no shadow | Label hidden; `loader` in `text-on-accent` / `text-on-danger` | n/a | n/a |
| Secondary button, select | Layer | Layer; `shadow-pressed` | Ring | Toggle: `bg-selected`, `accent-text`; under the pointer, content `text-primary` | `bg-raised`, edge `border-subtle`, `text-disabled`, no shadow | As above; `loader` in `text-primary` | Select: edge `danger-solid` | n/a |
| Soft and ghost buttons, icon buttons | Layer; content `text-primary`. Soft: `bg-pressed` replaces the fill | Layer. Soft: `bg-hover` over `bg-pressed` | Ring | Toggle: `bg-selected`, `accent-text`; under the pointer, content `text-primary` | `text-disabled`, no layer | As above | n/a | n/a |
| Links | Underline | `bg-pressed` behind the text | Ring in the `space-1` gutter | n/a | `text-disabled`, no underline | n/a | n/a | n/a |
| Text fields, field triggers | None (the I-beam cursor); triggers: edge `border-strong` | None | Ring; edge `focus-ring` | n/a | `bg-sunken`, edge `border-subtle`, text `text-disabled` | Search sway | Edge `danger-solid`; error line | Edge `border-subtle`; selectable |
| Composer | None | None | Ring; edge `focus-ring`; stays `shadow-2` | n/a | Send only (empty, slow mode) | Upload tiles' bars | Upload tile errors | The read-only strip |
| Checkbox, radio | Empty: `bg-hover` replaces the box's `bg-sunken`, laid on the surface; checked: `accent-solid-hover` | As hover | Ring round the box | `accent-solid`, mark `text-on-accent` | Box edge `border-subtle`, fill `bg-control`, mark and label `text-disabled` | n/a | Box edge `danger-solid`; error line | Shown as text ("On") instead |
| Switch | Off: `bg-hover` replaces the track's `bg-sunken`, laid on the surface; on: `accent-solid-hover` | As hover | Ring round the track | Track `accent-solid`, knob `text-on-accent` | Track `bg-control`, edge `border-subtle`, knob `text-disabled` | n/a | n/a | Shown as text instead |
| Segmented control, tabs | Layer; tab label `text-primary` | Layer; the selected tab keeps hover's | Ring on the option or tab | Raised plate / the bar, `text-primary` | `text-disabled` | n/a | n/a | n/a |
| Rows (nav, menu, line, tall, table) | Layer; nav text `text-primary` | Layer | Ring inside the row | `bg-selected`, `text-primary`; current `bg-hover` | `text-disabled`; in menus still reachable by arrows | Skeleton rows | Toned text in the row | n/a |
| Message plate | `bg-hover`; hover toolbar | n/a (the plate isn't a button) | `bg-hover` and the ring (keyboard place) | n/a | n/a | "Sending…" | `danger-bg` tint | The tombstone |
| Cards | `shadow-2`, edge `border-strong` | Layer; `shadow-1` | Ring | Choice card: `accent-subtle`, edge `accent-solid` | `text-disabled` content, no shadow change, "Coming soon" tag | Skeleton card | Toned panel inside | n/a |
| Chips and reaction chips | `bg-pressed` (filter chips) / layer (reactions); edge `border-strong` | `bg-pressed` with the layer | Ring | `accent-subtle`, `accent-border` (your reaction `accent-edge`), `accent-text` | `text-disabled` | n/a | n/a | n/a |
| Rail tiles | Layer on the tile | `bg-pressed` layer | Ring inside the tile | `accent-solid` (initials) and the active pill | n/a | n/a | n/a | n/a |

- **Disabled controls** are skipped by Tab and ignore the pointer, but screen readers list them as unavailable, and a tooltip on hover says why when permissions or a missing server part are the reason (v1, as built). Inside menus, list boxes, tabs and toolbars, a disabled item stays reachable by the arrow keys so it can be read, but does nothing.
- **Soft button and toggles: contrast decides (K12, 2026-12-10).** A soft button's hover and pressed states don't layer over `bg-control`: laid over it, pressed text falls to about 6.2–6.8:1 in high-contrast dark, under its 7:1. Hover replaces the fill with `bg-pressed` and pressed lays `bg-hover` over that, which passes in every theme. A toggle that is on shows `accent-text` at rest, but under the pointer its content is `text-primary`, because `accent-text` over a layer on `bg-selected` fails in several themes.
- **Switch: contrast decides (K13, 2026-12-10).** The off knob (`border-control`) must keep 3:1 against its track. Laid over the track's `bg-sunken`, the hover layer drops it under 3:1 in one identity's light theme, so an off switch's hover replaces the track's fill with `bg-hover` laid on the surface under it (as the soft button's hover does), which passes in every theme.
- **Checkboxes, radios and tabs: contrast decides (K25, 2026-12-18).** An edge is seen on the control's own fill as well as on the surface around it, and GPUI paints it over that fill. A box's `border-control` edge must keep 3:1 against its fill: laid over the box's `bg-sunken`, the hover layer drops it to 2.95:1 and the pressed layer to 2.66–2.88:1 in light themes, so an empty box's hover replaces its fill with `bg-hover` laid on the surface (as an off switch's track), at least 3.17:1 on the page, and pressed is as hover. In the permission matrix the cell under the pointer already shows `bg-hover`, and a box's own layer on it would fall to 2.82:1, so an empty box there keeps its `bg-sunken` (3.32:1 and more). A selected tab's bar (`accent-solid`) is seen against its tab: on the `bg-pressed` layer it falls to 2.86:1 in one identity's light theme, so the selected tab keeps `bg-hover` pressed (3.16:1 and more), as a destructive menu row and the calendar's today do. A focused control's edge, which turns `focus-ring`, lies over the ring and its `bg-app` halo, so it is held to the ring's pairs, not to the fill under the halo.
- **Rail tiles and chips: contrast decides (K18, 2026-12-10).** A workspace tile's initials take no state layer: over its hue or `accent-solid`, `bg-hover` or `bg-pressed` drops them under their minimum in high-contrast dark, and in one identity's light theme when selected. So a workspace tile, picture or initials, shows hover by its tooltip alone, and pressing it only flattens its sticker (`shadow-pressed`); the DM, Discover and Add tiles take the layer, their glyph `text-primary`. A chip takes the soft button's rule (hover: `bg-pressed` in place of `bg-control`; pressed: `bg-hover` over that). A filter chip that is on lays one `bg-pressed` layer over `accent-subtle`, hovered and pressed alike: a second layer drops `text-primary` to about 6.97:1 in one identity's high-contrast dark. Under the pointer a chip's content, and that of your own reaction chip, is `text-primary`, because `accent-text` over `bg-pressed` on `accent-subtle` fails in several themes.
- **Presence marks: contrast decides (K18, 2026-12-10).** Checked on every ground their ring is cut into, hovered and pressed rows included (§2.3), some presence colours fell under 3:1 (4.5:1 in high contrast), the hardest ground being a pressed selected row. Each moved by the least lightness that passes everywhere, keeping its hue and chroma (exact values in each identity part, §2): `presence-online` darker by 0.005–0.045 in light and high-contrast light, lighter by 0.005–0.03 in high-contrast dark; `presence-idle` darker by 0.05–0.085 in light and 0.01–0.05 in high-contrast light; `presence-dnd` lighter by 0.075–0.12 in dark and 0.05–0.095 in high-contrast dark, darker by 0.01 in one high-contrast light; `presence-offline` darker by 0.03–0.07 in light and 0.03 in one high-contrast light, lighter by 0.015–0.04 in dark and 0.06–0.085 in high-contrast dark (OKLCH L). Where a mark no longer matches its status solid, the mark wins.
- **A soft button on a status fill keeps its hover fill when pressed (K16, owner, 2026-12-10).** On a toast's or banner's `-bg` (`Button::on_tone`), pressed stays `bg-pressed` over the fill instead of laying `bg-hover` over it: `text-primary` on `bg-pressed@<status>-bg` is a pair the tokens check, and on `bg-hover@bg-pressed@<status>-bg` it isn't.
- **Loading** never blocks the whole window: there is no full-screen spinner.
- **Errors** are announced assertively, and always say what happened and what to do (§12).
- **Progress bar: contrast decides (K19, 2026-12-10).** A failed bar's fill must keep 3:1 against its `bg-control` track. `danger-solid` on the track falls to 2.96:1 over `bg-app` and 2.67–2.85:1 over `bg-raised` in dark themes, so the failed fill is `danger-text`, at least 5.05:1 on the track in every theme (8.5:1 and more in high contrast). A live line that reports a failure is still announced politely (9.8).
- **Upload tile: contrast decides (S5, 2026-12-17).** The tile is `bg-sunken`, so its bar's track is `bg-control` over it, and `accent-solid` there falls to 2.86:1 in one identity's light theme: an uploading bar on a sunken ground fills with `accent-text`, which keeps 3:1 on that track in every theme (4.5:1 in high contrast). The bar shows how far the upload is, so it is a UI part, not decoration. The tile's "Try again" link (`accent-text`) keeps `bg-hover` pressed: on `bg-pressed` over `bg-sunken` it falls to 4.29:1 in the same theme (the calendar's today does the same).

### 10.4 Screen states

The seven states every screen draws (loading, empty, populated, error, offline, reconnecting, permission denied) are 9.8's screen-state frame. Offline and reconnecting keep the content readable from the cache, with the connection banner (9.5) above it.

## 11. Accessibility and keyboard

Accessibility is a requirement, not a polish pass: every component is keyboard-operable and named for screen readers **when it is built**, and the checks below prove it (focus-order walks and accessibility-tree checks through GPUI's AccessKit integration). The rules marked "as built" were learned building v1 and stay.

### 11.1 Standards

- **WCAG 2.2 AA everywhere.** Both high-contrast themes meet 7:1 for text and 4.5:1 for UI shapes (checked by `palette.py`, §2.3).
- **Targets** are at least 24 × 24 px (WCAG 2.5.8) in both densities, every window size and every identity. Controls are `size-control` and rows `size-row-nav` or taller (each part's values, never below 24); anything drawn smaller gets a 24 × 24 hit area (§4).
- **Colour is never the only signal:** presence has shapes, unread has weight and the dot, mentions have the bar and the pill, errors have an icon and words, links in text are underlined, a filter chip that is on has a check.
- **Dragging is never the only way** (WCAG 2.5.7): every reorder has keys and menu items (9.4), splitters have keys (§5), and uploads have the attach button.
- **The OS settings are followed:**
  - **Reduce motion:** §7.2.5. Read from the OS at start and whenever a window becomes active. The **Animate emoji** switch (§8.8.3) adds a choice for emoji alone: off, no emoji plays, whatever the OS says.
  - **Increase contrast:** contrast set to System switches to high-contrast light or high-contrast dark, following the mode; choosing Standard or High wins (§0).
  - **Text size:** the whole type ramp scales from 90 % to 130 % (§3.2), following the OS size where the OS has one for apps, or the person's own choice: **⌘+ / ⌘−** step 10 %, and **⌘0** goes back to the default (the OS size, else 100 %). The choice is synced: every device follows it, ⌘0 too (as built, batch 6a). Spacing doesn't scale; rows grow with their text (minimum heights, never fixed ones).
  - **Reduce transparency** is not read: Kizuna has no window vibrancy and nothing see-through to reduce (owner, 2026-12-08).
- **The person's own, in Settings → Accessibility** (synced to every device, applied at once in every window, all through the kit; owner, D7, 2026-12-18):
  - **Always show focus rings** (off by default): focus shows `ring-focus` after a click too, not only from the keyboard, on every control, row, list, grid and field the kit draws, and stays under the pointer and while pressed. Off, the ring is the keyboard's alone (§10.2).
  - **Underline links** (off by default): every link is underlined at rest, standalone and plain links included (an author's name, a reply quote, a thread summary, "View full profile"). Off, links in running text (a message, a paragraph, a system message) are still always underlined (WCAG 1.4.1) and the rest underline under the pointer (§9.1 *Link*).
  - Both are switches (a Tab stop each, Space flips one, heard as a switch with its state).
- **Person-coloured names** (an option, off by default) are checked for contrast on every message surface like any other text (§2.3), and colour is never their only difference: the name is always written.

### 11.2 Keyboard model

| Mechanism | Behaviour |
|---|---|
| **Regions** | **F6 / Shift-F6** cycle the panes: workspace rail → sidebar → message list → composer → right panel. Each pane remembers its last focused item. A collapsed sidebar or a sheet is still reachable with F6 (§5.1) |
| **Tab order** | Within a pane, Tab and Shift-Tab follow visual order. Composite widgets (lists, menus, the rail, tabs, segmented controls, radio groups, toolbars, grids) are **one Tab stop** with **roving focus** inside |
| **Roving focus** | Arrow keys move, Home and End jump, type-ahead letters find (channels, people, menu items), Enter and Space activate |
| **Message list** | One Tab stop. ↑ ↓ move between messages (arriving starts at the newest on screen); Page Up and Page Down by a screenful less one; Home and End to the oldest loaded and the newest; the view scrolls only when the message isn't wholly in view. Enter (or Shift+F10, the Menu key) opens its actions menu (§9.6); R reply, T thread (opened, or started), E edit (yours), + its quick reactions (at 20 different reactions it announces the limit instead, §8.8.5), → into its reactions bar (a toolbar: ← → move, Enter or Space toggle, Esc back to the message), P pin or unpin, Delete or Backspace (yours, or anyone's where you manage messages, with a confirmation; yours that failed to send: deleted at once). These keys act only while the list itself (or a thread's root, §9.6) has focus: a control inside a row keeps its own. Esc returns to the composer where you may post; where you can't, it goes on as elsewhere (as built) |
| **Card grids** | One Tab stop (a forum's posts). ← → move a card, ↑ ↓ a row, staying in the column (the last card when the row under is shorter); Home and End to the first and last, letters to a title; the card scrolls into view. In one column ↑ ↓ move a card. Shift+F10 or the Menu key opens the card's menu under it |
| **Overlays** | Focus moves into the overlay and returns to its trigger on close. Esc always closes the topmost. Only modals (dialogs, sheets, the quick switcher) trap Tab and F6. While a menu, popover, dialog or sheet is open, nothing behind it is hovered, clicked or scrolled; a click outside closes it (except an alert dialog). Overlays stack in the order they opened (a menu opened from a dialog sits over it); toasts sit over them all, tooltips over everything. A closing overlay fades out (§7.3) but is closed at once: focus is already back, the window behind takes the pointer and the wheel again, and Tab never lands in it (as built) |
| **Visible focus** | Always `ring-focus` for keyboard focus, the composer included; never removed, never clipped, never colour alone (it is a shape). Pointer clicks show no ring, unless the person turned on **Always show focus rings** (§11.1) |
| **No traps** | Outside modals, focus can always leave a widget with Tab, F6 or Esc |
| **Shortcuts** | One registry: every shortcut is rebindable (Settings → Keybindings), conflict-checked, shown in tooltips and menus, and listed on the **⌘/** sheet. Core set: ⌘K quick switcher · ⌘F search · ⌥↑ ↓ previous or next channel · ⌥⇧↑ ↓ previous or next unread · ⌘⇧A threads · ⌘⇧I inbox · ⌘⇧K all direct messages · ⌘N new message · ⌘. right panel · ⌘⇧D sidebar · ⌘, settings · ⌘/ shortcuts · ↑ in an empty composer edits your last message · Esc marks read or closes |
| **Reordering** | Every item that can be dragged (a rail tile, a channel, a category, a pin, a role) has "Move up" and "Move down" in its menu. On the rail and in the role hierarchy, ⌥⇧↑ ↓ also move the focused item (as built) |
| **Rebinding rules** | A new binding is refused when it collides with another shortcut in the same key context (the same keys, or a sequence that starts with the other's keys, or the other way round), isn't a real key, or is a plain character without ⌘, Ctrl or ⌥ (it would swallow typing). A binding may be a sequence of two keystrokes (`⌘K ⌘J`): the recorder shows the first key and waits for a second; Enter, or a second's pause, keeps the first alone. Esc stops recording and Tab leaves it; the new keys, and a reset, are announced politely (as built, batch 6a). `secondary-` means ⌘ on macOS and Ctrl elsewhere; key caps follow each OS (`⌘/` against `ctrl-/`) |
| **Lost focus** | When a pane disappears with focus inside (the sidebar collapsing in a narrow window), focus moves to the main pane, never to nowhere. When only what had focus goes and its pane stays (another workspace opened, its row gone), focus stays in that pane, on what the pane last had or its first control; with no control left (a composer that became read-only), on the pane itself |
| **Windows** | The ⌘/ sheet and other modals open inside the window that asked for them. The shortcut registry and the theme are app-wide; focus, F6 regions and open overlays belong to each window, so several windows work independently |

### 11.3 Screen readers (VoiceOver, Narrator and NVDA, Orca)

| Part of the UI | Exposed as |
|---|---|
| Workspace rail | A list of workspaces; each item its name and unread state ("Rust Tokyo, 3 mentions") |
| Sidebar | A tree: sections (expanded or collapsed) → channels with their name, privacy, unread state, mention count and muted state ("launch-plan, private, 2 mentions") |
| Message list | A list with **position in set** ("message 3,412 of 100,000", without materialising every row: only rows on screen are in the tree, each with its position in the whole channel). The keyboard's message is the list's **active descendant**, read as focused while focus stays on the list. Each item: author, time, content, edited, its state ("sending", "couldn't send"), a reactions summary ("3 reactions: party popper 12, you reacted; red heart 4; eyes 1") and the thread summary |
| Reactions | The bar is a toolbar named "Reactions". Each chip is a toggle button: "party popper, 2, you reacted" (pressed when yours), with who reacted as its description ("Aiko and you reacted with party popper", §8.8.5). An emoji the build doesn't know is named by its characters. The add chip is "Add reaction"; at 20 reactions it is unavailable, with the reason as its description |
| Composer | A multi-line text field with its value, caret and selection (synthetic text-run children), placeholder, and its state as its description: slow mode with the seconds left, or that what you send waits for the connection. An open list's options are its children, the highlighted one its active descendant. Where you may only read, the composer's region says so |
| Presence | Part of the person's name ("Mei Chen, online"), never a colour alone |
| Buttons and icon buttons | Role button, its name and its shortcut (`keyshortcuts`); toggles report pressed |
| Menus, dialogs, toasts | Proper roles; dialogs are modal. Toasts and new messages are announced **politely** (they never interrupt typing); errors are announced assertively |
| Live regions | "Copied", "Searching…", "Saved", the connection's state and slow mode are announced politely. What the app says without a place of its own ("You're @ada.", "Joined Rust Tokyo.", a shortcut changed, a setting saved) goes to **one live region on the window's root**, so it is heard on every screen, onboarding included: politely as a status, urgently as an alert; each announcement is its own node, so the same words twice, or two in one moment, are all heard, and it is taken away after `delay-toast`; on the main screen the connection's changes are left to the status bar's polite label, so they are said once (as built, batch 6a). Icon moments are never announced (§8.3): their words are |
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

Kizuna's voice is a friend who is good at this: **warm, calm and plain**. It says what happened and what to do, in everyday words, and then gets out of the way. It never rushes, scolds or celebrates for you.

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
| Empty | An invitation, warm | "No messages yet. This is the start of #general. Say hello!" · "Nothing in your inbox. Mentions and replies will land here." |
| Waiting | Calm, present tense | "Sending…" · "Waiting for your browser…" · "Taking longer than usual." |
| Success | Quiet, often silent | "Saved" · "Copied" |
| Error | Plain, kind, with a way out | "Couldn't send. Try again." · "Couldn't load this channel. Check your connection and try again." · "Couldn't load the first unread message." (said when the jump pill's page fails; the pill stays, so pressing it again is the way out) |
| Offline | Reassuring: nothing is lost | "You're offline. Messages will send when you're back." · "Can't connect to the server. Messages will send once it's back." |
| Permission | Clear about who can help | "You can read #deploys but not post. Ask an admin of Kizuna Core." |
| Destructive question | Direct, with the cost | "Leave Kizuna Core? You'll need a new invite to come back." |
| Limits | Factual, with the next step | "Slow mode is on. You can send again in 12 s." |

## 13. From language to code

This document is the source; code follows it. A change lands here first, then in the generators, then in the kit. The kit is `client/ui-kit` v2, rebuilt from scratch: its plan is V1.K in `docs/CLIENT-WORK.md` and its tasks are the K lane in `docs/CLIENT-WORKLIST.md`. "Planned" names the task that builds a part; nothing marked planned exists yet.

| Part | How this document becomes code | Status |
|---|---|---|
| **Generated tokens** | `docs/design/palette.py` (colour, §2) and `docs/design/tokens.py` (type, space, size, radius, lines, layout, density, depth, motion, icons, §3–§8) write `docs/design/design-tokens.json` v2 per identity (shared names and values, then one block for each filled identity), `contrast-report.txt` and `design-language.html`. `tokens.py --check` fails when this document, a part (§0) and the generated values differ; `tokens.py --strict` also fails while an identity is a slot, and Q2 and K1 need it to pass | Built (D1–D7, D10, D11) |
| **Tokens in Rust** | The kit's tokens (`ui-kit/src/tokens`) are generated from `design-tokens.json`. A snapshot test fails if any value differs from `docs/design/design-tokens.json`, and the §2.3 contrast checks run again in Rust for all four themes | Planned (K1) |
| **Themes per identity** | Three identities × four themes (light, dark, high-contrast light and high-contrast dark) × two densities, each a `Theme` holding the §2 semantic tokens only (never a scale step) and every other token of the identity. The mode and contrast preferences follow the OS appearance and its increase-contrast setting unless the person picks one (§0). A change swaps at once in one redraw (§7 row 17). The theme carries the density, so every **D** token resolves through it (§6) | Planned (K1) |
| **Motion tokens on the theme** | Every duration, delay, easing and spring of §7.2, and §8.6's icon values, are fields of `Theme`, so tests set them to zero and every animation draws its end state (§7.4). Springs, `Presence`, caller-owned transition state, the reduced fade and loops are the kit's motion module | Planned (K1 tokens, K4 module) |
| **Shadows** | Each level's `Vec<BoxShadow>` (§4.1) is built once per theme and handed out by reference; no view builds a shadow while drawing. The high-contrast themes get their edges and outlines from the same builder | Planned (K1) |
| **Icons** | The `Icon` enum: one variant per name, with `ALL`, `name()` and `path(weight)`; the theme carries the identity's weight and mark weight (§8.2). Files ship by weight: `regular/` always, every filled identity's weight and mark weight, and `fill/` for the active set (§8.5). Micro-animations run in `IconMoment` (§8.6) | Planned (K1 enum, K10 moments) |
| **Components** | Every §9 entry, built to the kit rules (V1.K): from tokens only, with the §10 states from one press core, and joining the kit with a Gallery page, an accessibility test, shots and a registry entry. Code copied from gpui-base sits in `ui-kit/src/vendored/` under its Apache-2.0 notice | Planned (K2, K11–K23; copied widgets K21) |
| **Boundary checks** | `cargo xtask check-boundaries` fails, outside the kit, on raw sizes, colours and durations, and on `with_animation`; `deny.toml` bans gpui-component and gpui-base everywhere; v2 files stay at 500 lines or less | Planned (T1) |
| **Gallery** | Every component on its own page, in every state, in all four themes and at both densities, with each §7.3 moment playable. A component registry makes a missing component fail a test | Planned (K3) |
| **Shots and accessibility** | `just shots` draws the Gallery for review against this document. Headless checks prove that every Tab stop has a name, roles are right and contrast holds (§11.4). Real-window accessibility snapshots stay owner-run | Planned (T2) |
