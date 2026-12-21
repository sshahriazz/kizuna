//! A square picture made on the person's device (slice 11.5; the server never decodes a file):
//! a workspace's icon or a profile picture. The contract's rules, as the server checks the
//! uploaded picture (`media.begin_picture`): PNG, square, [`SIDE_MIN`] to [`SIDE_MAX`] pixels
//! across, at most [`SIZE_MAX`] bytes.
//!
//! [`make_square`] reads and decodes the picture within the media limits (a capped read, no
//! side over 8192 px, no canvas over 128 MB), turned upright as it is shown, takes its largest
//! centred square and scales it down to [`SIDE_MAX`] once (never up); smaller sides, until the
//! PNG fits the size (a 256-pixel PNG always does), are made from that copy. It is written to
//! the app's own cache folder ([`pictures_folder`]), where pictures over a day old are swept
//! away. Blocking: run it on the background executor.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder as _};

use super::decode::{decode, read_capped, scale};
use super::source::{Fit, Want};

/// A picture's side at most (the contract's `PICTURE_SIDE_MAX`).
pub const SIDE_MAX: u32 = 512;
/// A picture's side at least (`PICTURE_SIDE_MIN`).
pub const SIDE_MIN: u32 = 32;
/// The largest picture (`PICTURE_SIZE_MAX`, 512 KiB).
pub const SIZE_MAX: u64 = 512 * 1024;
/// The sides tried, largest first, until the PNG fits [`SIZE_MAX`].
const SIDES: [u32; 3] = [SIDE_MAX, 384, 256];
/// How long a picture made here is kept, in seconds (an upload streams from it meanwhile): a
/// day. Not a UI timing, so not a motion token.
const KEEP_SECS: u64 = 24 * 60 * 60;

/// A square picture written to disk, ready to upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Square {
    pub path: PathBuf,
    pub size_bytes: u64,
    /// Its side, in pixels.
    pub side: u32,
}

/// Why no picture was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SquareError {
    /// Not a picture the kit reads (or not readable at all).
    Unreadable,
    /// Narrower or shorter than [`SIDE_MIN`].
    TooSmall,
    /// The folder it goes in couldn't be written.
    NotWritten,
}

/// Makes the square picture of the file at `from` in the folder `into` (made if missing).
///
/// # Errors
/// [`SquareError`]: why not.
pub fn make_square(from: &Path, into: &Path) -> Result<Square, SquareError> {
    let bytes = read_capped(from).map_err(|_| SquareError::Unreadable)?;
    let (png, side) = square_png(&bytes)?;
    std::fs::create_dir_all(into).map_err(|_| SquareError::NotWritten)?;
    sweep(into);
    let path = into.join(file_name());
    std::fs::write(&path, &png).map_err(|_| SquareError::NotWritten)?;
    Ok(Square {
        path,
        size_bytes: png.len() as u64,
        side,
    })
}

/// Where pictures made here go before they upload: the app's cache folder
/// (`~/Library/Caches/Kizuna/pictures` on macOS, `$XDG_CACHE_HOME/kizuna/pictures` or
/// `~/.cache/kizuna/pictures` on Linux, `%LOCALAPPDATA%\Kizuna\cache\pictures` on Windows),
/// or the system's temporary folder without a home folder.
#[must_use]
pub fn pictures_folder() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let cache = if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Caches/Kizuna"))
    } else if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("Kizuna").join("cache"))
    } else {
        var("XDG_CACHE_HOME")
            .map(|d| d.join("kizuna"))
            .or_else(|| var("HOME").map(|h| h.join(".cache/kizuna")))
    };
    cache
        .unwrap_or_else(|| std::env::temp_dir().join("kizuna"))
        .join("pictures")
}

