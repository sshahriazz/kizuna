//! The stills against Noto's own pictures (docs/04 §8.8.1): every still the kit draws from
//! `Noto-COLRv1.ttf` (COLR version 1, through `glifo`) compared with the same emoji in
//! `NotoColorEmoji.ttf`'s bitmaps (CBDT, 136 by 128 at 109 pixels to the em), which
//! `docs/design/kit_emoji.py --pngs` extracts at the pinned font's commit.
//!
//! The bitmap's box is the glyph's advance (1275 units) by its height (1200), so ours is drawn
//! 136 device pixels square and the bitmap sits 4 pixels down in it. Both are compared on
//! premultiplied colour; an emoji fails when either measure is over its tolerance:
//!
//! - **mean:** the mean difference of every channel of every pixel, as a share of 255;
//! - **off:** the share of pixels whose largest channel difference is over 64 (one a person
//!   would see, not the antialiasing of an edge).
//!
//! The sample (`assets/emoji/png-sample`, 26 emoji: gradients, composites, ZWJ sequences,
//! keycaps, flags, a subdivision flag and skin tones) runs with the kit's tests; every emoji
//! runs with
//!
//! ```sh
//! just check-emoji-stills
//! ```
//!
//! Of 3,755, 20 are over the tolerance, and none of them is drawn wrong by the kit ([`KNOWN`]).
//! Chrome, whose Skia is the reference COLRv1 renderer, draws all 20 from the same font as the
//! kit does (a mean of at most 1.33%, off at most 1.58%, the difference being Chrome's whole-pixel
//! baseline). Each keeps a ceiling of what it measured plus half a point, so a change to the
//! renderer that makes one worse still fails, and one that comes to pass the tolerance fails
//! too, to be taken off the list.

use std::path::{Path, PathBuf};

use super::load;
use crate::emoji::catalog::catalog;
use crate::emoji::source::{Drawn, EmojiArt as _, Look};

/// The side drawn: the bitmaps' width.
const SIDE: u32 = 136;
/// The bitmaps' height, and where they sit in our square.
const HEIGHT: u32 = 128;
const TOP: u32 = (SIDE - HEIGHT) / 2;
/// The tolerances (see the module's doc).
const MEAN_MAX: f64 = 0.02;
const OFF_MAX: f64 = 0.03;
/// A pixel is off when a channel differs by more than this.
const OFF_BY: u32 = 64;

/// Why a bitmap is not the reference for its emoji.
const BITMAP_WRONG: &str = "the bitmap is wrong: its gradient's see-through stops came out \
    black (a dark band or cloud); the repository's png/128 at the same commit matches ours \
    (mean 0.25 to 0.30%)";
const ART_APART: &str = "the font's two builds are a pixel apart: thin lines (grids, page \
    lines, outlines) sit about a pixel up or left of the bitmap, which png/128 shares";

/// The emoji over the tolerance, measured at the pinned commit: `(file, mean, off, why)`.
const KNOWN: &[(&str, f64, f64, &str)] = &[
    ("1f631.png", 0.0712, 0.1913, BITMAP_WRONG),
    ("1f630.png", 0.0605, 0.1708, BITMAP_WRONG),
    ("1f636_200d_1f32b.png", 0.0381, 0.0724, BITMAP_WRONG),
    ("1f5d3.png", 0.0451, 0.1426, ART_APART),
    ("1f4c8.png", 0.0417, 0.0671, ART_APART),
    ("1f4c9.png", 0.0385, 0.0605, ART_APART),
    ("1f4c6.png", 0.0319, 0.0632, ART_APART),
    ("1f4c5.png", 0.0316, 0.0635, ART_APART),
    ("1f4ca.png", 0.0312, 0.0613, ART_APART),
    ("1f4c7.png", 0.0250, 0.0566, ART_APART),
    ("1f5d2.png", 0.0171, 0.0696, ART_APART),
    ("1f9b9_1f3fb.png", 0.0165, 0.0496, ART_APART),
    ("1f9b9_1f3fc.png", 0.0158, 0.0470, ART_APART),
    ("1f9b9_1f3fd.png", 0.0153, 0.0465, ART_APART),
    ("1f9b9_1f3fe.png", 0.0150, 0.0460, ART_APART),
    ("1f9b9_1f3ff.png", 0.0148, 0.0444, ART_APART),
    ("1f587.png", 0.0163, 0.0347, ART_APART),
    ("1fa7a.png", 0.0131, 0.0305, ART_APART),
    ("1f1e8_1f1f6.png", 0.0131, 0.0394, ART_APART),
    ("1f4c4.png", 0.0128, 0.0354, ART_APART),
];
/// How much worse than measured a known emoji may get.
const KNOWN_SLACK: f64 = 0.005;

