# Bundled icons

[Lucide](https://github.com/lucide-icons/lucide) 1.87.0 (`lucide-static` on npm), ISC licence
(`LICENSE.txt`, which also carries the MIT notice of the Feather icons Lucide derives from). The
licence ships in the app's notices (Diagnostics → Open-source licences).

Embedded in the binary by `src/icon.rs` (one `Icon` per file). Each file is Lucide's SVG with the
comment and class removed and the stroke set to **1.5** (design language §8); a test checks this.

To add an icon: copy it from the `lucide-static` package's `icons/` folder, apply the same
changes, add a line to the `icons!` list in `src/icon.rs`, and keep the list sorted.
