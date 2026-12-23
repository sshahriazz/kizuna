# Kizuna design language v2 · identity part: Sumi (墨)

> **Sumi** (墨, ink): precise, quiet, quick, exact; an instrument for people who live on the keyboard. **Accent:** signal orange (OKLCH hue 47) carrying ink-black text, on graphite neutrals (hue 240, chroma at most 0.005).
> **A part of** [docs/04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md): the shared rules, names and uses are there (§0 says what a part holds); this part gives Sumi's values and its own wishes. Generator inputs: `docs/design/identities/sumi.py` and `sumi_*.py`. D0 page: [`docs/design/identity/sumi.html`](design/identity/sumi.html), the page the owner chose from (Q1, 2026-12-08), with its data `identity/sumi.json` and its sources `identity/src/sumi.html` and `sumi.css`.
> **Status:** filled (D13), from the D0 page; every value in its tables is checked by `tokens.py --check`, and the figures in its prose were worked out from the same values. The icon weight (§8), Phosphor light, was approved by the owner on 2026-12-09, and so were its five proposals (S1 to S5, §1), now shared rules. Signed off by the owner with docs/04 v2.0 on 2026-12-09 (Q2).

## 1. Personality and principles

Sumi is ink: one black, ground fine, and a red seal where it matters. It treats the app as a tool: dense, aligned, fast, and silent until something needs you. It suits teams that run their work in chat and people who never leave the keyboard.

- **Information first.** Alignment and tabular numbers; every pixel shows the conversation or helps you move through it. Compact density is Sumi at its most itself (§6).
- **Lines, not shadows.** Structure is drawn with hairlines and steps of tone. Only things that float (menus, popovers, toasts, dialogs) cast a shadow, one tight one (§5).
- **Orange is a signal.** Signal orange marks only the three things docs/04 §1.3 names: you, what you can act on, and what needs you, on small areas. Everything else is graphite.
- **Instant.** What moves finishes within 120 ms, in a straight line or a firm stop, and never overshoots visibly (§7).
- **Keyboard native.** Focus is a crisp ring, always visible (§4).
- **Voice.** Sumi's voice is precise and plain: short, exact words, no exclamation marks (docs/04 §12 gives the shared rules).

### From the D0 page to the shared rules

The D0 page was drawn before the shared rules existed, and it is the spec (owner, 2026-12-09): this part follows it unless a hard reason stands in the way (a GPUI limit, an accessibility check or an owner decision), and the line below says what changed and why. Each item has its own line, so a later change touches only its own.

- **People hues.** D0's 25 and 85 sat 22° and 38° from the accent (47); docs/04 §2 asks for 50°. They moved to 355 (Rose) and 100 (Olive), 52° and 53° away; the other four hues, and every lightness and chroma, are D0's (§2).
- **Distinct surfaces.** On D0, light `bg-app`, `bg-raised` and `bg-overlay` were the same white and `bg-sunken` equalled `bg-sidebar` in both modes; docs/04 §2.2 needs six distinct surfaces. Small nudges keep the look of white on white with hairlines (§2, Values).
- **State layers.** D0's hover and pressed were opaque neutral steps; docs/04 §2.2 makes them translucent layers. They are graphite ink in light and chalk in dark, and land within a step of D0's tones (§2, Values).
- **Count badges.** D0's badges were ink: `neutral.12` with `neutral.1` numbers, black and white in high contrast. They take the shared `badge-bg` and `badge-text` (the extension S2, approved by the owner on 2026-12-09), so the only orange on a busy sidebar stays the unread marks and the mention bar.
- **Jumped-to messages.** D0 had no `bg-highlight`; Sumi's is steel blue from its `info` scale, kept apart from the orange accent, from `warning-bg` and from the neutral hover layer (§2, Values).
- **Labels and meta.** D0 set times, counts, category labels and the day divider in Plex Mono (its "Meta" and "Label" styles). docs/04 §3.2 lets a part set `caption` in its code face (the promotion S1, approved by the owner on 2026-12-09), so `caption` is Plex Mono 11.5 / 16 at 400, D0's Meta exactly. Category labels and the day divider are D0's Label, Plex Mono 500 at 10.5 px, through `caption`'s category and day-divider sizes and weights (§3, 2026-12-09); its capitals are not drawn (see Capitals, below). Badges and key caps stay `micro`, Plex Sans 600, as D0 drew its badges. Mono times and counts are what makes a busy Sumi channel read as a log, the look the owner chose; the costs are small (§3, Coverage).
- **Gutter time.** D0 drew the time beside a continued message in Plex Mono 11 px at 400 (`--gutter-font`), like the header time. docs/04 §3.2 now sets the gutter time in `caption`'s face, at `micro`'s size and its gutter-time weight (2026-12-09, following the page; Washi's and Matsuri's `caption` is their text face, so nothing changes for them), so Sumi's is Plex Mono 11 px at 400, as on D0.
- **Plain counts.** D0's counts were Plex Sans 600; the shared plain count is `caption`, which has one weight, 400 here.
- **Typing line.** D0 set it in Plex Sans at 11.5 px, 400, with the names at 600 and 4-px dots 3 apart: `small`'s typing size and weights (§3) and `size-typing-dot` 4, `space-typing-dot` 3 (§6), as on D0 (2026-12-09).
- **Presence marks** were 9 px on D0's 18-px avatars: `size-presence-row` is 9 compact and 11 comfortable (§6). They are D0's squares with 2-px corners: `presence-shape` `square` and `corner-presence` at most 2 (§4, docs/04 §9.0, 2026-12-09).
- **Structure as on D0** (docs/04 §9.0, 2026-12-09): a message's time leads its name line in a 34-px column (`message-time` `lead`, `size-time-lead`); the day label sits at the start with no chip and one rule after it (`day-divider` `plain`); the ⌘K key cap follows the workspace name (`workspace-hint` `shortcut`); the typing dots are D0's squares with 1-px corners (`corner-dot`), lit one at a time (`typing-dots` `step`); the bell ticks ±10° three times, linear (`bell` `tick`, §7).
- **Section rows and the pane header.** D0's section rows are 22 tall and its header starts 18 px from its leading edge, as on every D0 page; both are shared now (docs/04 §4, §9.4, §9.5).
- **Send and the composer field.** D0's send button is 28 px with a 14-px glyph, and its field is padded 9 above, 12 at the sides and 2 below: `size-send` 28 and `size-icon-send` 14 compact, 32 and 16 comfortable (controls 4 larger, glyphs 2, as the rest of comfortable), and `space-composer-field` 9 × 12 × 2 compact, 11 × 12 × 4 comfortable (§6, 2026-12-09).
- **Tabular figures everywhere.** IBM Plex Sans has only tabular figures (no `pnum`; every digit is 600 units), so numbers in running text are tabular too. docs/04 §3.3 allows that for a text face with no proportional figures (the promotion S4, approved by the owner on 2026-12-09).
- **Workspace name.** D0 set it at 14 px, a size under the channel title's 15; it is `title` at its workspace size, 14 (docs/04 §3.2, 2026-12-09: every D0 page drew the workspace name smaller than the channel title).
- **Reserved Font Name.** IBM Plex reserves the name "Plex", so its files ship byte for byte: never subset, cut or renamed (§3, Font files). docs/04 §3.6 allows a family that reserves its name if it ships unmodified (the promotion S5, approved by the owner on 2026-12-09).
- **Selected rows.** D0's high-contrast light `bg-selected` was `neutral.4`, lighter than the v2 hover layer there; it is `neutral.6` here, so a selected row stays darker than a hovered one and apart from an unread one (§2, Values).
- **High-contrast hairlines.** D0's high-contrast dark `border-subtle` (L 0.55) came to 4.34:1 on black and 3.74:1 on `bg-overlay`, under the 4.5:1 its own page promised for borders; it is L 0.60 here (§2, Values).
- **Rail pill.** D0's 2-px orange edge is the part's `line-rail-pill` width (§4), not a raw number.
- **Rail edge.** D0's hairline between the rail and the sidebar is `line-rail-edge`, 1 px (docs/04 §4, 2026-12-09; Washi and Matsuri set it to 0).
- **Sharp shapes.** D0 had square avatars (3 px on small ones, 4 px from 28) and tiles (4 px), 3-px chips, reactions and badges, and 6-px menus and dialogs. They are kept (S3, approved by the owner on 2026-12-09): avatars take `corner-avatar` (0.15 of the size, at most 4) and tiles `corner-tile` at most 4, pills `corner-pill` at most 3 (§4, Corners), and docs/04 §4 lets a part with sharp corners keep them rather than make them concentric, so `radius-lg` and `radius-xl` are D0's 6. The composer and toasts are D0's 4, through `radius-composer` and `radius-toast` (§4, 2026-12-09).
- **Row corners.** D0's rows are 3 px and its buttons 4 px: `radius-row` 3 and `radius-button` 4 (§4, 2026-12-09).
- **Reaction chips.** D0's 22-px chips are under the 24-px target (docs/04 §4); compact `size-reaction` is 24.
- **Small avatars.** 18 px is not an avatar size (docs/04 §4); compact `size-avatar-row` is 20, comfortable 24.
- **Message spacing.** D0's 3-px and 5-px message padding are off the 4-px grid; `space-message-y` is 2 and 4, and `space-message-group` 8 and 12, so the gap between people is D0's 12 and 20 px (§6).
- **Default density.** D0 was compact by default; the app's default is Comfortable in every identity (docs/04 §0, §1.4). Compact is D0's own spacing (§6).
- **Edges.** D0 draws cards with a `border-strong` edge at rest: Sumi's `border-edge` is `border-strong`, so cards, panels, files and link cards, chips, reactions, menus, popovers, toasts and dialogs take the darker edge, a step above the `border-subtle` dividers (§2, Values; §5) (owner, 2026-12-09, following its D0 page). Every contrast check still passes; `border-edge` is decorative, so none of them changes.
- **Code blocks.** D0 edged a code block's left side with a 2-px `border-strong` line over its hairline: `line-code-lead` 2 (§4, 2026-12-09).
- **Composer and hovered cards.** No shadow, as on D0 (levels 1 and 2 are flat and `shadow-composer` is empty, §5). The "N new messages" pill loses D0's 1-px shadow and keeps its hairline.
- **Motion as on D0** (§7, 2026-12-09): a new message appears in the same frame (`duration-arrive` 0) and a pane's contents with its panel (`delay-content` 0); your sent message carries D0's 3-px orange commit mark instead of the fresh tint, settling to `border-subtle` and staying on every message you sent, as D0 draws it (`line-sent` 3, §4; docs/04 §7.3 rows 25 and 27; owner, 2026-12-09); the toast and the pill move 4 px (`move-toast`, `move-pill`); the reduced fade is 60 ms (`duration-reduced`); under reduce motion the bell, the send arrow and the inbox tint `accent-text` at once and hold it 600 ms (`duration-tint` 0, `duration-tint-hold` 600), as every D0 page draws it (docs/04 §7.2.5). D0 tinted the reaction face too; the add-reaction face has no moment of its own (docs/04 §8.6), so it has nothing to tint.
- **An arrived message's tint** settles over `duration-settle`, 400 ms, D0's commit mark; D0's arrival tint cleared in 300 ms.
- **The reaction pop.** D0 had "no pop"; the pop and burst are a shared feature (owner decision), drawn here in Sumi's style: four dots, a short ring, the emoji dipping only to 88 % (§7).
- **Icons.** Bootstrap Icons on the D0 page became Phosphor **light**, the one icon library (owner, 2026-12-09; §8).
- **Icon buttons.** D0 drew resting icon buttons in `text-secondary`, as every D0 page did, and docs/04 §8.3 now rests them there too (2026-12-09).
- **Capitals.** D0 set category labels, the day divider and the ⌘K hint in capitals with +8 % tracking. They are sentence case at tracking 0: docs/04 §12 asks for sentence case, capitals depend on the language, and GPUI has no letter-spacing (docs/04 §3.2), a GPUI limit, not an open question.
- **Emoji.** Fluent Emoji flat became Noto, the one emoji set (owner decision). D0's "emoji always still" is the shared **Animate emoji** switch turned off.