/// How far one still is from its bitmap.
#[derive(Debug, Clone, Copy)]
struct Diff {
    mean: f64,
    off: f64,
}

impl Diff {
    fn passes(self) -> bool {
        self.mean <= MEAN_MAX && self.off <= OFF_MAX
    }

    /// Why `name` fails, if it does: over the tolerance and not known, worse than known, or
    /// known and now passing.
    fn fault(self, name: &str) -> Option<String> {
        let shown = format!(
            "{name}: mean {:.2}%, off {:.2}%",
            self.mean * 100.0,
            self.off * 100.0
        );
        match KNOWN.iter().find(|k| k.0 == name) {
            None if self.passes() => None,
            None => Some(shown),
            Some(_) if self.passes() => Some(format!("{shown}: now passes; take it off KNOWN")),
            Some(&(_, mean, off, _))
                if self.mean > mean + KNOWN_SLACK || self.off > off + KNOWN_SLACK =>
            {
                Some(format!(
                    "{shown}: worse than known ({:.2}%, {:.2}%)",
                    mean * 100.0,
                    off * 100.0
                ))
            }
            Some(_) => None,
        }
    }
}

/// A straight RGBA pixel, premultiplied.
fn premultiplied(p: &[u8]) -> [u32; 4] {
    let a = u32::from(p[3]);
    let c = |i: usize| u32::from(p[i]) * a / 255;
    [c(0), c(1), c(2), a]
}

fn compare(ours: &Drawn, theirs: &image::RgbaImage) -> Diff {
    let (ox, oy) = ours.layout.origin(0);
    let width = ours.layout.width();
    let (mut sum, mut off) = (0_u64, 0_u64);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (((oy + y) * width + ox + x) * 4) as usize;
            let a = premultiplied(&ours.rgba[at..at + 4]);
            let b = if (TOP..TOP + HEIGHT).contains(&y) {
                premultiplied(&theirs.get_pixel(x, y - TOP).0)
            } else {
                [0; 4]
            };
            let d = a.iter().zip(b).map(|(a, b)| a.abs_diff(b));
            let (total, most) = d.fold((0, 0), |(t, m), d| (t + d, m.max(d)));
            sum += u64::from(total);
            off += u64::from(most > OFF_BY);
        }
    }
    let pixels = f64::from(SIDE * SIDE);
    Diff {
        mean: sum as f64 / (pixels * 4.0 * 255.0),
        off: off as f64 / pixels,
    }
}

/// The text written by a file name's hex key (`1f44d_1f3fd.png`).
fn text_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    stem.split('_')
        .map(|hex| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32))
        .collect()
}

/// Each PNG in `dir` against our still, as `(file, diff)`, sorted worst first; and the files
/// no emoji of the build matches.
fn check_dir(dir: &Path) -> (Vec<(String, Diff)>, Vec<String>) {
    let art = load().expect("the art is fetched and bundled (--features noto)");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e} (run kit_emoji.py --pngs)", dir.display()))
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    let side = u16::try_from(SIDE).unwrap_or(u16::MAX);
    let (mut diffs, mut unknown) = (Vec::new(), Vec::new());
    for path in files {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into());
        let emoji = text_of(&path).and_then(|t| catalog().lookup(&t));
        let (Some(emoji), Ok(png)) = (emoji, image::open(&path)) else {
            unknown.push(name);
            continue;
        };
        let Some(ours) = art.draw(emoji, Look::Glyph, side, 30.0) else {
            unknown.push(name);
            continue;
        };
        diffs.push((name, compare(&ours, &png.to_rgba8())));
    }
    diffs.sort_by(|a, b| b.1.mean.total_cmp(&a.1.mean));
    (diffs, unknown)
}

