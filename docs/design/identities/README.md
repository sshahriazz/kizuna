# Identities: the generator inputs

Kizuna has three identities, Matsuri, Washi and Sumi (docs/04 §0). The shared design language is
[`docs/04-DESIGN-LANGUAGE.md`](../../04-DESIGN-LANGUAGE.md); each identity's values and wishes are
its **part**, `docs/04-identity-<id>.md`. This folder holds what the generators read for each part.

## What is here

| File | Holds | Part heading |
|---|---|---|
| `<id>.py` | The meta: name, kanji, meaning, whether it is the default, the task that fills it, its part, its D0 page and data, and its icon weight | 8. Icons |
| `<id>_colour.py` | Ladders, scales, people hues and names, every token's light and dark recipe, the high-contrast changes | 2. Colour |
| `<id>_type.py` | The text, title and code faces, every role's values, italic, initials, the title fallback, numerals | 3. Type |
| `<id>_shape.py` | Radii, the corners of avatars, tiles and pills, line widths, both values of every density token, the shape structure variants (docs/04 §9.0) | 4. Shape, 6. Density values |
| `<id>_depth.py` | Drop layers in paint order (bottom first), the rim, the high-contrast outline | 5. Depth |
| `<id>_motion.py` | Durations, special durations, curves, springs, the burst, icon motion values, the motion structure variants (docs/04 §9.0) | 7. Motion values |

`washi_*.py` is the worked example: every variable's shape is there.

## A part's eight headings

1. Personality and principles · 2. Colour · 3. Type · 4. Shape · 5. Depth · 6. Density values ·
7. Motion values · 8. Icons. A filled part pastes the tables `python3 docs/design/tokens.py --markdown <id>`
prints (§2 comes from `palette.py --markdown <id>`) and adds its own words around them. A slot part
has the eight headings, each with its slot line, and nothing else but its proposed icon weight and the
known conflicts between its D0 page and the shared rules.

## Status of a module

`identity.py` loads each module by file path and reads its variables:

- **empty**: every variable is `None`. The identity is a slot: listed, not built, not checked.
- **complete**: every variable is set. `palette.py` builds an identity whose colour module is complete;
  `tokens.py` builds one only when all five modules are.
- **partial**: some set, some `None`. An error in every check, naming the missing variables. Fill a
  module in one change.

`tokens.py --strict` (and `palette.py --strict`) also fail while any identity is not complete; Q2 and
K1 need them to pass. The default identity is Matsuri; while it is a slot the generators use the
**effective default**, the first complete identity in `identity.ORDER`.

## Rules for changing a part

- **Extension.** A token the shared list lacks needs the lead's approval (the owner's if it changes
  what people see). Add it to the shared module and docs/04 with its use, and give it a value in every
  complete identity in the same change; Washi's starts as a no-op alias, so its diff shows no change.
- **Promotion.** A wish one part states becomes a shared rule only with the owner's approval; it then
  moves into docs/04 and leaves the parts, and every complete part is checked against it.
- **Limits.** `tokens.py --check` holds every complete part to docs/04's shared rules: control and
  row heights even, targets at least 24 in both densities, compact never larger than comfortable,
  icons and text centred on whole pixels, `caption`'s line fitting the section row and the status bar, every line at
  least 1 (`line-avatar` may be 0: none), every corner's fraction above 0 and at most 0.5 and its
  limit at least 1 px or none, the type variants of docs/04 §3.2, the code face for code and
  `caption` only (the gutter time takes `caption`'s face), icon movement at most 4 px, icon scales below 1, and every weight a part asks for
  a style its face bundles (`geometry.limit_problems`, `type_ramp.key_problems`,
  `motion.key_problems`).
- Every number a part states comes from these files; `tokens.py --check` fails if a part's tables
  differ from them, and `doc_lint.py` fails if docs/04 states an identity's look.

## `identities/` and `identity/`

- `docs/design/identities/` (this folder): the generator inputs, read by `palette.py` and `tokens.py`.
- `docs/design/identity/`: the D0 work, the three identity pages the owner chose from
  (`matsuri.html`, `washi.html`, `sumi.html`), their data (`<id>.json`), the icon weights page, the
  fonts and icons fetched for them, and the scripts that build those pages. A slot is filled from there.
