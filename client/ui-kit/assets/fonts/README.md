# Bundled fonts

The faces of the three identities (docs/04-DESIGN-LANGUAGE.md §3, each identity part's §3, Font
files). One set on every OS; all static TrueType. `build.rs` stores each file deflated in the
binary; `fonts::register` unpacks and registers an identity's files the first time it is shown.
Every licence text ships in the app's notices.

Every file is upstream bytes at the pinned commit except `Fraunces14pt-SemiBold.ttf`, which is cut
from the variable font by `cut_fraunces.py` (docs/04-identity-washi.md, Cuts). Nothing is subset:
IBM Plex reserves the name "Plex" and must ship unmodified (docs/04 §3.6), and the other families
gain little (Figtree and the code faces are already small).

| Identity | File | Upstream (pinned commit) | Version | SHA-256 |
|---|---|---|---|---|
| Matsuri | `PlusJakartaSans-{Regular,Medium,Bold,ExtraBold,Italic,BoldItalic}.ttf` | `github.com/tokotype/PlusJakartaSans` `fonts/ttf/`, `18d1cd2f7ea10481919d2f05c1f7064b7307fc26` | 2.071 | below |
| Matsuri | `BricolageGrotesque-ExtraBold.ttf` | `github.com/ateliertriay/bricolage` `fonts/ttf/`, `84745e5b96261ae5f8c6c856e262fe78d1d6efdd` | 1.001 | below |
| Matsuri | `SpaceMono-Regular.ttf` | `github.com/googlefonts/spacemono` `fonts/ttf/`, `329858c2c4dbd3476f972a4ae00624b018cf4b81` | 1.003 | below |
| Washi | `Figtree-{Regular,SemiBold,Bold,Italic,BoldItalic}.ttf` | `github.com/erikdkennedy/figtree` `fonts/ttf/`, `48ad76bba9fa1d25241f5ef53382bf8143055ff5` | 2.001 | below |
| Washi | `Fraunces14pt-SemiBold.ttf` (cut) | `github.com/undercasetype/Fraunces` `fonts/variable/Fraunces[SOFT,WONK,opsz,wght].ttf`, `ea507ccb0a2a8a3f8644385c4de7fa3fa1078ffe` | 1.003 | below |
| Washi | `DMMono-Regular.ttf` | `github.com/googlefonts/dm-mono` `exports/`, `57fadabfb200a77de2812540026c249dc3013077` | 1.000 | below |
| Sumi | `IBMPlexSans-{Regular,SemiBold,Italic,SemiBoldItalic}.ttf` | `github.com/IBM/plex` `packages/plex-sans/fonts/complete/ttf/`, `2e90fe366fdc27c12682db13e5aa20ded3d90908` | 3.006 | below |
| Sumi | `IBMPlexMono-{Regular,Medium,SemiBold}.ttf` | `github.com/IBM/plex` `packages/plex-mono/fonts/complete/ttf/`, `2f9ba1b25957d958db71a849e85d72e3ecfb845a` | 2.005 | below |

Licences (all SIL Open Font License 1.1; only IBM Plex has a Reserved Font Name, "Plex"):
`PlusJakartaSans-OFL.txt`, `BricolageGrotesque-OFL.txt`, `SpaceMono-OFL.txt`, `Figtree-OFL.txt`
and `Fraunces-OFL.txt` are each repository's `OFL.txt` at the commit above; `IBMPlex-OFL.txt` is
`packages/plex-sans/LICENSE.txt` at the Sans commit; `DMMono-OFL.txt` is `google/fonts`
`ofl/dmmono/OFL.txt` at `d0623a232f5b64f5e1963dc88c66d7de8f25f872` (the DM Mono repository has
none).

