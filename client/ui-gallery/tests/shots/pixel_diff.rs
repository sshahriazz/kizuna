//! Comparing a picture with its baseline (`just shots`, `tests/shots/main.rs`), ported from v1.

use image::{Rgba, RgbaImage};

/// How far apart two pixels' channels may be and still count as the same
/// (the same machine draws the same frame identically; this only forgives
/// rounding).
pub const TOLERANCE: u8 = 2;

/// What changed between a baseline and a new picture.
pub struct Diff {
    /// Pixels that differ (all of them when the sizes differ).
    pub changed: usize,
    pub total: usize,
    /// Where the changes are: `(x, y, width, height)` in pixels.
    pub bounds: Option<(u32, u32, u32, u32)>,
    /// The new picture faded, with what changed in magenta.
    pub picture: RgbaImage,
}

fn same(a: &Rgba<u8>, b: &Rgba<u8>) -> bool {
    a.0.iter()
        .zip(b.0.iter())
        .all(|(x, y)| x.abs_diff(*y) <= TOLERANCE)
}

/// Compares `new` with `baseline`.
#[must_use]
pub fn diff(baseline: &RgbaImage, new: &RgbaImage) -> Diff {
    let total = (new.width() * new.height()) as usize;
    if baseline.dimensions() != new.dimensions() {
        return Diff {
            changed: total,
            total,
            bounds: Some((0, 0, new.width(), new.height())),
            picture: new.clone(),
        };
    }
    let mut picture = RgbaImage::new(new.width(), new.height());
    let mut changed = 0;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, px) in new.enumerate_pixels() {
        let out = if same(px, baseline.get_pixel(x, y)) {
            // Faded towards white, so the magenta stands out.
            let fade = |c: u8| 255 - (255 - c) / 4;
            Rgba([fade(px[0]), fade(px[1]), fade(px[2]), 255])
        } else {
            changed += 1;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            Rgba([255, 0, 200, 255])
        };
        picture.put_pixel(x, y, out);
    }
    Diff {
        changed,
        total,
        bounds: (changed > 0).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1)),
        picture,
    }
}