### Wishes

None open since the owner signed off docs/04 v2.0 (2026-12-09). The two the D0 page showed are settled: the cards' `border-strong` edge is Sumi's `border-edge` (Edges, above), and the capitals stay out (Capitals, above).

**Approved by the owner on 2026-12-09** (each was proposed as a separate change after this part's own, prepared as docs/04 §0 asks: what changes, why, the checks, and Washi's no-op; they are named S1 to S5 so they don't collide with Matsuri's P1 to P4. Each is now a shared rule in docs/04, and every filled identity gives its tokens a value; Washi's and Matsuri's change nothing they draw unless the item says so):

- **S1, mono captions:** the promotion of docs/04 §3.1 and §3.2. Besides code, a part may set `caption` (measured text: times, counts, category labels, the day divider) in its code face, at a weight that face bundles; no other role. Sumi's `caption` is Plex Mono 11.5 / 16 at 400, D0's Meta (§3); its category and day labels later took D0's Label, Plex Mono 500 at 10.5 px, with two more Plex Mono files (2026-12-09).

- **S2, ink count badges:** the extension `badge-bg` and `badge-text` (docs/04 §2.2), now shared tokens: the mention count is a `badge-bg` pill with `badge-text`. Sumi's are ink (`neutral.12` with `neutral.1` numbers; black and white in high contrast), so the only orange on a busy sidebar is the unread marks and the mention bar (§2). Washi and Matsuri alias them to `accent-solid` and `text-on-accent`, the badges they drew before.

- **S3, sharp shapes:** the extension `corner-pill` and a limit on every corner (docs/04 §4), and the promotion that a part whose corners are sharp may keep them rather than make them concentric. Proposed as three px radii (`radius-avatar`, `radius-tile`, `radius-pill`); since Matsuri's `corner-avatar` and `corner-tile` were approved the same day, it landed as one shape model: corner = min(fraction × size, at most). Sumi's avatars are 3 px small and 4 px from 28 up, its tiles 4 px, its pills 3, and its menus and dialogs D0's 6 (§4). Washi's corners stay round; Matsuri's pills take its page's 12 (its §4).

- **S4, tabular figures in running text:** the promotion of docs/04 §3.3. Running text stays proportional where the text face has proportional figures; a text face whose only figures are tabular sets them tabular, and its part says so. IBM Plex Sans has no proportional figures, so Sumi's running text is tabular (§3, Numerals).

- **S5, a family that reserves its name ships byte for byte:** the promotion of docs/04 §3.6. A face with no Reserved Font Name may still be subset or cut; a family that reserves its name ships unmodified, and the kit's font step never subsets it. IBM Plex reserves "Plex", so Sumi's files ship as IBM made them (§3, Font files).

## 2. Colour

Values come from `docs/design/identities/sumi_colour.py` through `palette.py`; the tables below are `python3 docs/design/palette.py --markdown sumi`. docs/04 §2 gives the names, the step roles, the uses and the contrast rules.

### Scales

The ladders, hues, chroma and step overrides are the D0 page's (`identity/sumi.json`), unchanged. Every scale uses the same lightness ladder per base theme, so step *n* has the same job and about the same lightness in every hue; chroma tapers towards both ends, and steps 9–12 are tuned where a contrast pair needs it. Chroma is reduced where a colour would fall outside sRGB, keeping hue and lightness. The neutrals are graphite, almost untinted. The accent is signal orange: too bright for white text, so it carries ink-black text, like warning tape; in light it turns lighter on hover, away from that ink. Danger is pushed towards crimson (hue 20) so it never reads as the accent, and always comes with an icon. The high-contrast themes start from the light or dark scales and replace the values that need to be stronger (listed in `sumi_colour.py`, `HC`).

| Scale | Hue | Character |
|---|---|---|
| `neutral` | 240 | Graphite, almost untinted (chroma up to 0.005): ink on paper, chalk on slate |
| `accent` | 47 | Signal orange: too bright for white text, so it carries ink-black text |
| `success` | 150 | Signal green |
| `warning` | 95 | Ochre yellow |
| `danger` | 20 | Crimson, pushed away from the accent; always with an icon |
| `info` | 235 | Steel blue |

