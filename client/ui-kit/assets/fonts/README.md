# Bundled fonts

Embedded in the desktop binary (docs/04-DESIGN-LANGUAGE.md §3), so text looks the
same on every OS. Both are SIL Open Font License 1.1 without Reserved Font Names,
so subsetting them is allowed under their original names. Their licences ship in
the app's notices (Diagnostics → Open-source licences).

| File | Font | Version | Source |
|---|---|---|---|
| `Inter-{Regular,Medium,SemiBold,Bold,Italic,BoldItalic}.ttf` | Inter | 4.1 | https://github.com/rsms/inter/releases/tag/v4.1 (`extras/ttf/`) |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono | 2.304 | https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304 (`fonts/ttf/`) |

Subset to Latin, Latin Extended, IPA/diacritics, punctuation, currency, arrows,
maths, technical (⌘ ⌥ ⇧), box drawing, geometric shapes and ✓ ✗; every OpenType
feature kept (`tnum` for timestamps). Emoji come from the OS colour emoji font.

```bash
pip install 'fonttools>=4,<5'
U="U+0000-024F,U+0259,U+02B0-02FF,U+0300-036F,U+1E00-1EFF,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2500-257F,U+25A0-25FF,U+2713,U+2717,U+FEFF,U+FFFD"
pyftsubset Inter-Regular.ttf --unicodes="$U" --layout-features='*' --name-IDs='*' --name-languages='*' --output-file=Inter-Regular.ttf
```
