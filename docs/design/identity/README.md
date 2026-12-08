# Identity directions for desktop v2 (D0)

Desktop v2 gets a new visual identity (owner decision, 2026-12-08). These pages offer three complete, deliberately different directions so the owner can pick one or a mix (step Q1 in `docs/CLIENT-WORKLIST.md`). The chosen direction then becomes design language v2 (V0.4: `docs/04-DESIGN-LANGUAGE.md` rewritten, tokens generated). Nothing here reuses v1's calm indigo-violet identity.

| Direction | In one line | Page |
|---|---|---|
| **Washi** 和紙 (paper) | Warm and friendly: warm paper neutrals, a tea-green teal accent, Figtree with Fraunces titles, round shapes, comfortable density, soft paper shadows, motion that eases in and settles | `washi.html` |
| **Sumi** 墨 (ink) | Precise and technical: graphite neutrals, signal orange with ink-black text, IBM Plex Sans and Mono, sharp 2–6 px corners, compact, flat hairlines, instant motion that never overshoots | `sumi.html` |
| **Matsuri** 祭り (festival) | Expressive and playful: plum-tinted neutrals, fuchsia, a colour per person, Plus Jakarta Sans with Bricolage Grotesque titles, chunky 2 px outlines, hard zero-blur "sticker" shadows, springs on delight | `matsuri.html` |

`index.html` shows the three side by side (palette strips, a type sample, a crop of the chat screen in light and dark) with a trade-off table and a recommendation.

Each direction page has: personality and principles; the palette (12-step neutral and accent scales with a role per step, status sets, people colours; light, dark and both high-contrast themes; every semantic token); typography (families with licences, ramp, numerals); shape, space, density and depth; motion (durations, curves, springs and live demos, each beside its reduce-motion version); icons (set, licence, the shared icon list and three micro-animations); emoji; the sample channel in light and dark side by side; high-contrast crops; and the contrast results.

## Opening the pages

Open any `.html` file here straight from disk in a browser; no server is needed. Fonts (Google Fonts) and the Fluent emoji (jsDelivr) load from public CDNs for the preview only; offline, the pages fall back to system fonts and the emoji's text. Nothing is bundled and no font files are committed.

Your OS settings are respected: the page chrome follows light or dark and "Increase contrast"; the demos switch to their reduce-motion versions when Reduce motion is on (each demo also shows that version beside it).

## Icon weights (D11)

`icon-weights.html` compares Phosphor's weights (thin, light, regular, bold, duotone) for the three identities, each in its D0 colours and text face, beside the text it sits next to, before the weights are locked (docs/04 §8). It opens from disk with no network: glyphs, fonts and colours are inlined.

```sh
python3 -I docs/design/identity/fetch_icons.py      # once, with a network: icons, fonts, manifest (validated)
python3 -I docs/design/identity/draw_icons.py       # our smiley-plus, on Phosphor's grid
python3 -I docs/design/identity/icon_weights.py     # write icon-weights.html (offline)
```

`tokens.py --check` checks the page is fresh, every icon file matches the manifest and our drawings are fresh. The fonts in `src/fonts/` are fontsource's copies of Google Fonts' Latin woff2 subsets (OFL 1.1; each family's licence beside them), for this page only.

## Checking contrast

```sh
python3 docs/design/identity/contrast.py            # every pair, every theme; exits 1 if any fails
python3 docs/design/identity/contrast.py --summary  # one line per theme
python3 docs/design/identity/contrast.py washi      # one direction
```

The script (Python 3, standard library only) converts each palette from OKLCH to sRGB, reducing chroma until the colour fits the sRGB gamut so hue and lightness hold, resolves every semantic token, and checks each foreground and background pair the pages draw against WCAG 2.2: text on every surface, secondary and muted text, accent text, text on the accent, mentions, badges, status text and status icons, code colours, avatar initials, person-coloured names, control borders, the focus ring, unread marks and presence dots. Minimums are 4.5:1 for text and 3:1 for UI parts; the high-contrast themes ask for 7:1 and 4.5:1. All 1,176 pairs (98 per theme, four themes, three directions) pass.

## Changing a palette or a page

- Palettes are data: `washi.json`, `sumi.json`, `matsuri.json`. Each has a lightness ladder per theme, scales (hue, chroma and per-step overrides, OKLCH), people hues, and the semantic tokens of four themes (light, dark, `hc-light`, `hc-dark`) as scale steps, other tokens, hex or OKLCH. Defaults for every token are in `contrast.py`.
- The pages are generated: `python3 docs/design/identity/build.py` writes the four `.html` files from `src/` (`page.css` and `chat.html` are shared; `<direction>.html` and `.css` hold each direction's text, skin and motion). Edit the sources, then rebuild and rerun the contrast check.
- Motion demos change opacity, colour, size and offsets only, never a transform on a box, because GPUI divs have no transform; only SVG (icons, the reaction burst, Matsuri's typing dots) scales, rotates and moves.

## Licences

| What | Licence |
|---|---|
| Figtree, Fraunces, DM Mono, IBM Plex Sans and Mono, Plus Jakarta Sans, Bricolage Grotesque, Space Mono | SIL Open Font License 1.1 |
| Noto Color Emoji | SIL Open Font License 1.1 |
| Fluent Emoji (flat and 3D) | MIT |
| Tabler Icons, Phosphor Icons, Bootstrap Icons | MIT; copies of the SVGs and each licence are in `src/icons/` (see its README for versions and original names) |

Before a direction is adopted, check for its fonts that the static files to bundle exist upstream (GPUI uses static fonts only). Fraunces and Bricolage Grotesque are variable upstream; if their repositories don't ship the static instance chosen, it is cut once with fontTools, which the OFL allows (mind any Reserved Font Name).
