//! The tool that picks each animation's rest frame: the frame of its cycle closest to its
//! still (docs/04 §8.8.3 "Stopping shows the rest frame"; Noto's files start mid-gesture for
//! some emoji). Run it after `docs/design/kit_emoji.py --art` changes the art, then commit
//! `assets/emoji/rest.tsv`:
//!
//! ```sh
//! KIZUNA_UPDATE_EMOJI_REST=1 cargo nextest run -p kizuna-ui-kit --features noto \
//!     --run-ignored only rest_frames
//! ```
//!
//! Both are drawn 64 device pixels square (§8.8.1: "the smallest pixel difference at 64 px")
//! and compared pixel by pixel on premultiplied colour.
//!
//! The file's `# rows` line is the SHA-256 of its rows, so `kit_emoji.py --check` finds a row
//! edited by hand; [`a_sample_of_rest_frames_is_what_the_tool_picks`] picks a sample's frames
//! again (😀's among them) in every `noto` test run.

use std::fmt::Write as _;

use sha2::{Digest as _, Sha256};

use super::{NotoArt, load, lottie};
use crate::emoji::catalog::{Emoji, catalog};
use crate::emoji::source::{Drawn, EmojiArt as _, Look, file_key};

/// The side both are drawn at.
const SIDE: u32 = 64;
/// The cells compared: one cycle at `emoji-fps` (Matsuri's 30; every identity's today).
const FPS: f32 = 30.0;

/// How far cell `cell` of `sheet` is from `still`'s only cell.
fn distance(still: &Drawn, sheet: &Drawn, cell: u32) -> u64 {
    let (sx, sy) = still.layout.origin(0);
    let (cx, cy) = sheet.layout.origin(cell);
    let mut sum = 0_u64;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = |d: &Drawn, ox: u32, oy: u32| {
                let i = (((oy + y) * d.layout.width() + ox + x) * 4) as usize;
                let a = u64::from(d.rgba[i + 3]);
                [0, 1, 2]
                    .map(|c| u64::from(d.rgba[i + c]) * a / 255)
                    .into_iter()
                    .chain([a])
            };
            sum += at(still, sx, sy)
                .zip(at(sheet, cx, cy))
                .map(|(a, b)| a.abs_diff(b))
                .sum::<u64>();
        }
    }
    sum
}

/// The digest of the art the frames are picked from: `manifest.json`'s `art_digest`, which
/// `kit_emoji.py --check` compares with the header.
fn art_digest() -> String {
    let manifest = include_str!("../../../assets/emoji/manifest.json");
    let at = manifest
        .find("\"art_digest\"")
        .expect("the manifest has art_digest");
    manifest[at..]
        .split('"')
        .nth(3)
        .expect("art_digest is a string")
        .to_owned()
}

/// `emoji`'s file key, its animation's first frame and its rest frame: the frame of its cycle
/// closest to its still.
fn pick(art: &NotoArt, emoji: &Emoji) -> Option<(String, f64, f64)> {
    let key = file_key(&emoji.text);
    let comp = art.animation(&key)?;
    let start = comp.frames.start;
    let side = u16::try_from(SIDE).unwrap_or(u16::MAX);
    let still = art.draw(emoji, Look::Glyph, side, FPS)?;
    let sheet = lottie::draw(&comp, start, true, SIDE, FPS)?;
    let best = (0..sheet.layout.cells)
        .min_by_key(|&cell| distance(&still, &sheet, cell))
        .unwrap_or(0);
    Some((key, start, lottie::frame_at(&comp, start, best, FPS)))
}

/// The `# rows` digest of `rows`: SHA-256 of their text, in hex.
fn rows_digest(rows: &str) -> String {
    Sha256::digest(rows.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

/// Every animated emoji's rest frame, as `rest.tsv` holds them.
fn rest_frames(art: &NotoArt) -> String {
    let mut rows = String::new();
    for emoji in catalog().all().iter().filter(|e| art.has_animation(e)) {
        let Some((key, start, frame)) = pick(art, emoji) else {
            continue;
        };
        if (frame - start).abs() > f64::EPSILON {
            let _ = writeln!(rows, "{key}\t{frame}");
        }
    }
    let mut out = String::from(
        "# Each animation's rest frame (the frame closest to its still), by file key.\n\
         # Written by client/ui-kit/src/emoji/raster/rest_tool.rs from the art below (manifest.json's\n\
         # art_digest); a key not here rests on its first frame. `rows` is the SHA-256 of the rows.\n",
    );
    let _ = writeln!(out, "# art {}", art_digest());
    let _ = writeln!(out, "# rows {}", rows_digest(&rows));
    out + &rows
}

#[test]
#[ignore = "a tool: rewrites assets/emoji/rest.tsv from the fetched art"]
fn rest_frames_are_written() {
    if std::env::var_os("KIZUNA_UPDATE_EMOJI_REST").is_none() {
        return;
    }
    let art = load().expect("the art is fetched and bundled (--features noto)");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/emoji/rest.tsv");
    std::fs::write(path, rest_frames(&art)).expect("rest.tsv is writable");
}

#[test]
fn a_sample_of_rest_frames_is_what_the_tool_picks() {
    let Some(art) = load() else {
        return; // No art bundled: every emoji is drawn as text, and rests on nothing.
    };
    let animated: Vec<&Emoji> = catalog()
        .all()
        .iter()
        .filter(|e| art.has_animation(e))
        .collect();
    // 😀 (first in the picker), then one in every 97: about 1% of the table, across it.
    let sample: Vec<&Emoji> = animated.iter().copied().step_by(97).collect();
    assert_eq!(
        sample.first().map(|e| &*e.text),
        Some("\u{1f600}"),
        "the sample starts with 😀"
    );
    for emoji in sample {
        let (key, start, frame) = pick(&art, emoji).expect("an animation, drawn");
        let listed = art.rest.get(&key).copied().unwrap_or(start);
        assert!(
            (listed - frame).abs() <= f64::EPSILON,
            "{key} rests on frame {listed} in rest.tsv, the tool picks {frame}: run it again"
        );
    }
}
