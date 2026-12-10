//! What draws emoji art (docs/04 §8.8.1, §8.8.7 item 2): Noto's stills (the pinned
//! `Noto-COLRv1.ttf`'s glyphs) and Noto's animations (gzipped Lottie), rasterised off the main
//! thread at the exact device size. The kit's [`super::assets`] calls an [`EmojiArt`]; the
//! build's is Noto's ([`super::raster`], the `noto` feature, when the art was fetched), and
//! tests use [`TestArt`]. With none, emoji are drawn as text.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::catalog::Emoji;
use super::sheet::SheetLayout;

/// Which picture of an emoji.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    /// Its still from the font: the grid, menus, the skin-tone choices, and every emoji Noto
    /// doesn't animate.
    Glyph,
    /// Its animation's rest frame: the still of an animated emoji wherever it can play.
    Rest,
    /// Every frame, at `emoji-fps`, starting at the rest frame: while it plays.
    Sheet,
}

/// A rasterised picture: straight-alpha RGBA pixels, `layout.width() × layout.height()` (the
/// picture cache turns them into the BGRA GPUI draws).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub layout: SheetLayout,
    pub rgba: Vec<u8>,
}

/// Draws emoji art. Called on the background executor; must not block on the main thread.
pub trait EmojiArt: Send + Sync + 'static {
    /// It can draw stills ([`Look::Glyph`]).
    fn has_stills(&self) -> bool;
    /// It has an animation for `emoji` ([`Look::Rest`], [`Look::Sheet`]).
    fn has_animation(&self, emoji: &Emoji) -> bool;
    /// `look` of `emoji`, `side` device pixels square, frames sampled at `fps`; `None` if it
    /// can't (the caller then draws the emoji as text).
    fn draw(&self, emoji: &Emoji, look: Look, side: u16, fps: f32) -> Option<Drawn>;
}

/// The name of an emoji's animation file: its sequence in lower-case hex, `_`-joined, without
/// U+FE0F (`docs/design/kit_emoji.py`).
#[must_use]
pub fn file_key(text: &str) -> String {
    text.chars()
        .filter(|c| *c != '\u{fe0f}')
        .map(|c| format!("{:x}", c as u32))
        .collect::<Vec<_>>()
        .join("_")
}

/// The build's art: Noto's, if the `noto` feature is on and the art was fetched.
#[must_use]
pub fn builtin() -> Option<Arc<dyn EmojiArt>> {
    #[cfg(feature = "noto")]
    {
        super::raster::noto()
    }
    #[cfg(not(feature = "noto"))]
    {
        None
    }
}

/// Art for tests: solid squares, a colour a look and a shade a sheet cell ([`Self::GLYPH`],
/// [`Self::REST`], [`Self::cell`]), so what was painted tells which picture and which frame;
/// and a count of what it drew. Every emoji the build marks animated has an animation of
/// `cells` frames.
#[derive(Debug)]
pub struct TestArt {
    cells: u32,
    drawn: AtomicUsize,
    sheets: AtomicUsize,
    /// A look it can't draw, and whether it panics trying.
    failing: Option<(Look, bool)>,
}

impl TestArt {
    /// A still from the font ([`Look::Glyph`]): grey.
    pub const GLYPH: [u8; 4] = [0x40, 0x40, 0x40, 0xff];
    /// An animation's rest frame ([`Look::Rest`]): green.
    pub const REST: [u8; 4] = [0x00, 0xc0, 0x00, 0xff];

    #[must_use]
    pub fn new(cells: u32) -> Self {
        Self {
            cells: cells.max(1),
            drawn: AtomicUsize::new(0),
            sheets: AtomicUsize::new(0),
            failing: None,
        }
    }

    /// The same art, failing to draw `look`: it draws nothing, or panics if `panics`.
    #[must_use]
    pub const fn failing(mut self, look: Look, panics: bool) -> Self {
        self.failing = Some((look, panics));
        self
    }

    /// Sheet cell `cell` of an animation of `cells`: from red (cell 0) toward blue.
    #[must_use]
    pub const fn cell(cell: u32, cells: u32) -> [u8; 4] {
        let shade = (cell * 255 / if cells == 0 { 1 } else { cells }) as u8;
        [0xff - shade, 0x80, shade, 0xff]
    }

    /// Pictures drawn so far (each raster once: the cache keeps them).
    pub fn drawn(&self) -> usize {
        self.drawn.load(Ordering::Relaxed)
    }

    /// Sprite sheets drawn so far.
    pub fn sheets(&self) -> usize {
        self.sheets.load(Ordering::Relaxed)
    }
}

impl EmojiArt for TestArt {
    fn has_stills(&self) -> bool {
        true
    }

    fn has_animation(&self, emoji: &Emoji) -> bool {
        emoji.animated
    }

    fn draw(&self, emoji: &Emoji, look: Look, side: u16, _fps: f32) -> Option<Drawn> {
        if look != Look::Glyph && !emoji.animated {
            return None;
        }
        match self.failing {
            Some((failing, true)) if failing == look => {
                panic!("the test art panics drawing {look:?} (as a bad file would)")
            }
            Some((failing, false)) if failing == look => return None,
            _ => {}
        }
        self.drawn.fetch_add(1, Ordering::Relaxed);
        let cells = if look == Look::Sheet {
            self.sheets.fetch_add(1, Ordering::Relaxed);
            self.cells
        } else {
            1
        };
        let layout = SheetLayout::new(cells, u32::from(side));
        let mut rgba = vec![0; layout.bytes()];
        for cell in 0..cells {
            let (x0, y0) = layout.origin(cell);
            let colour = match look {
                Look::Glyph => Self::GLYPH,
                Look::Rest => Self::REST,
                Look::Sheet => Self::cell(cell, cells),
            };
            for y in y0..y0 + layout.side {
                for x in x0..x0 + layout.side {
                    let at = ((y * layout.width() + x) * 4) as usize;
                    if let Some(px) = rgba.get_mut(at..at + 4) {
                        px.copy_from_slice(&colour);
                    }
                }
            }
        }
        Some(Drawn { layout, rgba })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_key_drops_the_variation_selector() {
        assert_eq!(file_key("\u{a9}\u{fe0f}"), "a9");
        assert_eq!(file_key("\u{1f44b}\u{1f3fd}"), "1f44b_1f3fd");
        assert_eq!(
            file_key("\u{2764}\u{fe0f}\u{200d}\u{1f525}"),
            "2764_200d_1f525"
        );
    }
}