/// Removes pictures made here more than [`KEEP_SECS`] ago (any left by a page that closed while
/// one uploaded).
fn sweep(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > KEEP_SECS);
        let ours = entry.file_name().to_string_lossy().starts_with("picture-");
        if old && ours {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The encoded bytes as a square PNG of at most [`SIZE_MAX`] bytes, and its side.
///
/// # Errors
/// [`SquareError::Unreadable`] or [`SquareError::TooSmall`].
pub fn square_png(bytes: &[u8]) -> Result<(Vec<u8>, u32), SquareError> {
    let rgba = decode(bytes).map_err(|_| SquareError::Unreadable)?;
    let side = rgba.width().min(rgba.height());
    if side < SIDE_MIN {
        return Err(SquareError::TooSmall);
    }
    // Scaled down once; the smaller sides are made from that copy.
    let largest = scale(
        rgba,
        Want {
            width: side.min(SIDE_MAX),
            height: side.min(SIDE_MAX),
            fit: Fit::Cover,
            animate: false,
        },
    );
    for max in SIDES {
        let target = largest.width().min(max);
        let square = if target == largest.width() {
            png(&largest)?
        } else {
            let want = Want {
                width: target,
                height: target,
                fit: Fit::Cover,
                animate: false,
            };
            png(&scale(largest.clone(), want))?
        };
        if square.len() as u64 <= SIZE_MAX {
            return Ok((square, target));
        }
    }
    Err(SquareError::Unreadable)
}

/// `image` as PNG.
fn png(image: &image::RgbaImage) -> Result<Vec<u8>, SquareError> {
    let mut out = Vec::new();
    let (w, h) = image.dimensions();
    PngEncoder::new(&mut out)
        .write_image(image.as_raw(), w, h, ExtendedColorType::Rgba8)
        .map_err(|_| SquareError::Unreadable)?;
    Ok(out)
}

/// A name no other picture made here takes: the time and a counter.
fn file_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("picture-{nanos}-{n}.png")
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    fn png_of(w: u32, h: u32) -> Vec<u8> {
        // A smooth gradient, as a logo or a photo's sky compresses.
        let img = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 128, 255])
        });
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)
            .unwrap();
        out
    }

    #[test]
    fn a_wide_picture_becomes_its_centred_square_at_most_512_across() {
        let (png, side) = square_png(&png_of(900, 600)).unwrap();
        assert_eq!(side, SIDE_MAX);
        assert!(png.len() as u64 <= SIZE_MAX);
        let back = decode(&png).unwrap();
        assert_eq!(back.dimensions(), (SIDE_MAX, SIDE_MAX));
    }

    #[test]
    fn a_small_square_stays_its_size_and_a_tiny_one_is_refused() {
        let (_, side) = square_png(&png_of(100, 120)).unwrap();
        assert_eq!(side, 100);
        assert_eq!(square_png(&png_of(20, 400)), Err(SquareError::TooSmall));
        assert_eq!(square_png(b"not a picture"), Err(SquareError::Unreadable));
    }

    #[test]
    fn noise_that_wont_fit_at_512_is_made_smaller_until_it_does() {
        // Every pixel different: a PNG that can't compress.
        let mut seed = 7_u32;
        let img = RgbaImage::from_fn(600, 600, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [a, b, c, d] = seed.to_le_bytes();
            Rgba([a, b, c, d | 1])
        });
        let mut noisy = Vec::new();
        PngEncoder::new(&mut noisy)
            .write_image(img.as_raw(), 600, 600, ExtendedColorType::Rgba8)
            .unwrap();
        let (png, side) = square_png(&noisy).unwrap();
        assert!(png.len() as u64 <= SIZE_MAX, "{} bytes", png.len());
        assert!(side < SIDE_MAX, "made smaller: {side}");
    }

    #[test]
    fn the_picture_is_written_to_the_folder() {
        let dir = std::env::temp_dir().join(format!("kizuna-square-{}", std::process::id()));
        let from = dir.join("from.png");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&from, png_of(64, 64)).unwrap();
        let made = make_square(&from, &dir.join("made")).unwrap();
        assert_eq!(
            std::fs::metadata(&made.path).unwrap().len(),
            made.size_bytes
        );
        assert_eq!(made.side, 64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