```text
20ca28c496aef07993031176c1a02da6959682abbc4cbf73776f83e63ef80c00  BricolageGrotesque-ExtraBold.ttf
55b4c98f123daebb3ed27947ba47b2af00554fc6284d639a540bcef5e6258ad2  DMMono-Regular.ttf
71a35e2bd92a05427e2dc9897bab41f8a865800e148238007735b5934508198a  Figtree-Bold.ttf
a79c6930ff01245bc1c809acfe80e8defe55cbd21086f12b148e382548f220e2  Figtree-BoldItalic.ttf
462e367f49de2d2b09b712be18a4026c66f196455388d904f1038e8d1c859e11  Figtree-Italic.ttf
448d74e778cc9774db27bd86cf451bba982b2e4dc348f610390eb6e3439cf6ca  Figtree-Regular.ttf
35fc4508d627f8402a7d5ae91d842d1adb36846eea902c0a849642afecd0ac74  Figtree-SemiBold.ttf
12f3530198507de020ce671dc3843774a54c2f21ef7185302b8c5d0a7352bfae  Fraunces14pt-SemiBold.ttf
98fbd727aae340b236955879dabed4d991aac9e8e90b3b2a67ce4a59221cc97c  IBMPlexMono-Medium.ttf
7c6fbddca4b700be918f5f6183d9bd4464fa427fe435f0b480d77fe2bb8c5a43  IBMPlexMono-Regular.ttf
f04d7c488ddf7d1fa99f2574efc3406ea4cbe17bb1af3a1ab960f84d0c96a172  IBMPlexMono-SemiBold.ttf
fbcfd6c96fb6188d3d65498e6f8e9719c2a3c0c2932e09255b01bd6d7c78ca12  IBMPlexSans-Italic.ttf
b47ebd72b5ce53b60f909033ff84d6fc12358cc147e2981f8c321ad3f36246b6  IBMPlexSans-Regular.ttf
c51119b25f4a296da2b66edf3201b9aa1735091ed7efc1fca0313346f3851a4d  IBMPlexSans-SemiBold.ttf
db63c46fb25a428eabc11c3b0dcb7fc208898128fb8fb32a6bc888e2f22a8b5f  IBMPlexSans-SemiBoldItalic.ttf
5f5342ef76862b5b5365d1dff1a667629dfa484e388dd602552f647219c3870f  PlusJakartaSans-Bold.ttf
333bf7237f496aefdd71de40c7cc5452394d5f842a85dad00629d4007ad3c6d7  PlusJakartaSans-BoldItalic.ttf
7d60d21b5dec501c77437e80aabd539f1d7a7b0ac7d4ada361d4d42abc7c55ea  PlusJakartaSans-ExtraBold.ttf
140ae2bc35471386ca0a4a2a91cdae2f7ed600e70745a25293cc8db08754cd7c  PlusJakartaSans-Italic.ttf
c77bab757d7402ec6d9341d5f7ddaafb2474e17026792697ba4624c7dc89caf7  PlusJakartaSans-Medium.ttf
bd6276d4060e3b1ebc45047469e0bb86b08f301ba681cdf1ceb6245ea10478d2  PlusJakartaSans-Regular.ttf
95837e182baeeada83368f7748db28357f0a1b75c6b84ff7065b5edf933c8e18  SpaceMono-Regular.ttf
```

## The Fraunces cut

```bash
python3 -m venv .venv && .venv/bin/pip install 'fonttools>=4,<5'   # checked with 4.60.2
.venv/bin/python cut_fraunces.py 'Fraunces[SOFT,WONK,opsz,wght].ttf' Fraunces14pt-SemiBold.ttf
```

The result is 78,820 bytes, 698 glyphs, 26 code points baked to their WONK 0 forms, features
`aalt case liga locl ss01`, weight class 600, family "Fraunces 14pt" (name ID 16), and the hash
above. It is unhinted (docs/04-identity-washi.md, Cuts, step 5).

## What K1 checked in the files (fontTools 4.60.2)

- Every file starts with `00 01 00 00` (TrueType outlines); the kit's font test checks this too.
- **Family names.** Each identity's `family` is name ID 16 where a file has one, else ID 1:
  Plus Jakarta Sans Medium and ExtraBold, Figtree SemiBold, Bricolage ExtraBold and the
  Plex Sans SemiBolds set ID 1 to a style-specific family ("Plus Jakarta Sans Medium",
  "IBM Plex Sans SmBld", "IBM Plex Mono Medm") and ID 16 to the shared one. GPUI asks for the ID 16 family and a weight.
- **`tnum`** is in Plus Jakarta Sans and Figtree (every style) and Bricolage; not in the Plex
  faces, whose figures are tabular by default, nor in the code faces (fixed width).
- **Coverage** (code points): Plus Jakarta Sans has 62 in Latin Extended-B, 3 Greek, no Cyrillic,
  full Vietnamese; Bricolage 11 Latin Extended-B, full Vietnamese; Space Mono 33 Latin Extended-B,
  full Vietnamese; Figtree 7 Latin Extended-B, 2 Vietnamese; Fraunces 64 Latin Extended-B, full
  Vietnamese; DM Mono 8 Latin Extended-B; Plex Sans 33 Latin Extended-B, 73 Greek, 192 Cyrillic,
  full Vietnamese; Plex Mono the same but 1 Greek. U+202F is only in Bricolage and the Plex faces.
- **Designers** (name ID 9): Gumpita Rahayu; Mathieu Triay; Colophon Foundry + Benjamin Critton
  (Space Mono); Erik Kennedy; Phaedra Charles and Flavia Zimbardi; Colophon Foundry (DM Mono);
  Mike Abbink, Paul van der Laan, Pieter van Rosmalen.