| Scale | Theme | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `neutral` | light | `#fcfeff` | `#f6f8fa` | `#eff1f3` | `#e8ebed` | `#e1e3e5` | `#d7d9db` | `#c6c9cc` | `#a8abae` | `#838789` | `#787b7d` | `#616466` | `#141618` |
| `neutral` | dark | `#0a0b0c` | `#101112` | `#161718` | `#1c1e1f` | `#222426` | `#2b2d2e` | `#373a3c` | `#4d5052` | `#838789` | `#96999b` | `#b1b5b7` | `#eceff1` |
| `accent` | light | `#fffdfc` | `#fff6f1` | `#ffede4` | `#ffe4d8` | `#ffdac8` | `#ffcdb4` | `#ffb591` | `#fb8647` | `#de6100` | `#f36e14` | `#a84800` | `#552100` |
| `accent` | dark | `#180601` | `#210900` | `#2b0d00` | `#341100` | `#3f1600` | `#4c1c00` | `#5f2500` | `#823600` | `#f7721a` | `#ff894a` | `#ff9a66` | `#ffe5d9` |
| `success` | light | `#fafffb` | `#edfdef` | `#dff9e4` | `#d2f5d8` | `#c4f0cc` | `#b3e9bd` | `#9adba7` | `#70c082` | `#218a45` | `#2a904b` | `#146d34` | `#001d07` |
| `success` | dark | `#030e05` | `#051509` | `#061d0c` | `#05240e` | `#032d11` | `#033716` | `#03461d` | `#0d602c` | `#4ac06c` | `#53af6b` | `#7cd591` | `#dcf7e0` |
| `warning` | light | `#fffdf7` | `#fcf8e8` | `#f8f1d8` | `#f4ebc9` | `#efe3b8` | `#e7d9a5` | `#dac98a` | `#bfaa5c` | `#977e0d` | `#917900` | `#6f5c00` | `#1c1600` |
| `warning` | dark | `#0e0b02` | `#151103` | `#1d1702` | `#241d00` | `#2c2300` | `#362c00` | `#453800` | `#5f4f00` | `#f2cf3b` | `#ae973b` | `#f2d76c` | `#f6efd4` |
| `danger` | light | `#fffdfd` | `#fff5f5` | `#ffeceb` | `#ffe3e2` | `#ffd8d7` | `#ffcac9` | `#ffb1b0` | `#fc7f82` | `#c1253b` | `#aa1c31` | `#af2938` | `#320006` |
| `danger` | dark | `#180505` | `#210809` | `#2c090c` | `#380a0f` | `#450b12` | `#540e16` | `#6a131e` | `#8e212d` | `#c83846` | `#b6303e` | `#f98e8f` | `#ffe8e8` |
| `info` | light | `#fcfeff` | `#f0f9ff` | `#e3f4ff` | `#d5efff` | `#c5e9ff` | `#afe1ff` | `#92d2f8` | `#65b5e2` | `#007eb0` | `#0e84b7` | `#00658e` | `#001926` |
| `info` | dark | `#020d14` | `#03131c` | `#031a26` | `#012031` | `#00283b` | `#003147` | `#003e59` | `#00577a` | `#4cb0e5` | `#45a3d4` | `#7ac8f5` | `#ddf2ff` |

### People

Sumi's people hues were 25, 85, 150, 200, 255 and 310 on the D0 page; 25 and 85 sat 22° and 38° from the accent, so they became 355 and 100. The other four stay. Two hues sit near status hues: Rose (355) is 25° from danger and Olive (100) 5° from warning, and Olive's name colour is close to `warning-text`. Washi carries the same compromise (Ochre beside its warning). It is safe because a person's colour is always beside their name or initials and never stands alone (docs/04 §2.3).

**Sixteen hues (G39, owner decision 15, 2026-12-18).** Slots 1 to 6 keep the hues above; ten more sit between them, two in each gap, in Sumi's plain colour words: Moss 117, Sage 133, Jade 167, Aqua 183, Steel 218, Cobalt 237, Indigo 273, Purple 292, Plum 325 and Berry 340. Neighbours sit 15° to 19° apart. They take the same low lightness and chroma as the six, so every pair below passes as before; the table lists them in hue order, going round from the accent, as Settings → Profile's colour choice does.

| Slot | Hue | Colour | Avatar fill | Name |
|---|---|---|---|---|
| 2 | 100 | Olive | `avatar-2` | `name-2` |
| 7 | 117 | Moss | `avatar-7` | `name-7` |
| 8 | 133 | Sage | `avatar-8` | `name-8` |
| 3 | 150 | Green | `avatar-3` | `name-3` |
| 9 | 167 | Jade | `avatar-9` | `name-9` |
| 10 | 183 | Aqua | `avatar-10` | `name-10` |
| 4 | 200 | Teal | `avatar-4` | `name-4` |
| 11 | 218 | Steel | `avatar-11` | `name-11` |
| 12 | 237 | Cobalt | `avatar-12` | `name-12` |
| 5 | 255 | Blue | `avatar-5` | `name-5` |
| 13 | 273 | Indigo | `avatar-13` | `name-13` |
| 14 | 292 | Purple | `avatar-14` | `name-14` |
| 6 | 310 | Violet | `avatar-6` | `name-6` |
| 15 | 325 | Plum | `avatar-15` | `name-15` |
| 16 | 340 | Berry | `avatar-16` | `name-16` |
| 1 | 355 | Rose | `avatar-1` | `name-1` |
| you | 47 | Signal orange (the accent) | `avatar-self` | `name-self` |

Each theme uses one lightness and chroma for all avatar fills and one for all names, so every person is equally readable; the values are D0's: avatars L 0.50 / C 0.06 (light), 0.48 / 0.06 (dark), 0.38 / 0.06 (both high-contrast themes); names L 0.46 / C 0.08 (light), 0.80 / 0.07 (dark), 0.36 / 0.08 (high-contrast light), 0.88 / 0.06 (high-contrast dark). Low chroma keeps people quieter than the accent.

### Values

The D0 names map to the shared ones: `bg.mention` is `mention-bg`, `mention.bg` and `mention.text` are `mention-pill-bg` and `mention-pill-text`; D0's `badge.bg` and `badge.text` are `badge-bg` and `badge-text` (§1). `bg-control`, `text-selection`, `scrim`, `rim-light` (none) and `bg-highlight` are v2 tokens the D0 page didn't show.

- **State layers** are graphite ink (L 0.20) in the light themes and chalk (L 0.98) in the dark ones. Laid over the surfaces they land close to D0's opaque steps: light hover on the sidebar `#e9ebed` (D0 `#e8ebed`) and pressed `#dddfe1` (D0 `#e1e3e5`); dark hover on the page `#1e1f20` (D0 `#1c1e1f`) and pressed `#2c2d2e` (D0 `#222426`). In high contrast they are a little stronger than D0's: light hover on white `#e7e7e7` (D0 `#eff1f3`) and pressed `#d9dada` (D0 `#e8ebed`); dark hover on black `#232323` (D0 `#252728`) and pressed `#2d2d2d` (D0 `#313335`). In every theme a hovered row is the faintest of the three and the selected fill stands further from the surface than hover does, as on D0.
- **Surfaces.** In light, `bg-raised` is `#fefeff` and `bg-overlay` pure white over the `#fcfeff` page, and `bg-sunken` is `#f3f5f6`, a step below the sidebar. The page and a card differ by 2/255, so in practice the edge carries a card, as on D0, rather than its tone: `border-edge` is `border-strong`, the edge D0 draws on cards, a step darker than the `border-subtle` dividers; chips, reactions, menus and dialogs take it too (owner, 2026-12-09, following its D0 page). In dark, `bg-sunken` is `#08090a`, just under the sidebar.
- **The selected row** is graphite (`neutral.5` light, `neutral.6` dark), as on D0: orange is kept for what needs you. In high-contrast light it is `neutral.6` (`#d7d9db`), a step darker than D0's, because the stronger hover layer there would otherwise be darker than it. Sumi has one bold (600, §3), so an unread row and the selected row share a weight and the fill alone tells them apart: 1.21:1 against the sidebar in light, 1.42 in dark, 1.40 in high-contrast light and 1.66 in high-contrast dark. In light the selected fill sits 1.08:1 from a hovered row (the keyboard's current row), as close as D0's 1.07; the selected row's 600 label tells them apart there.
- **Selected text** (`text-selection`) is the accent, kept faint: `accent.9` at 15 % in light, 25 % in dark, 20 % in high-contrast light and 30 % in high-contrast dark. Selected text is yours, one of the things orange marks (docs/04 §1.3). Each alpha is about the strongest at which `accent-text`, `text-muted` and every code colour still pass over the selection on the page, a raised or sunken surface and a code block (4.5:1; 7:1 in high contrast). The closest are light `accent-text` over a selection on `bg-sunken`, 4.50:1, and high-contrast light `code-keyword`, 7.16:1. The shared checks test only `text-primary` there, and `code-text` over a selection in a code block. The cost is a faint selection: 1.19:1 against the page in light, 1.46 in dark.
- **Jumped-to messages** (`bg-highlight`) are steel blue from Sumi's `info` scale: `info.3` in light and high-contrast light (`#e3f4ff`), `info.5` in dark (`#00283b`) and `info.4` in high-contrast dark (`#012031`). The hover layer is neutral and about as light, so a jumped-to message differs from a hovered one by hue, not lightness: 1.02:1 in contrast in light and 1.07 in dark, but a clear blue against grey (OKLab ΔE about 0.02 in light, 0.06 in dark). It is apart from the orange accent and from `warning-bg` (`#f8f1d8`, `#1d1702`), so it never reads as a warning. In the light themes it is the same colour as `info-bg`, which marks banners, never messages.
- **Code blocks** are `neutral.2` in light and `neutral.1` in dark, D0's values, so a block keeps its tone on the white high-contrast page. Code is `text-primary` (`code-text`, D0's own `code.text`) and the block's quiet marks are `text-muted` (`code-muted`), the same as every other surface. Inline code is the block's pair too: `code-inline-bg` is `code-bg` and `code-inline-text` is `text-primary`.
- **Unread** marks are orange (accent step 11 in light, step 9 in dark), as on D0; in high contrast they are black or white.
- **Tuned from D0 to pass the checks:** light `text-muted` L 0.500 → 0.485 (`#616466` → `#5d5f62`, for muted text on pressed rows); dark `text-muted` L 0.700 → 0.720 (`#9c9fa1` → `#a2a5a7`); high-contrast light `accent-text` L 0.40 → 0.38 (`#753000` → `#6d2c00`, so the hovered tints reach 7:1) and `bg-selected` `neutral.4` → `neutral.6` (`#e8ebed` → `#d7d9db`, above); high-contrast dark `border-subtle` L 0.55 → 0.60 (`#6f7274` → `#7e8082`, 4.57:1 on `bg-overlay` and 5.30:1 on black); high-contrast dark `text-muted` L 0.87 → 0.90 (`#d2d4d6` → `#dcdee0`) and `accent-text` L 0.84 → 0.87 (`#ffb895` → `#ffc6aa`). Every other D0 colour is unchanged.
- **Presence marks** take their own lightness where the colour they followed (the status solid, or `neutral.9` for offline) fell under 3:1 (4.5:1 in high contrast) on a ground a mark's ring is cut into, a hovered, pressed or selected row included (docs/04 §10.3, *Presence marks: contrast decides*; K18, 2026-12-10). Only the lightness moves, by the least that passes on every ground (the hardest is a pressed selected row); hue and chroma are kept: light `presence-online` L 0.560 → 0.535 (`#218a45` → `#14833e`) and `presence-idle` 0.600 → 0.550 (`#977e0d` → `#867000`); high-contrast light `presence-online` 0.440 → 0.400 (`#15632f` → `#005725`), `presence-idle` 0.460 → 0.410 (`#695700` → `#594900`) and `presence-dnd` 0.440 → 0.430 (`#97182b` → `#941328`); dark `presence-dnd` 0.560 → 0.680 (`#c83846` → `#f36069`); high-contrast dark `presence-online` 0.800 → 0.830 (`#66da85` → `#71e48e`) and `presence-dnd` 0.760 → 0.855 (`#f98e8f` → `#ffbbba`); `presence-offline` light 0.620 → 0.550 (`#838789` → `#6f7274`), dark 0.620 → 0.660 (`#838789` → `#8f9395`), high-contrast light 0.440 → 0.410 (`#505355` → `#484b4d`), high-contrast dark 0.760 → 0.845 (`#afb1b3` → `#caccce`). Every other presence value follows its status solid, as before.