fn report(diffs: &[(String, Diff)]) -> Vec<String> {
    diffs.iter().filter_map(|(name, d)| d.fault(name)).collect()
}

/// Writes each of `names` in `dir` as ours beside theirs (`<name>`, 272 by 136) into `out`.
fn side_by_side(dir: &Path, names: &[&str], out: &Path) {
    let art = load().expect("the art is bundled");
    let side = u16::try_from(SIDE).unwrap_or(u16::MAX);
    let _ = std::fs::create_dir_all(out);
    for name in names {
        let path = dir.join(name);
        let emoji = text_of(&path).and_then(|t| catalog().lookup(&t));
        let (Some(emoji), Ok(png)) = (emoji, image::open(&path)) else {
            continue;
        };
        let Some(ours) = art.draw(emoji, Look::Glyph, side, 30.0) else {
            continue;
        };
        let theirs = png.to_rgba8();
        let (ox, oy) = ours.layout.origin(0);
        let mut both = image::RgbaImage::from_pixel(SIDE * 2, SIDE, image::Rgba([255; 4]));
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = (((oy + y) * ours.layout.width() + ox + x) * 4) as usize;
                let p = &ours.rgba[at..at + 4];
                both.put_pixel(x, y, image::Rgba([p[0], p[1], p[2], p[3]]));
                if (TOP..TOP + HEIGHT).contains(&y) {
                    both.put_pixel(SIDE + x, y, *theirs.get_pixel(x, y - TOP));
                }
            }
        }
        let _ = both.save(out.join(name));
    }
}

#[test]
fn the_sample_stills_match_noto_s_bitmaps() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/emoji/png-sample");
    let (diffs, unknown) = check_dir(&dir);
    assert!(unknown.is_empty(), "not in the build: {unknown:?}");
    assert_eq!(diffs.len(), 26, "the sample");
    let failed = report(&diffs);
    assert!(failed.is_empty(), "failed:\n{}", failed.join("\n"));
}

#[test]
#[ignore = "every emoji: `just check-emoji-stills` (after kit_emoji.py --pngs)"]
fn every_still_matches_noto_s_bitmaps() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/kit-emoji-cache/noto-png");
    let started = std::time::Instant::now();
    let (diffs, unknown) = check_dir(&dir);
    let failed = report(&diffs);
    let over = diffs.iter().filter(|(_, d)| !d.passes()).count();
    println!(
        "{} stills compared in {:.1} s; {over} over the tolerance ({} known); {} failed; {} not \
         in the build",
        diffs.len(),
        started.elapsed().as_secs_f64(),
        KNOWN.len(),
        failed.len(),
        unknown.len()
    );
    for (name, d) in diffs.iter().take(40) {
        let why = KNOWN.iter().find(|k| k.0 == name).map_or("", |k| k.3);
        println!(
            "{name}: mean {:.2}%, off {:.2}% {why}",
            d.mean * 100.0,
            d.off * 100.0
        );
    }
    assert!(unknown.is_empty(), "not in the build: {unknown:?}");
    let unchecked: Vec<&str> = KNOWN
        .iter()
        .map(|k| k.0)
        .filter(|known| !diffs.iter().any(|(name, _)| name == known))
        .collect();
    assert!(
        unchecked.is_empty(),
        "known but not compared (no bitmap; take them off KNOWN?): {unchecked:?}"
    );
    // `KIZUNA_EMOJI_STILLS_OUT=<dir>`: each still over the tolerance drawn beside its bitmap.
    if let Some(out) = std::env::var_os("KIZUNA_EMOJI_STILLS_OUT") {
        let names: Vec<&str> = diffs
            .iter()
            .filter(|(_, d)| !d.passes())
            .map(|(n, _)| n.as_str())
            .collect();
        side_by_side(&dir, &names, Path::new(&out));
    }
    assert!(failed.is_empty(), "failed:\n{}", failed.join("\n"));
}
