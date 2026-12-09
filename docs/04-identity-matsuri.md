# Kizuna design language v2 · identity part: Matsuri (祭り)

> **Matsuri** (祭り, festival). **A part of** [docs/04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md): the shared rules, names and uses are there (§0 says what a part holds and how a slot is filled).
> **Status:** a slot. D12 fills it from the D0 page and its data, with the generator inputs `docs/design/identities/matsuri_*.py` (every variable is None until then). Until it is filled, Matsuri is not built, not checked and not offered in the identity picker (it is the default identity, so the app opens on the effective default meanwhile).

## 1. Personality and principles

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

**Known D0 conflicts with shared rules** (to resolve when the slot is filled; each needs the lead's or the owner's answer):

- People hues 22 and 310 sit 30° and 42° from the accent (352); docs/04 §2 asks for 50°.
- In light, `bg-raised` equals `bg-overlay` and `bg-sunken` equals `bg-sidebar`; docs/04 §2.2 needs every surface distinct in light and dark.
- The page colours code with its own `code-text`, which is not a shared token: adding it follows the extension rule (docs/04 §0).
- Hard, unblurred shadows on rail tiles, the send button and the pill, where docs/04 §9 gives those none.
- Headings want tracking; GPUI draws 0, so the part records it as a wish (docs/04 §3.2).
- 2-px tile and avatar borders: these become line tokens (`line-stack` and others, docs/04 §4), never raw widths.

## 2. Colour

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 3. Type

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 4. Shape

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 5. Depth

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 6. Density values

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 7. Motion values

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

## 8. Icons

_Slot: D12 writes this from [matsuri.html](design/identity/matsuri.html) and `identity/matsuri.json`._

Weight: **duotone** (approved by the owner on 2026-12-09, after seeing [the icon weights page](design/identity/icon-weights.html)), marks in regular wherever they appear, the active set in fill.