| Token | Light | Dark | HC light | HC dark |
|---|---|---|---|---|
| `bg-rail` | `#eff1f3` | `#070708` | `#f6f8fa` | `#000000` |
| `bg-sunken` | `#f3f5f6` | `#08090a` | `#fcfeff` | `#000000` |
| `bg-sidebar` | `#f6f8fa` | `#0a0b0c` | `#fcfeff` | `#000000` |
| `bg-app` | `#fcfeff` | `#101112` | `#ffffff` | `#000000` |
| `bg-raised` | `#fefeff` | `#161718` | `#ffffff` | `#0e1011` |
| `bg-overlay` | `#ffffff` | `#1c1e1f` | `#ffffff` | `#151617` |
| `scrim` | `#0a0b0d66` | `#00000099` | `#0a0b0d99` | `#000000cc` |
| `rim-light` | `#ffffff00` | `#ffffff00` | `#ffffff00` | `#ffffff00` |
| `shadow-ink` | `#101418` | `#000000` | `#101418` | `#000000` |
| `bg-hover` | `#1416180f` | `#f7f9fa0f` | `#1416181a` | `#f7f9fa24` |
| `bg-control` | `#14161812` | `#f7f9fa14` | `#14161812` | `#f7f9fa1a` |
| `bg-pressed` | `#1416181c` | `#f7f9fa1f` | `#14161829` | `#f7f9fa2e` |
| `bg-selected` | `#e1e3e5` | `#2b2d2e` | `#d7d9db` | `#313335` |
| `bg-highlight` | `#e3f4ff` | `#00283b` | `#e3f4ff` | `#012031` |
| `text-selection` | `#de610026` | `#f7721a40` | `#de610033` | `#f7721a4c` |
| `border-subtle` | `#d7d9db` | `#2b2d2e` | `#6f7274` | `#7e8082` |
| `border-edge` | `#c6c9cc` | `#373a3c` | `#45484a` | `#a2a5a7` |
| `border-strong` | `#c6c9cc` | `#373a3c` | `#45484a` | `#a2a5a7` |
| `border-control` | `#838789` | `#838789` | `#45484a` | `#a9abad` |
| `text-primary` | `#141618` | `#eceff1` | `#000000` | `#ffffff` |
| `text-secondary` | `#404345` | `#b1b5b7` | `#202223` | `#e6e8ea` |
| `text-muted` | `#5d5f62` | `#a2a5a7` | `#343637` | `#dcdee0` |
| `text-header-glyph` | `#5d5f62` | `#a2a5a7` | `#343637` | `#dcdee0` |
| `text-disabled` | `#a8abae` | `#4d5052` | `#a8abae` | `#4d5052` |
| `accent-solid` | `#de6100` | `#f7721a` | `#863800` | `#ffa477` |
| `accent-solid-hover` | `#f36e14` | `#ff894a` | `#6d2c00` | `#ffc1a3` |
| `accent-subtle` | `#ffede4` | `#2b0d00` | `#ffede4` | `#2b0d00` |
| `accent-border` | `#ffb591` | `#5f2500` | `#ffb591` | `#5f2500` |
| `accent-edge` | `#ffb591` | `#5f2500` | `#ffb591` | `#5f2500` |
| `accent-text` | `#a84800` | `#ff9a66` | `#6d2c00` | `#ffc6aa` |
| `text-on-accent` | `#141618` | `#0a0b0c` | `#ffffff` | `#000000` |
| `focus-ring` | `#a84800` | `#f7721a` | `#753000` | `#ffb895` |
| `mention-bg` | `#fff6f1` | `#210900` | `#fff6f1` | `#2b1307` |
| `mention-pill-bg` | `#ffe4d8` | `#341100` | `#ffe4d8` | `#58290e` |
| `mention-pill-text` | `#552100` | `#ffe5d9` | `#4e1d00` | `#ffffff` |
| `unread-dot` | `#a84800` | `#f7721a` | `#000000` | `#ffffff` |
| `badge-bg` | `#141618` | `#eceff1` | `#000000` | `#ffffff` |
| `badge-text` | `#fcfeff` | `#0a0b0c` | `#ffffff` | `#000000` |
| `code-bg` | `#f6f8fa` | `#0a0b0c` | `#f6f8fa` | `#000000` |
| `code-text` | `#141618` | `#eceff1` | `#000000` | `#ffffff` |
| `code-muted` | `#5d5f62` | `#a2a5a7` | `#343637` | `#dcdee0` |
| `code-inline-bg` | `#f6f8fa` | `#0a0b0c` | `#f6f8fa` | `#000000` |
| `code-inline-text` | `#141618` | `#eceff1` | `#000000` | `#ffffff` |
| `code-keyword` | `#a84800` | `#ff9a66` | `#753000` | `#ffb895` |
| `code-string` | `#00658e` | `#7ac8f5` | `#004867` | `#9ddafe` |
| `code-comment` | `#616466` | `#9c9fa1` | `#343637` | `#c8cbcd` |
| `success-bg` | `#dff9e4` | `#061d0c` | `#dff9e4` | `#061d0c` |
| `success-border` | `#9adba7` | `#03461d` | `#9adba7` | `#03461d` |
| `success-text` | `#146d34` | `#7cd591` | `#114c24` | `#99ebaa` |
| `success-solid` | `#218a45` | `#4ac06c` | `#15632f` | `#66da85` |
| `warning-bg` | `#f8f1d8` | `#1d1702` | `#f8f1d8` | `#1d1702` |
| `warning-border` | `#dac98a` | `#453800` | `#dac98a` | `#453800` |
| `warning-text` | `#6f5c00` | `#f2d76c` | `#4f4100` | `#f9dd73` |
| `warning-solid` | `#977e0d` | `#f2cf3b` | `#695700` | `#f9d544` |
| `danger-bg` | `#ffeceb` | `#2c090c` | `#ffeceb` | `#2c090c` |
| `danger-border` | `#ffb1b0` | `#6a131e` | `#ffb1b0` | `#6a131e` |
| `danger-text` | `#af2938` | `#f98e8f` | `#860f23` | `#ffb4b3` |
| `danger-solid` | `#c1253b` | `#c83846` | `#97182b` | `#f98e8f` |
| `danger-solid-hover` | `#aa1c31` | `#b6303e` | `#7c1021` | `#ffb4b3` |
| `text-on-danger` | `#ffffff` | `#ffffff` | `#ffffff` | `#000000` |
| `info-bg` | `#e3f4ff` | `#031a26` | `#e3f4ff` | `#031a26` |
| `info-border` | `#92d2f8` | `#003e59` | `#92d2f8` | `#003e59` |
| `info-text` | `#00658e` | `#7ac8f5` | `#004867` | `#9ddafe` |
| `info-solid` | `#007eb0` | `#4cb0e5` | `#005a7e` | `#71c9fa` |
| `presence-online` | `#14833e` | `#4ac06c` | `#005725` | `#71e48e` |
| `presence-idle` | `#867000` | `#f2cf3b` | `#594900` | `#f9d544` |
| `presence-dnd` | `#c1253b` | `#f36069` | `#941328` | `#ffbbba` |
| `presence-offline` | `#6f7274` | `#8f9395` | `#484b4d` | `#caccce` |
| `text-on-avatar` | `#ffffff` | `#ffffff` | `#ffffff` | `#ffffff` |
| `avatar-1` | `#7f5565` | `#794f5f` | `#5b3444` | `#5b3444` |
| `avatar-2` | `#6b643b` | `#655f35` | `#4a431a` | `#4a431a` |
| `avatar-3` | `#4a6d51` | `#45674c` | `#294b31` | `#294b31` |
| `avatar-4` | `#356e71` | `#2e686b` | `#0c4c4f` | `#0c4c4f` |
| `avatar-5` | `#4c6585` | `#465f7f` | `#2c4462` | `#2c4462` |
| `avatar-6` | `#6e5a7d` | `#685477` | `#4c395a` | `#4c395a` |
| `avatar-7` | `#616840` | `#5b623a` | `#40461f` | `#40461f` |
| `avatar-8` | `#566b47` | `#506542` | `#364927` | `#364927` |
| `avatar-9` | `#3f6e5c` | `#3a6956` | `#1d4d3c` | `#1d4d3c` |
| `avatar-10` | `#386f66` | `#326961` | `#124d45` | `#124d45` |
| `avatar-11` | `#386c7a` | `#326674` | `#124a58` | `#124a58` |
| `avatar-12` | `#416981` | `#3b637b` | `#1f475e` | `#1f475e` |
| `avatar-13` | `#586186` | `#525b80` | `#384062` | `#384062` |
| `avatar-14` | `#645d83` | `#5e577d` | `#433c60` | `#433c60` |
| `avatar-15` | `#755776` | `#6f5270` | `#533754` | `#533754` |
| `avatar-16` | `#7b566e` | `#755068` | `#58354c` | `#58354c` |
| `avatar-self` | `#805945` | `#7a5340` | `#5d3826` | `#5d3826` |
| `name-1` | `#7b445a` | `#e3acc0` | `#5d293f` | `#f9c8d9` |
| `name-2` | `#63591d` | `#c8bf8b` | `#463d00` | `#e0d9ac` |
| `name-3` | `#346440` | `#9ecba6` | `#174825` | `#bce3c3` |
| `name-4` | `#006569` | `#86cccf` | `#00474a` | `#a9e4e7` |
| `name-5` | `#385984` | `#a0c0eb` | `#1d3e66` | `#bedaff` |
| `name-6` | `#664b79` | `#ccb2e0` | `#4a305c` | `#e4cdf6` |
| `name-7` | `#555e25` | `#bac491` | `#3a4204` | `#d4ddb1` |
| `name-8` | `#466231` | `#acc89a` | `#2c4616` | `#c8e1b8` |
| `name-9` | `#1f664e` | `#92cdb4` | `#004935` | `#b2e5cf` |
| `name-10` | `#07665c` | `#8acdc2` | `#004840` | `#ace5db` |
| `name-11` | `#096276` | `#89c9dc` | `#004554` | `#abe2f2` |
| `name-12` | `#245e7f` | `#93c5e6` | `#004261` | `#b3defb` |
| `name-13` | `#495485` | `#aebbec` | `#303967` | `#cad6ff` |
| `name-14` | `#594f81` | `#beb6e8` | `#3e3463` | `#d8d1fd` |
| `name-15` | `#6f4871` | `#d5afd7` | `#522d54` | `#eccbee` |
| `name-16` | `#764666` | `#ddadcc` | `#582b4a` | `#f4c9e4` |
| `name-self` | `#7c492f` | `#e4b198` | `#5e2e14` | `#faccb6` |

