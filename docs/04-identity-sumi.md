# Kizuna design language v2 · identity part: Sumi (墨)

> **Sumi** (墨, ink). **A part of** [docs/04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md): the shared rules, names and uses are there (§0 says what a part holds and how a slot is filled).
> **Status:** a slot. D13 fills it from the D0 page and its data, with the generator inputs `docs/design/identities/sumi_*.py` (every variable is None until then). Until it is filled, Sumi is not built, not checked and not offered in the identity picker.

## 1. Personality and principles

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

**Known D0 conflicts with shared rules** (to resolve when the slot is filled; each needs the lead's or the owner's answer):

- People hues 25 and 85 sit 22° and 38° from the accent (47); docs/04 §2 asks for 50°.
- `bg-raised` equals `bg-app`; docs/04 §2.2 needs every surface distinct in light and dark.
- The page needs `badge-bg` and `badge-text`, which are not shared tokens: adding them follows the extension rule (docs/04 §0).
- Labels and meta are set in Plex Mono, the code face, but docs/04 §3.1 gives the code face to code only (and `tokens.py --check` holds every part to that). Either those roles move to the text face, or the owner approves a promotion (docs/04 §0) that lets a part set `label`, `caption` or `micro` in the code face.
- The rail pill is 2 px: that is the part's `line-rail-pill` width, not a raw number (docs/04 §4).

## 2. Colour

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 3. Type

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 4. Shape

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 5. Depth

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 6. Density values

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 7. Motion values

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

## 8. Icons

_Slot: D13 writes this from [sumi.html](design/identity/sumi.html) and `identity/sumi.json`._

Weight: **light** (approved by the owner on 2026-12-09, after seeing [the icon weights page](design/identity/icon-weights.html)), marks in light wherever they appear, the active set in fill. D13 checks its legibility at 12–14 px.
