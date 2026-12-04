# Bundled fonts

Embedded in the desktop binary (docs/04-DESIGN-LANGUAGE.md §3). Inter is the UI
font on Windows and Linux only (macOS uses its system font, SF Pro), so the
macOS build leaves it out; JetBrains Mono is in every build. Both are SIL Open Font License 1.1 without Reserved Font Names,
so subsetting them is allowed under their original names. Their licences ship in
the app's notices (Diagnostics → Open-source licences).

| File | Font | Version | Source |
|---|---|---|---|
| `Inter-{Regular,Medium,SemiBold,Bold,Italic,BoldItalic}.ttf` | Inter | 4.1 | https://github.com/rsms/inter/releases/tag/v4.1 (`extras/ttf/`) |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono | 2.304 | https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304 (`fonts/ttf/`) |

Subset to Latin, Latin Extended, IPA/diacritics, punctuation, currency, arrows,
maths, technical (⌘ ⌥ ⇧), box drawing, geometric shapes and ✓ ✗. OpenType
features: only those text is shaped with (GPUI's `calt`, `kern`, marks, `case`,
`ccmp`, `locl`, and `tnum` for timestamps); the stylistic sets and character
variants are dropped with their glyphs (−26 %, every screen pixel-identical).
Hinting is kept for Windows at low DPI (dropping it would save another 330 KB).
Emoji come from the OS colour emoji font.

```bash
pip install 'fonttools>=4,<5'
U="U+0000-024F,U+0259,U+02B0-02FF,U+0300-036F,U+1E00-1EFF,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2500-257F,U+25A0-25FF,U+2713,U+2717,U+FEFF,U+FFFD"
pyftsubset Inter-Regular.ttf --unicodes="$U" --layout-features='calt,case,ccmp,locl,kern,mark,mkmk,tnum' --name-IDs='*' --name-languages='*' --output-file=Inter-Regular.ttf
```