### Steps

Which of Sumi's tokens sit on which step (docs/04 §2.1 gives each step's role):

| Step | Typical tokens |
|---|---|
| 1 | `bg-app` (light), `bg-sidebar` and `code-bg` (dark), `text-on-accent` (dark), `badge-text` |
| 2 | `bg-sidebar` and `code-bg` (light), `bg-app` (dark), `mention-bg` |
| 3 | `bg-rail` (light), `bg-raised` (dark), `accent-subtle`, status `-bg` |
| 4 | `bg-overlay` (dark), `mention-pill-bg` |
| 5 | `bg-selected` (light) |
| 6 | `border-subtle`, `bg-selected` (dark) |
| 7 | `border-strong` and `border-edge`, `accent-border`, `accent-edge`, status `-border` |
| 8 | `text-disabled` |
| 9 | `accent-solid`, `border-control`, status `-solid`; `focus-ring` and `unread-dot` (dark) |
| 10 | `accent-solid-hover`, `danger-solid-hover` |
| 11 | `accent-text`, `code-keyword`, `code-string`, status `-text`, `text-secondary` (dark); `focus-ring` and `unread-dot` (light) |
| 12 | `text-primary`, `mention-pill-text`, `text-on-accent` (light), `badge-bg` |

## 3. Type

Sumi's type is one engineered family in two voices: **IBM Plex Sans** for everything people read and type, and for titles (the D0 page has no display face), and **IBM Plex Mono** for code and for `caption`: times, counts, category labels and the day divider, D0's "Meta" (§1). The values match the Sumi identity page (*Typography*) that the owner chose.

| Face | Family | Designer | Styles | Files | Licence |
|---|---|---|---|---|---|
| text | **IBM Plex Sans** | Mike Abbink, Paul van der Laan and Pieter van Rosmalen (Bold Monday), for IBM | 400, 600, italic 400, italic 600 | `IBMPlexSans-Regular.ttf`, `IBMPlexSans-SemiBold.ttf`, `IBMPlexSans-Italic.ttf`, `IBMPlexSans-SemiBoldItalic.ttf` | `IBMPlex-OFL.txt` |
| title | **IBM Plex Sans** | Mike Abbink, Paul van der Laan and Pieter van Rosmalen (Bold Monday), for IBM | 600 | `IBMPlexSans-SemiBold.ttf` | `IBMPlex-OFL.txt` |
| code | **IBM Plex Mono** | Mike Abbink, Paul van der Laan and Pieter van Rosmalen (Bold Monday), for IBM | 400, 500, 600 | `IBMPlexMono-Regular.ttf`, `IBMPlexMono-Medium.ttf`, `IBMPlexMono-SemiBold.ttf` | `IBMPlex-OFL.txt` |

- **IBM Plex Sans** (text and title): a grotesque with engineered details; clear at 12–14 px, with distinct `Il1` and open counters. Titles are its SemiBold: hierarchy comes from weight and colour, not a change of voice.
- **IBM Plex Mono** (code and `caption`): the same design, fixed width, so a busy channel's times line up like a log; `0` and `O`, `1`, `l` and `I` are distinct. Its `zero` feature gives a slashed zero (the D0 numerals demo); it is not used.

### Ramp values

Sizes and line heights are px at 100 %, comfortable density (docs/04 §3.2 gives each role's job).

| Role | Face | Size / line height | Weight | Tracking wished | Figures |
|---|---|---|---|---|---|
| `display` | title | 28 / 34 | 600 | −2 % | tabular |
| `title` | title | 15 / 20 (workspace 14) | 600 | 0 % | tabular |
| `heading` | text | 14 / 20 | 600 | 0 % | tabular |
| `body` | text | 14 / 20 | 400 (button 600; mention 600) | 0 % | tabular |
| `body-strong` | text | 14 / 20 | 600 | 0 % | tabular |
| `label` | text | 13 / 18 | 400 (selected 600; unread 600; name 600) | 0 % | tabular |
| `small` | text | 12.5 / 18 (typing 11.5) | 400 (typing 400; typing-name 600; file-name 400; thread 400) | 0 % | tabular |
| `caption` | code | 11.5 / 16 (category 10.5; day-divider 10.5 / 16) | 400 (count 400; reaction 400; category 500; day-divider 500) | 0 % | fixed width |
| `micro` | text | 11 / 14 | 600 (gutter-time 400) | 0 % | tabular |
| `code` | code | 12.5 / 19 | 400 | 0 % | fixed width |
| `body-compact` | text | 14 / 20 | 400 (mention 600) | 0 % | tabular |

- **Bold is 600.** The D0 page loaded Plex Sans 400, 500 and 600 only, so every bold the owner saw (unread rows, badges, initials, `<b>`) drew at SemiBold 600. Sumi bundles no Bold: `heading`, `body-strong` and every bold variant are 600. D0's CSS asked for 700 on unread rows, but the page drew 600. Unread and selected rows therefore share a weight, and the selected fill alone tells them apart (§2, Values, gives how far). The page is the spec, so Sumi stays at 600 and bundles no Plex Sans Bold (about 210 KB as it ships).
- **Variants** (docs/04 §3.2): the workspace name in the sidebar head is `title` at 14 px, as on D0; buttons, tabs, segmented options and the jump pill set `body` at 600; a mention pill sets its role at 600; selected nav rows, unread nav rows and your name in the account strip are `label` at 600; counts are `caption` at 400; category labels and the day divider's label are `caption` at 10.5 px and 500, D0's Label, the day divider's on its own 16-px line; the typing line is `small` (Plex Sans) at 11.5 px and 400, its names at 600; a file's name and a thread summary's count are `small` at 400, and a reaction's count `caption` at 400, as the other counts; the gutter time is `micro` at 400, in `caption`'s face, Plex Mono, as on D0 (docs/04 §3.2).
- **`body-compact` equals `body`.** D0's 14 / 20 is already its compact text; compact density changes only spacing.
- **Tracking wished.** The D0 ramp tightens `display` by −2 %; the channel title was drawn at 0 (`--title-tracking: 0`). GPUI draws tracking 0 (docs/04 §3.2); if it gains letter-spacing, `display` takes −2 %.
- **Italic:** `body` italic uses Plex Sans Italic and `body-strong` italic uses Plex Sans SemiBold Italic. Other weights in italic resolve to the nearest bundled italic (400 or 600). The D0 page never showed italics; docs/04 §3.2 needs them for messages. Plex Mono is never italic or bold: a bold or italic mark over inline code keeps Plex Mono 400.
- **Avatar initials** use Plex Sans 600 at 0.38 × the avatar size. The rail tile's monogram is Plex Mono 600 at 0.35 × the tile, as D0 drew it (12 px on its 34-px tile).
- **Title fallback.** The title face is the text face, so a title never mixes faces; the fallback (Plex Sans 600) is the same face.

### Numerals

| Face | Tabular figures |
|---|---|
| text | default figures (every digit is the same width) |
| title | default figures (every digit is the same width) |
| code | fixed width |

- **IBM Plex Sans** has no `tnum` and no `pnum` feature, but all ten default digits are 600 units wide in every weight (checked in the 3.006 files), so its figures are already tabular and no feature is requested. It cannot draw proportional figures, so numbers in running text are tabular too, as docs/04 §3.3 allows for such a face (§1, S4).
- **IBM Plex Mono:** every glyph is 600 units wide.
- **For K1:** `default_tabular: true` in the numerals data means "request no feature: the default figures are already tabular". A `("tnum", 1)` request would do nothing on Plex.

### Coverage

Plex Sans covers Latin-1, all of Latin Extended-A, 33 Latin Extended-B code points, 73 Greek, 192 Cyrillic and full Vietnamese, and has U+202F and U+00A0. Plex Mono has the same Latin, Cyrillic and Vietnamese, but only one Greek code point (π), so Greek in code or in a caption (a translated day label) falls back to the OS font. Mono text is wider, so category names in a narrow sidebar truncate a little sooner than they would in Plex Sans. Neither has ⌘ ⌥ ⇧; they come from the OS (docs/04 §3.4). Both have ✓.

### Font files

All files are TrueType (`glyf` outlines, hinted, static: no `fvar`) under the **SIL Open Font License 1.1 with the Reserved Font Name "Plex"**. Sizes are upstream bytes; "deflated" is zlib level 9, what `build.rs` stores in the binary. Pin by commit, never by release name: the Plex monorepo's tags and release names disagree.

| File to bundle | Upstream source (pin this commit) | Font version | Size | Deflated |
|---|---|---|---|---|
| `IBMPlexSans-Regular.ttf` | `github.com/IBM/plex`, `packages/plex-sans/fonts/complete/ttf/IBMPlexSans-Regular.ttf`, commit `2e90fe366fdc27c12682db13e5aa20ded3d90908` (tag `@ibm/plex-sans@2.0.0`) | 3.006 | 207,768 B | 90,755 B |
| `IBMPlexSans-SemiBold.ttf` | same, `IBMPlexSans-SemiBold.ttf` | 3.006 | 209,768 B | 95,734 B |
| `IBMPlexSans-Italic.ttf` | same, `IBMPlexSans-Italic.ttf` | 3.006 | 215,392 B | 96,437 B |
| `IBMPlexSans-SemiBoldItalic.ttf` | same, `IBMPlexSans-SemiBoldItalic.ttf` | 3.006 | 218,440 B | 101,217 B |
| `IBMPlexMono-Regular.ttf` | `github.com/IBM/plex`, `packages/plex-mono/fonts/complete/ttf/IBMPlexMono-Regular.ttf`, commit `2f9ba1b25957d958db71a849e85d72e3ecfb845a` (tag `@ibm/plex-mono@2.5.0`) | 2.005 | 173,052 B | 71,405 B |
| `IBMPlexMono-Medium.ttf` | same, `IBMPlexMono-Medium.ttf` | 2.005 | 174,008 B | 72,783 B |
| `IBMPlexMono-SemiBold.ttf` | same, `IBMPlexMono-SemiBold.ttf` | 2.005 | 174,608 B | 73,014 B |
| `IBMPlex-OFL.txt` | `packages/plex-sans/LICENSE.txt` at the Sans commit; the same text as `packages/plex-mono/LICENSE.txt` and the repository's `LICENSE.txt` | — | 4,456 B | — |

**Total:** 1,373,036 B of font files (about 1.4 MB), 601,345 B deflated; with the licence, 1,377,492 B. That is about 2.9 times Washi's fonts (2.3 times deflated): each Plex face covers Latin, Greek (Sans), Cyrillic and Vietnamese and carries hinting. The two italics add 433,832 B (197,654 B deflated); docs/04 §3.2 needs them. Plex Mono 500 and 600 add 348,616 B (145,797 B deflated), for D0's category and day labels and its tile monograms (2026-12-09).

- **Ship the files unmodified.** "Plex" is a Reserved Font Name: a subset, a cut instance or a renamed file is a Modified Version and may not keep "Plex" in its name (OFL §3; OFL FAQ 2.6–2.8). So K1 never subsets, instances or renames these files. Deflating them in the binary is fine: the bytes inflate back unchanged.
- **Credit by name only.** The notices name "IBM Plex" with the copyright lines and the licence (OFL §2, §4). Name ID 7 says IBM Plex is a trademark of IBM Corp.: never use IBM's name, Plex or Carbon to promote Kizuna, and never describe Sumi as IBM-like.
- **Fetch from git, not npm.** Take the files from the pinned commits (or the release ZIPs of those tags); the npm packages ship only WOFF and WOFF2 and run a postinstall script.
- **Family names (for K1).** The SemiBold files use the legacy family "IBM Plex Sans SmBld" (name ID 1) with typographic family "IBM Plex Sans" (ID 16); Plex Mono's Medium and SemiBold are "IBM Plex Mono Medm" and "IBM Plex Mono SmBld" (ID 1), "IBM Plex Mono" (ID 16). GPUI on macOS groups bundled fonts by CoreText's family name, which should read ID 16; the K3 Gallery checks on macOS, Windows and Linux that 500 and 600 resolve to the Medium and SemiBold files under the plain family names.

Not bundled: Plex Sans 500 and 700 and the other weights; Plex Mono's other weights (all but 400, 500 and 600) and its italics.

### Cuts

None. Every weight the ramp uses exists upstream as a static, hinted TTF, and the Reserved Font Name rules out cutting anyway (docs/04 §3.7 is unused). The D0 page drew Google Fonts' variable Plex Sans (version 3.201) at the named weights; the upstream statics are the same design at those weights.

## 4. Shape

Sharp but not hostile: small radii take the edge off without softening, and lines are hairlines. The D0 page's radius figure lists 2 (badges, chips, code), 3 (rows, reactions), 4 (buttons, inputs, cards, avatars) and 6 (menus, dialogs), with round kept for switches; its CSS draws badges, chips and reactions at 3 and the composer and toasts at 4, and §1 follows the CSS.

| Token | px |
|---|---|
| `radius-xs` | 2 |
| `radius-sm` | 4 |
| `radius-md` | 4 |
| `radius-lg` | 6 |
| `radius-xl` | 6 |
| `radius-full` | 9999 |
| `radius-button` | 4 |
| `radius-icon-button` | 4 |
| `radius-send` | 4 |
| `radius-row` | 3 |
| `radius-file-tile` | 4 |
| `radius-composer` | 4 |
| `radius-toast` | 4 |
| `radius-code` | 4 |
| `radius-mention` | 2 |

- `radius-sm` is 4 and rows are D0's 3 (`radius-row`). `radius-md` is 4 too: cards and message plates stay sharp, and buttons, the file tile, the send button and code blocks take 4 through their own component radii.
- `radius-lg` and `radius-xl` are D0's 6. A menu's 8-px padding round 4-px rows would ask for 12 (concentric corners); Sumi keeps its sharp corners instead, as docs/04 §4 allows a sharp part (S3). The composer and toasts are D0's 4 (`radius-composer`, `radius-toast`).
- `radius-full` stays a full round for presence, unread dots, radios, switches and their knobs, progress bars and scrollbar thumbs (D0: "round · switches only"). Presence marks are square, with `corner-presence`'s 2-px corners, and the typing dots square with `corner-dot`'s 1 px (Corners, below).

### Corners

D0's square shapes (S3). D0 drew its small avatars (18 and 22 px) with a 3-px corner and larger ones (28 px) and workspace tiles with a 4-px one, so `corner-avatar` is 0.15 of the size, at most 4: 2.4 px at 16, 3 at 20, 3.6 at 24 and 4 from 28 up. Tiles keep 4 px and pills (chips, reactions, count badges, the jump pill, the day-divider label) 3 px at every size: their fraction is 0.5, so a corner would only shrink on something under 8 or 6 px, which nothing is. Avatars and tiles have no outline (`line-avatar` 0), as on D0.

| Token | Fraction of the size | At most (px) |
|---|---|---|
| `corner-avatar` | 0.15 | 4 |
| `corner-tile` | 0.5 | 4 |
| `corner-pill` | 0.5 | 3 |
| `corner-badge` | 0.5 | 3 |
| `corner-presence` | 0.5 | 2 |
| `corner-dot` | 0.5 | 1 |

### Lines

Hairlines everywhere. The focus ring is 2 px over a 1-px halo, the crisp ring D0 describes. The bars that carry meaning (the mention bar, toned edges, quotes, the rail pill) are 2 px, as on D0. D0's hairline between the rail and the sidebar is `line-rail-edge` (the extension of 2026-12-09); code blocks keep a hairline all round (`line-code`) and selected rows have no ring.

| Token | px |
|---|---|
| `line-edge` | 1 |
| `line-divider` | 1 |
| `line-text` | 1 |
| `line-strong` | 1 |
| `line-control` | 1 |
| `line-focus` | 2 |
| `line-halo` | 1 |
| `line-selected` | 2 |
| `line-mention` | 2 |
| `line-tone` | 2 |
| `line-quote` | 2 |
| `line-rail-pill` | 2 |
| `line-badge-ring` | 3 |
| `line-stack` | 2 |
| `line-swatch` | 2 |
| `line-caret` | 2 |
| `line-avatar` | 0 |
| `line-row-ring` | 0 |
| `line-code` | 1 |
| `line-sent` | 3 |
| `line-code-lead` | 2 |
| `line-rail-edge` | 1 |

### Structure variants

What the D0 page draws (docs/04 §9.0):

| Variant | Choice | What it draws |
|---|---|---|
| `message-time` | `lead` | The time first in the name line, in a column `size-time-lead` wide, then the name |
| `day-divider` | `plain` | The label at the start of the line with no chip, then one rule to the end, `space-2` after it |
| `presence-shape` | `square` | Filled square, a square with its top-left half cut away, square with a bar, hollow square; corners `corner-presence` |
| `workspace-hint` | `shortcut` | The quick switcher's shortcut as a key cap (9.7) after the workspace name, `space-2` after it |

## 5. Depth

Sumi is flat: **levels are steps of tone separated by hairlines, and only things that float cast a shadow.** Levels 1 and 2 (cards, the composer, a hovered card, the pill, the floating toolbar) have no shadow, as on D0; their edge is `border-edge`, the `border-strong` hairline, as D0 draws cards (owner, 2026-12-09, following its D0 page). Levels 3 and 4 (menus, popovers, toasts, dialogs) cast D0's single overlay shadow, the cheapest that still separates a menu from the page. A modal adds nothing more: it also sits over the scrim. Reaction chips and rail tiles take no sticker shadow (`shadow-sticker` is none): they keep their hairline. Light theme: white on white, the overlay pure white. Dark theme: each level is a step lighter, as on D0.

The layers are listed in paint order, bottom first (docs/04 §4.1); the colour is `shadow-ink` at the opacity shown.

| Token | Light: (x, y) · blur · spread · opacity, bottom first | Dark: the same, bottom first |
|---|---|---|
| `shadow-0` | none | none |
| `shadow-1` | none | none |
| `shadow-2` | none | none |
| `shadow-3` | (0, 4) · 6 · 0 · 12 % | (0, 4) · 6 · 0 · 72 % |
| `shadow-4` | (0, 4) · 6 · 0 · 12 % | (0, 4) · 6 · 0 · 72 % |
| `shadow-composer` | none | none |
| `shadow-button` | none | none |
| `shadow-pressed` | none | none |
| `shadow-sticker` | none | none |
| high-contrast outline | from level 3 | (0, 0) · 0 · 1, `border-strong` |

The values are D0's `0 4px 12px`, at 1.2 × the theme's shadow opacity (light 0.10 of `#101418`, dark 0.60 of black), converted for GPUI: its blur is the Gaussian sigma, half the CSS blur, so 12 becomes 6 (the reference page draws it doubled again, and `tokens.py --check` compares it). Spread is 0, so the element's radii hold. There is no rim in any theme: the dark themes keep their depth through tone, the hairline edge and the stronger black shadow on overlays.

## 6. Density values

Compact is the D0 page's own spacing (it was compact by default); comfortable is D0's own comfortable table: 30-px rows, 32-px avatars, 38-px tiles in a 60-px rail, a 50-px header and the composer 16 px from the edges. The rest follow from compact: controls, rows, chips, small avatars and the larger gaps (section, message padding and group) add 4; glyph boxes (reaction chips, checks, control icons, reaction emoji) and the small gaps (rail, sidebar inset, row padding and gap, message spacing, avatar gap, day, the composer field's height, button padding) add 2; the row icon gap, the message plate, the sidebar width and the composer field's sides stay; jumbo emoji go from 32 to 40.

| Token | Comfortable | Compact | Use |
|---|---|---|---|
| `size-control` | 34 | 30 | Buttons, inputs, selects, segmented controls, field triggers |
| `size-control-sm` | 30 | 26 | Compact buttons (banners, toasts, the "N new messages" pill), composer tool buttons |
| `size-icon-button` | 32 | 28 | Icon buttons in headers and toolbars |
| `size-send` | 32 | 28 | The composer's send button |
| `size-row-nav` | 30 | 26 | Sidebar and side-navigation rows |
| `size-row-menu` | 30 | 26 | Menu, list-box and mention-picker rows |
| `size-row-line` | 36 | 32 | One-line list rows with an avatar (members, people, search results) |
| `size-chip` | 28 | 24 | Filter and removable chips |
| `size-reaction` | 26 | 24 | Reaction chips |
| `size-check` | 16 | 14 | Checkbox box and radio circle |
| `size-typing-dot` | 4 | 4 | A typing dot |
| `size-presence-row` | 11 | 9 | Presence badge on size-avatar-row avatars: sidebar DMs, the account strip |
| `size-icon-control` | 18 | 16 | Icon buttons, header actions, composer tools |
| `size-icon-send` | 16 | 14 | The send glyph in the send button |
| `size-emoji-reaction` | 16 | 14 | Emoji in a reaction chip, in a fixed box of this size |
| `size-emoji-jumbo` | 40 | 32 | Emoji in a message that is only emoji (jumbo) |
| `size-avatar-message` | 32 | 28 | Avatar in the message column |
| `size-avatar-row` | 24 | 20 | DMs in the sidebar, avatar stacks |
| `size-rail-tile` | 38 | 34 | Workspace tiles on the rail |
| `layout-rail` | 60 | 56 | Workspace rail |
| `layout-sidebar` | 236 | 236 | Sidebar default width; collapsible |
| `layout-header` | 50 | 44 | Pane header height (also the sidebar head) |
| `space-rail-gap` | 8 | 6 | Between workspace tiles on the rail |
| `space-sidebar-inset` | 8 | 6 | Sidebar rows inset from the sidebar's edges |
| `space-row-x` | 10 | 8 | Padding in nav and menu rows |
| `space-row-icon` | 8 | 8 | Icon to label in rows |
| `space-row-gap` | 2 | 0 | Between nav rows |
| `space-section` | 16 | 12 | Above a sidebar section heading |
| `space-message-plate` | 4 | 4 | Message plate from the pane edge |
| `space-message-x` | 16 | 12 | Padding inside the message plate |
| `space-message-y` | 4 | 2 | Above and below each message; a continuation, below only |
| `space-message-group` | 12 | 8 | More above a new author's run |
| `space-avatar-gap` | 12 | 10 | Avatar to text |
| `space-day` | 12 | 10 | Above and below a day divider |
| `space-composer-edge` | 16 | 12 | Composer from the pane's bottom (its sides: the reading column) |
| `space-composer-field` | 11 × 12 × 4 | 9 × 12 × 2 | Composer field padding: top × sides × bottom |
| `space-typing-dot` | 3 | 3 | Between the typing dots |
| `space-button-x` | 12 | 10 | Button side padding |

- **Gaps between people** are D0's: 2 + 8 + 2 = 12 px in compact and 4 + 12 + 4 = 20 px in comfortable. Within one person's run messages sit 4 and 8 px apart (D0 had 6 and 10).
- **The message plate** sits 4 px from the pane edge in both densities, with 12 and 16 px inside it: D0's 16 px from the edge to the text in compact.
- Compact never goes below the 24-px target: D0's 22-px reactions become 24, and its 18-px small avatars become 20 (§1).

## 7. Motion values

Sumi's motion is instant or nearly: what moves finishes within 120 ms, enters with a fast start and a firm stop, and leaves in a straight line. D0's tokens map to the shared ones: `tick` (80 ms) is `duration-micro`, `duration-small` and `duration-medium`; `quick` (120 ms) is `duration-large` and `duration-page`, and the time `spring-settle` takes; `exit` (60–80 ms, linear) is every exit and `ease-exit`; `mark` (300–400 ms, colour only) is `duration-settle`; `ease-exact` is `ease-enter`. D0 had two speeds, so the durations ladder has three equal steps: small things and medium things both take 80 ms.

| Token | In | Exit |
|---|---|---|
| `duration-micro` | 80 ms | 60 ms |
| `duration-small` | 80 ms | 60 ms |
| `duration-medium` | 80 ms | 60 ms |
| `duration-large` | 120 ms | 80 ms |
| `duration-page` | 120 ms | 80 ms |
| `duration-reduced` | 60 ms | 60 ms |
| `duration-reduced` | 60 ms | 60 ms |

| Token | Value |
|---|---|
| `duration-settle` | 400 ms |
| `duration-arrive` | 0 ms |
| `delay-content` | 0 ms |
| `duration-burst` | 160 ms |
| `duration-loop` | 900 ms |
| `duration-pulse` | 1200 ms |
| `duration-spin` | 800 ms |

| Token | Value | Character | SVG `Easing` |
|---|---|---|---|
| `ease-enter` | `cubic-bezier(0.2, 0, 0, 1)` | Fast start, firm stop | `EaseOutQuint` |
| `ease-exit` | `linear` | Straight out, no lingering | `Linear` |
| `ease-move` | `linear` | Straight | `Linear` |
| `ease-settle` | `cubic-bezier(0.4, 0, 0.6, 1)` | Even | `EaseInOut` |
| `ease-linear` | `linear` | Constant | `Linear` |

`ease-settle` stays a gentle curve, not linear: the shared typing wave and skeleton pulse use it, and GPUI's SVG easing for them is `EaseInOut`. The typing dots step at D0's 0.9 s period (`typing-dots` `step`: one lit at a time, three steps a period, no easing).

| Token | Stiffness, damping, mass | Damping ratio ζ | Overshoot | Time to 95 % / 99 % |
|---|---|---|---|---|
| `spring-settle` | 1600, 80, 1 | 1.00 | none (critically damped) | about 120 / 165 ms |
| `spring-snug` | 2500, 100, 1 | 1.00 | none (critically damped) | about 95 / 135 ms |
| `spring-lift` | 1400, 52, 1 | 0.69 | about 5 % of the travel (from 88 %: peaks near 100.6 %, under half a pixel) | about 75 ms to 95 %, settled by about 175 ms |

- `spring-settle` opens panes and sheets in about D0's 120 ms; `spring-snug` closes them in about its 80 ms. D0's drag spring (stiffness 500, damping 45, about 215 ms) folds into `spring-snug`.
- **`spring-lift` overshoots by about 5 % of its short travel,** which is under half a pixel at reaction sizes: Sumi never overshoots visibly. docs/04 §7.1 lets only `spring-lift` overshoot and asks for "only a little"; here it is less than that, in keeping with D0's "never overshoots".

**The burst and the emoji you add,** in Sumi's style: few dots, a short ring, a linear fade; the emoji dips to D0's key-press 88 % and returns.

| Burst | Value |
|---|---|
| Dots on the ring | 4 |
| Ring radius | 10 → 16 px |
| Ring scale | 80 % → 100 % |
| Alpha | 1 → 0 |
| The emoji you add grows from | 88 % |
| The emoji's growth, at most | 2 px |

**Icon motion values** (docs/04 §8.6 says what each is for). D0's micro-animations give them: the send arrow steps 3 px, the reaction face presses to 88 %, the bell ticks ±10° in 240 ms (`bell` `tick`).

| Token | Value |
|---|---|
| `icon-nudge` | 3 px |
| `icon-dip` | 2 px |
| `icon-swing` | 10° |
| `duration-swing` | 240 ms |
| `icon-grow-from` | 0.88 |
| `icon-press-from` | 0.88 |
| `icon-press-turn` | −10° |
| `icon-sway` | 6° |
| `duration-tint` | 0 ms |
| `duration-tint-hold` | 600 ms |
| `duration-tint` | 0 ms |
| `duration-tint-hold` | 600 ms |

**Movement** (docs/04 §7.2.4):

| Token | Value |
|---|---|
| `move-toast` | 4 px |
| `move-pill` | 4 px |

**Structure variants** (docs/04 §9.0):

| Variant | Choice | What it draws |
|---|---|---|
| `typing-dots` | `step` | One dot lit at a time, stepping with no easing: three steps per `duration-loop` |
| `bell` | `tick` | Three equal ticks of `icon-swing` (one way, back, the first way again), then rest, linear, over `duration-swing` |

At 60 Hz the icon moments (docs/04 §8.6) and the burst run about this many frames: copy 5, chevron 5, inbox 10, send 10, bell 14, the burst 10. The bell ticks to +10°, −10° and +10°, then rests (`bell` `tick`).

Reduce motion is the shared one (docs/04 §7.2.5) at D0's values: its fade is 60 ms each way (`duration-reduced`), and an icon moment tints at once and holds 600 ms.

## 8. Icons

Sumi draws Phosphor's **light** weight (owner, 2026-12-09, after seeing [the icon weights page](design/identity/icon-weights.html)), with marks (`check`, `x`, `plus`, `minus`, `dots`) in light too wherever they appear, and the active set in fill. It replaces the Bootstrap Icons the D0 page showed.

| Weight | Status | Marks | Active (on) | Line units |
|---|---|---|---|---|
| **light** | approved | light | fill | 12 / 256 |

| Size token | px | Line (px) |
|---|---|---|
| `size-icon-xs` | 12 | 0.56 |
| `size-icon-sm` | 14 | 0.66 |
| `size-icon-md` | 16 | 0.75 |
| `size-icon-control` | 18 / 16 | 0.84 / 0.75 |
| `size-icon-send` | 16 / 14 | 0.75 / 0.66 |
| `size-icon-lg` | 20 | 0.94 |
| `size-icon-xl` | 24 | 1.13 |
| `size-icon-empty` | 32 | 1.50 |

**Legibility at 12–14 px, stated honestly.** Nothing was rendered: these are estimates from a coverage model, the WCAG contrast of the icon colour laid over its surface at the line's coverage (a line under one device pixel wide drawn at that fraction).

- **At 2× (Retina, most Macs)** every light line is at least 1.1 device px, so icons reach their colour's full contrast: `text-muted` 6.3:1 in light, 7.6:1 in dark.
- **At 1× (any platform at 100 %, Macs on non-Retina displays included), resting icon buttons** (`text-secondary`, `size-icon-control`) come to about 6.2:1 at 18 px (comfortable) and 4.8:1 at 16 px (compact) in light, 6.7 and 5.6 in dark, 7.0 in high-contrast light at 16 px and 9.4 in high-contrast dark. All pass 3:1 (4.5:1 in high contrast) with room.
- **At 1×, 12–14 px icons in `text-muted` fall below 3:1 in light:** about 2.4:1 at 12 px and 2.9:1 at 14 px; dark 3.2 and 3.9; high-contrast light 3.3 and 4.2 (under its 4.5); high-contrast dark passes, at 5.0 and 6.7. These are chevrons, a chip's ×, the reply quote, the sent check and toned text. Each sits beside text that carries its meaning (docs/04 §1.9). On a Mac at 1× these are the real values: Metal draws the glyph mask as it is. Only the wgpu and D3D11 renderers (Linux and Windows) boost thin masks for dark colours, so there they are the worst case.
- **Levers inside the rules don't close the gap.** Icon buttons rest in `text-secondary`, as D0 drew them, but the 12–14 px icons above sit beside muted text and take its colour (docs/04 §8.3); in `text-secondary` they would give only about 3.0 and 3.8:1. Darkening Sumi's light `text-muted` to L 0.45 (`#535658`) would give only 2.6 and 3.2:1, and darken every time and caption. Phosphor regular at 12–14 px would give about 3.6 and 4.7:1, but docs/04 §8.2 gives one weight at every size, so that needs the owner.
- **K10's Gallery checks Sumi's icons at 100 % on Windows, Linux and a non-Retina Mac.** If 12–14 px icons look faint there, the fix to ask for is regular at 12–14 px for Sumi; that question is open with the owner.

D0's icon micro-animations map to the values in §7: the bell, the send arrow and the reaction press.
